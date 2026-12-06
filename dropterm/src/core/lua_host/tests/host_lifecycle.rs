use super::*;
// --- the lazy pin ---

#[test]
fn no_command_spawns_nothing() {
    let dir = TempDir::new("lazy");
    script(
        &dir,
        "hello.lua",
        &format!("{PORT}\nd.on('x', function() print('hi') end)"),
    );
    let host = LuaHost::new(&dir.0);
    assert!(!host.spawned());
    // No thread, no scan, no log: the only honest observation of
    // "nothing happened" is a channel that stays empty.
    assert!(matches!(
        host.events.recv_timeout(Duration::from_millis(50)),
        Err(RecvTimeoutError::Timeout)
    ));
}

#[test]
fn a_missing_dir_costs_only_the_host_up_line() {
    let dir = TempDir::new("absent");
    let host = LuaHost::new(dir.join("plugins"));
    emit(&host, "x");
    assert_eq!(
        logs_until_quiet(&host),
        ["dropterm: plugins: host thread up".to_owned()]
    );
}

// --- the first command: spawn, scan, load, deliver ---

#[test]
fn the_first_command_spawns_scans_loads_and_delivers() {
    let dir = TempDir::new("hello");
    script(
        &dir,
        "hello.lua",
        &format!("{PORT}\nd.on('x', function() print('hi from lua') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    assert!(host.spawned());
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("loaded hello")),
        "the scan must load the fixture: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("hi from lua")),
        "the host-injected emit must reach the handler: {lines:?}"
    );
}

#[test]
fn print_joins_arguments_with_tabs_and_coerces_numbers() {
    let dir = TempDir::new("print");
    script(&dir, "chatty.lua", &format!("{PORT}\nprint('n', 42)"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "anything");
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.ends_with("n\t42")),
        "print must forward one tab-joined line: {lines:?}"
    );
}

// --- the bus ---

#[test]
fn a_scripts_emit_reaches_another_scripts_handler() {
    let dir = TempDir::new("bus");
    // Sorted file order runs the registration before the emit;
    // the pin holds the loader to that order.
    script(
        &dir,
        "a-registers.lua",
        &format!("{PORT}\nd.on('y', function() print('from-y') end)"),
    );
    script(&dir, "b-emits.lua", &format!("{PORT}\nd.emit('y', {{}})"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "unrelated");
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("from-y")),
        "scripted emit must cross scripts: {lines:?}"
    );
}

#[test]
fn unregistered_events_reach_nobody() {
    let dir = TempDir::new("silent");
    script(
        &dir,
        "hello.lua",
        &format!("{PORT}\nd.on('x', function() print('hi') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "other");
    let lines = logs_until_quiet(&host);
    assert!(lines.iter().any(|line| line.contains("loaded hello")));
    assert!(
        !lines.iter().any(|line| line.contains("hi")),
        "an unregistered event dispatches to nobody, silently: {lines:?}"
    );
}

// --- one log line per failure, survivors survive ---

#[test]
fn a_broken_script_costs_one_line_and_its_siblings_load() {
    let dir = TempDir::new("broken");
    script(&dir, "broken.lua", "this is not ( lua");
    script(
        &dir,
        "good.lua",
        &format!("{PORT}\nd.on('x', function() print('ok') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("skipped broken"))
            .count(),
        1,
        "a load error costs exactly one line: {lines:?}"
    );
    assert!(lines.iter().any(|line| line.contains("loaded good")));
    assert!(
        lines.iter().any(|line| line.contains(" ok")),
        "the sibling script's handler still answers: {lines:?}"
    );
}

#[test]
fn a_raising_handler_costs_one_line_and_the_host_survives() {
    let dir = TempDir::new("raising");
    script(
        &dir,
        "boom.lua",
        &format!(
            "{PORT}\nd.on('boom', function() error('kaboom') end)\n\
                 d.on('fine', function() print('still here') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "boom");
    let first = logs_until_quiet(&host);
    assert_eq!(
        first.iter().filter(|line| line.contains("kaboom")).count(),
        1,
        "a handler raise costs exactly one line: {first:?}"
    );
    emit(&host, "fine");
    let second = logs_until_quiet(&host);
    assert!(
        second.iter().any(|line| line.contains("still here")),
        "the host must survive the raise: {second:?}"
    );
}

// --- the lifecycle machine (task L2: soft stale, hard reload) ---

#[test]
fn a_runaway_handler_goes_stale_reloads_and_answers_again() {
    let dir = TempDir::new("runaway");
    let marker = marker(&dir);
    script(
        &dir,
        "runaway.lua",
        &format!(
            "{PORT}\n\
                 local recovered = io.open('{}', 'r')\n\
                 if recovered then recovered:close() end\n\
                 d.on('x', function()\n\
                   if not recovered then while true do end end\n\
                   print('recovered')\n\
                 end)",
            marker.display(),
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let first = logs_until(
        &host,
        |line| line.contains("ran past the hard cap"),
        Duration::from_secs(5),
    );
    assert_eq!(
        first
            .iter()
            .filter(|line| line.contains("ran past the soft bound"))
            .count(),
        1,
        "the soft bound costs exactly one stale line: {first:?}"
    );
    assert_eq!(
        first
            .iter()
            .filter(|line| line.contains("ran past the hard cap"))
            .count(),
        1,
        "the hard cap costs exactly one reload line: {first:?}"
    );
    let soft = first
        .iter()
        .position(|line| line.contains("ran past the soft bound"))
        .expect("counted above");
    let hard = first
        .iter()
        .position(|line| line.contains("ran past the hard cap"))
        .expect("counted above");
    assert!(
        soft < hard,
        "the stale line lands before the reload line: {first:?}"
    );
    assert!(
        !first.iter().any(|line| line.contains("raised")),
        "the hard cap's abort must not double as a raise line: {first:?}"
    );
    assert!(
        !first.iter().any(|line| line.contains("recovered")),
        "the runaway handler must never finish: {first:?}"
    );
    // The escape hatch: with the runaway paid for, the next
    // dispatch re-runs the registration scripts and succeeds.
    fs::write(&marker, "").expect("write recovery marker");
    emit(&host, "x");
    let second = logs_until_quiet(&host);
    assert!(
        second.iter().any(|line| line.contains("loaded runaway")),
        "the reload re-runs the registration scripts: {second:?}"
    );
    assert!(
        second.iter().any(|line| line.contains("recovered")),
        "the recovered handler answers on the next dispatch: {second:?}"
    );
}

#[test]
fn a_handler_under_the_soft_bound_costs_no_line() {
    let dir = TempDir::new("swift");
    script(
        &dir,
        "swift.lua",
        &format!(
            "{PORT}\n\
                 d.on('x', function()\n\
                   local deadline = os.clock() + 0.03\n\
                   while os.clock() < deadline do end\n\
                   print('swift done')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("swift done")),
        "the sub-bound handler still runs to completion: {lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("soft bound") || line.contains("hard cap")),
        "a sub-bound handler costs no timeout line: {lines:?}"
    );
}

#[test]
fn a_runaway_load_hits_the_hard_cap_and_the_host_answers_again() {
    let dir = TempDir::new("loopload");
    let marker = marker(&dir);
    script(
        &dir,
        "loopload.lua",
        &format!(
            "if not io.open('{}', 'r') then while true do end end\n\
                 {PORT}\n\
                 d.on('x', function() print('load recovered') end)",
            marker.display(),
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let first = logs_until(
        &host,
        |line| line.contains("ran past the hard cap"),
        Duration::from_secs(5),
    );
    assert!(
        first
            .iter()
            .any(|line| line.contains("ran past the hard cap") && line.contains("loopload")),
        "a runaway load must hit the hard cap by name: {first:?}"
    );
    assert!(
        !first
            .iter()
            .any(|line| line.contains("ran past the soft bound")),
        "loads carry no stale concept (no result to discard): {first:?}"
    );
    assert!(
        !first.iter().any(|line| line.contains("loaded loopload")),
        "the runaway load never completes: {first:?}"
    );
    fs::write(&marker, "").expect("write recovery marker");
    emit(&host, "x");
    let second = logs_until_quiet(&host);
    assert!(
        second.iter().any(|line| line.contains("loaded loopload")),
        "the reload loads the recovered script: {second:?}"
    );
    assert!(
        second.iter().any(|line| line.contains("load recovered")),
        "the recovered script's handler answers: {second:?}"
    );
}

// --- hot reload (task L3: the watcher feed) ---

#[test]
fn a_reload_recreates_the_interpreter_and_the_new_handler_answers() {
    let dir = TempDir::new("reload");
    script(
        &dir,
        "gen.lua",
        &format!("{PORT}\nd.on('x', function() print('v1') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let first = logs_until(&host, |line| line.contains("v1"), LONG_WAIT);
    assert!(
        first.iter().any(|line| line.contains("v1")),
        "the original handler answers before the edit: {first:?}"
    );
    script(
        &dir,
        "gen.lua",
        &format!("{PORT}\nd.on('x', function() print('v2') end)"),
    );
    host.send(HostCommand::Reload);
    let second = logs_until(&host, |line| line.contains("loaded gen"), LONG_WAIT);
    assert_eq!(
        second
            .iter()
            .filter(|line| line.contains("loaded gen"))
            .count(),
        1,
        "the reload rescans the edited script: {second:?}"
    );
    assert!(
        !second.iter().any(|line| line.contains("host thread up")),
        "the thread persists; only the interpreter changed: {second:?}"
    );
    emit(&host, "x");
    let third = logs_until(&host, |line| line.contains("v2"), LONG_WAIT);
    assert!(
        third.iter().any(|line| line.contains("v2")),
        "the new handler answers after the reload: {third:?}"
    );
    assert!(
        !third.iter().any(|line| line.contains("v1")),
        "the old registration is gone with the old interpreter: {third:?}"
    );
}

#[test]
fn the_watcher_feeds_a_reload_on_dir_changes() {
    let dir = TempDir::new("watch");
    script(&dir, "one.lua", &format!("{PORT}\nprint('one loaded')"));
    let host = LuaHost::new(&dir.0);
    let (wake_tx, _wake_rx) = std::sync::mpsc::channel::<()>();
    let _watcher = host
        .watch_plugins_dir(wake_tx)
        .expect("arm the plugins watcher");
    emit(&host, "boot");
    let _ = logs_until(&host, |line| line.contains("one loaded"), LONG_WAIT);
    // A script dropped into the running host's dir: the watcher
    // must queue the Reload and the rescan must load it — its
    // top-level print makes the reload observable without needing
    // a dispatch first.
    script(
        &dir,
        "two.lua",
        &format!("{PORT}\nprint('two loaded')\nd.on('x', function() print('from two') end)"),
    );
    let reloaded = logs_until(&host, |line| line.contains("two loaded"), LONG_WAIT);
    assert!(
        reloaded.iter().any(|line| line.contains("two loaded")),
        "a dropped script lands without restart: {reloaded:?}"
    );
    emit(&host, "x");
    let third = logs_until(&host, |line| line.contains("from two"), LONG_WAIT);
    assert!(
        third.iter().any(|line| line.contains("from two")),
        "the dropped script's handler answers: {third:?}"
    );
}

#[test]
fn a_watcher_wake_spawns_the_host_and_loads_once() {
    let dir = TempDir::new("wake");
    script(
        &dir,
        "hello.lua",
        &format!("{PORT}\nprint('awake')\nd.on('x', function() print('answered') end)"),
    );
    let host = LuaHost::new(&dir.0);
    let (wake_tx, _wake_rx) = std::sync::mpsc::channel::<()>();
    let _watcher = host
        .watch_plugins_dir(wake_tx)
        .expect("arm the plugins watcher");
    assert!(
        !host.spawned(),
        "arming the watcher alone spawns nothing — the lazy pin holds"
    );
    // The wake: a dir event is the first work item (spec
    // assumption 4 — "first event to deliver, first query, first
    // watcher wake"), so the touch spawns the host, scans, and
    // loads. Rewriting the file with identical content is still
    // an event; the pin demands the load happens EXACTLY once
    // (the spawning wake is the scan, not a duplicate beside it).
    script(
        &dir,
        "hello.lua",
        &format!("{PORT}\nprint('awake')\nd.on('x', function() print('answered') end)"),
    );
    // Wait for the load line (a script's own print lands before
    // it), then drain the quiet tail so a duplicate rescan — if
    // one existed — would be collected rather than cut off.
    let mut lines = logs_until(&host, |line| line.contains("loaded hello"), LONG_WAIT);
    lines.extend(logs_until_quiet(&host));
    assert!(host.spawned(), "the wake must spawn the host: {lines:?}");
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded hello"))
            .count(),
        1,
        "the spawning wake is the one scan — no duplicate reload beside it: {lines:?}"
    );
    assert_eq!(
        lines.iter().filter(|line| line.contains("awake")).count(),
        1,
        "the script's print lands once: {lines:?}"
    );
    emit(&host, "x");
    let second = logs_until(&host, |line| line.contains("answered"), LONG_WAIT);
    assert!(
        second.iter().any(|line| line.contains("answered")),
        "the woken host serves later dispatches: {second:?}"
    );
}

#[test]
fn a_removed_dir_leaves_the_host_idle_quiet_and_alive() {
    let dir = TempDir::new("gone");
    script(
        &dir,
        "hello.lua",
        &format!("{PORT}\nd.on('x', function() print('hi') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    // Wait out the dispatch too ("hi"), not just the load line —
    // a stray in-flight print would otherwise pollute the
    // quiet-after-removal assertion below.
    let _ = logs_until(&host, |line| line.contains("hi"), LONG_WAIT);
    fs::remove_dir_all(&dir.0).expect("remove the plugins dir");
    host.send(HostCommand::Reload);
    let after = logs_until_quiet(&host);
    assert!(
        after.is_empty(),
        "a missing dir is the silent first run — no crash, no spam: {after:?}"
    );
    // Alive: a script back in the dir loads and answers on the
    // next reload.
    fs::create_dir_all(&dir.0).expect("recreate the plugins dir");
    script(
        &dir,
        "back.lua",
        &format!("{PORT}\nd.on('x', function() print('back') end)"),
    );
    host.send(HostCommand::Reload);
    let second = logs_until(&host, |line| line.contains("loaded back"), LONG_WAIT);
    assert!(
        second.iter().any(|line| line.contains("loaded back")),
        "the host survives the removed-dir reload: {second:?}"
    );
    emit(&host, "x");
    let third = logs_until(&host, |line| line.contains("back"), LONG_WAIT);
    assert!(
        third.iter().any(|line| line.contains("back")),
        "the recovered script's handler answers: {third:?}"
    );
}
