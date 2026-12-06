use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use crate::core::clipboard::tests::{FakeStep, FakeWatch};
use crate::core::links::{LinkHit, LinkKind, LinkVia};
use crate::core::tabs::TabLabel;

use super::*;

/// A per-test scratch directory under the system temp dir with a
/// process- and test-unique name, removed (best-effort) on drop
/// even when an assertion fails. Std only — no dev-dependency.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = format!(
            "dropterm-lua-host-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).expect("create scratch dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The `require('dropterm')` line every fixture script opens
/// with.
const PORT: &str = "local d = require('dropterm')";

/// The ceiling for waits that end on a specific line (a timeout
/// firing, a watcher's reaction): generous next to the ~1s the
/// hard cap takes, so scheduling slack never flakes the suite.
const LONG_WAIT: Duration = Duration::from_secs(5);

/// Write one fixture script as the dir-per-plugin layout: the
/// `name.lua` argument names the plugin (`hello.lua` is the
/// `hello` dir), the script lands at `plugins/<id>/plugin.lua` —
/// every fixture is a manifest-less dir, so it scans eager exactly
/// like the loose files did before the break.
fn script(dir: &TempDir, name: &str, text: &str) {
    let id = name.strip_suffix(".lua").unwrap_or(name);
    let plugin_dir = dir.join(id);
    fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    fs::write(plugin_dir.join("plugin.lua"), text).expect("write fixture script");
}

/// Collect the host's log lines until it goes quiet (200 ms with
/// no event): the host thread works asynchronously off its
/// command channel, so a test reads its whole reaction to a
/// command by draining to the silence — a bounded wait on the
/// channel, never a fixed sleep. Non-log events (the query
/// surfaces' replies) pass through unread.
fn logs_until_quiet(host: &LuaHost) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        match host.events.recv_timeout(Duration::from_millis(200)) {
            Ok(HostEvent::Log(line)) => lines.push(line),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return lines,
        }
    }
}

/// Collect the host's log lines until one matches `wanted`
/// (everything collected so far, the match included) or `timeout`
/// passes. The quiet-window drain above cannot bridge the gap
/// between the soft bound and the hard cap — 900 ms of expected
/// silence — so the runaway tests wait for the line that ends the
/// phase instead of waiting for silence.
fn logs_until(host: &LuaHost, wanted: impl Fn(&str) -> bool, timeout: Duration) -> Vec<String> {
    let mut lines = Vec::new();
    let deadline = Instant::now() + timeout;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match host.events.recv_timeout(remaining) {
            Ok(HostEvent::Log(line)) => {
                if wanted(&line) {
                    lines.push(line);
                    return lines;
                }
                lines.push(line);
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return lines,
        }
    }
    lines
}

/// Collect the host's events until one matches `wanted` (the
/// match included) or `timeout` passes — the query surfaces'
/// companion to [`logs_until`]: a reply is read by waiting for
/// the reply, never for silence.
fn events_until(
    host: &LuaHost,
    wanted: impl Fn(&HostEvent) -> bool,
    timeout: Duration,
) -> Vec<HostEvent> {
    let mut events = Vec::new();
    let deadline = Instant::now() + timeout;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match host.events.recv_timeout(remaining) {
            Ok(event) => {
                if wanted(&event) {
                    events.push(event);
                    return events;
                }
                events.push(event);
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
        }
    }
    events
}

/// Collect the host's events until it goes quiet (200 ms with no
/// event) — the whole reaction, replies and lines together.
fn events_until_quiet(host: &LuaHost) -> Vec<HostEvent> {
    let mut events = Vec::new();
    loop {
        match host.events.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => events.push(event),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
        }
    }
}

fn emit(host: &LuaHost, event: &str) {
    host.send(HostCommand::Emit {
        event: event.to_owned(),
        payload: serde_json::json!({}),
    });
}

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

/// A marker file the runaway fixtures check: absent, the fixture
/// spins; present, it behaves. The interpreter cannot carry state
/// across a reload (registrations lost by design, spec assumption
/// 7), so the file is the only thing that survives to tell the
/// re-run script the runaway was already paid for. Extension-less,
/// so the scan never tries to load it.
fn marker(dir: &TempDir) -> PathBuf {
    dir.join("marker")
}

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

// --- the retired `status_segment` port, and the reserved emit (panel-bands) ---

/// `dropterm.status_segment` is retired (panel-bands spec, success
/// criterion 8): a call costs one line naming the retirement and
/// takes no seat, whatever it is handed, and the script goes on
/// loading, its later registrations standing.
#[test]
fn a_retired_status_segment_call_costs_one_line_and_raises_nothing() {
    let dir = TempDir::new("retired-segment");
    script(
        &dir,
        "old.lua",
        &format!(
            "{PORT}\n\
                 d.status_segment('net', function() return {{ text = 'x', side = 'right' }} end)\n\
                 d.status_segment('odd', 'not a function')\n\
                 d.status_segment()\n\
                 print('after the calls')\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'V' }}, function()\n\
                   return {{ rows = {{ {{ text = 'stands' }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let all = events_until_quiet(&host);
    let lines: Vec<&str> = bare_lines(all.iter().filter_map(|event| match event {
        HostEvent::Log(line) => Some(line),
        _ => None,
    }));
    let calls: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.contains("status_segment"))
        .collect();
    assert_eq!(
        calls.len(),
        3,
        "one line per call, whatever it was handed: {lines:?}"
    );
    assert!(
        calls.iter().all(|line| line.contains("retired")),
        "each line names the retirement: {calls:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("after the calls")),
        "nothing raised: the script printed after its calls: {lines:?}"
    );
    assert!(
        all.iter().any(|event| matches!(
            event,
            HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "v"
        )),
        "the view took its seat and the calls took none: {all:?}"
    );
}

/// A panel view's answer is a table. A plain string is refused
/// with one `a panel view raised` line and its view is omitted
/// from the reply, exactly as a raising handler is: the stub and
/// the docs may say so because the host does.
#[test]
fn a_flat_string_panel_answer_is_refused_and_its_view_omitted() {
    let dir = TempDir::new("flat-answer");
    script(
        &dir,
        "flat-answer.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('fine', {{ container = 'right-rail', title = 'F' }}, function()\n\
                   return {{ rows = {{ {{ text = 'fine' }} }} }}\n\
                 end)\n\
                 d.panel_view('flat', {{ container = 'right-rail', title = 'S' }}, function()\n\
                   return 'a flat answer'\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let events = ask(&host, 1, &["fine", "flat"], serde_json::Value::Null);
    let Some(HostEvent::PanelAnswer {
        token: 1, values, ..
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}");
    };
    let carried: Vec<(&str, bool)> = values
        .iter()
        .map(|row| (row.id.as_str(), row.content.is_some()))
        .collect();
    assert_eq!(
        carried,
        [("fine", true)],
        "the string answer omits its view: {events:?}"
    );
    let lines = log_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("a panel view raised"))
            .count(),
        1,
        "the string answer costs exactly one line: {lines:?}"
    );
}

/// A nil answer is carried as the hide-this-round decision. A
/// raising handler is omitted from the reply, and a raising trip
/// costs one line (the panel ask's own rule). An unusable answer is
/// omitted and costs one line by name. The host answers again.
#[test]
fn a_nil_answer_is_carried_a_raise_omits_and_each_failure_costs_one_line() {
    let dir = TempDir::new("answers");
    script(
        &dir,
        "answers.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('good', {{ container = 'right-rail', title = 'G' }}, function()\n\
                   return {{ rows = {{ {{ text = 'fine' }} }} }}\n\
                 end)\n\
                 d.panel_view('mute', {{ container = 'right-rail', title = 'M' }}, function() return nil end)\n\
                 d.panel_view('boom', {{ container = 'right-rail', title = 'B' }}, function() error('kaboom') end)\n\
                 d.panel_view('odd', {{ container = 'right-rail', title = 'O' }}, function()\n\
                   return {{ rows = {{ {{ bogus = 1 }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let events = ask(
        &host,
        1,
        &["good", "mute", "boom", "odd"],
        serde_json::Value::Null,
    );
    let Some(HostEvent::PanelAnswer {
        token: 1, values, ..
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}");
    };
    let carried: Vec<(&str, bool)> = values
        .iter()
        .map(|row| (row.id.as_str(), row.content.is_some()))
        .collect();
    assert_eq!(
        carried,
        [("good", true), ("mute", false)],
        "a nil answer is carried (a fresh hide); a raise or an unusable answer omits the view: {events:?}"
    );
    let lines = log_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("a panel view raised"))
            .count(),
        1,
        "the raising trip costs exactly one line: {lines:?}"
    );
    assert_eq!(
        lines.iter().filter(|line| line.contains("odd")).count(),
        1,
        "the unusable answer costs exactly one line, by name: {lines:?}"
    );
    let second = ask(
        &host,
        2,
        &["good", "mute", "boom", "odd"],
        serde_json::Value::Null,
    );
    assert!(
        second.iter().any(|event| matches!(
            event,
            HostEvent::PanelAnswer { token: 2, values, .. }
                if values.iter().any(|row| row.id == "good" && row.content.is_some())
        )),
        "the host still answers after the failures: {second:?}"
    );
}

/// The panel registry's sync reports again after a reload: the
/// new set alone, never a doubled registration, and the reloaded
/// registry answers with the new view alone.
#[test]
fn the_panel_registry_sync_rereports_after_a_reload() {
    let dir = TempDir::new("resync");
    let view = |id: &str, text: &str| {
        format!(
            "{PORT}\n\
                 d.panel_view('{id}', {{ container = 'right-rail', title = '{text}' }}, function()\n\
                   return {{ rows = {{ {{ text = '{text}' }} }} }}\n\
                 end)"
        )
    };
    script(&dir, "views.lua", &view("net", "v1"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let first = events_until_quiet(&host);
    assert!(
        first.iter().any(|event| matches!(
            event,
            HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "net"
        )),
        "the first load reports the one view: {first:?}"
    );
    script(&dir, "views.lua", &view("git", "v2"));
    host.send(HostCommand::Reload);
    let reloaded = events_until(
        &host,
        |event| {
            matches!(
                event,
                HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "git"
            )
        },
        LONG_WAIT,
    );
    assert!(
        reloaded
            .iter()
            .filter(|event| matches!(event, HostEvent::PanelViewsSync { .. }))
            .all(|event| matches!(
                event,
                HostEvent::PanelViewsSync { views } if views.len() == 1 && views[0].id == "git"
            )),
        "no sync ever reports a doubled registration: {reloaded:?}"
    );
    assert_eq!(
        asked_texts(&host, 2, &["net", "git"], serde_json::Value::Null),
        [("git".to_owned(), "v2".to_owned())],
        "only the new registration answers, exactly once"
    );
}

/// The reserved emit is the rail's own refresh pull (panel-bands:
/// its segment half is gone): a scripted `emit('status-refresh')`
/// never dispatches and lands as exactly one dirty request, beside
/// an ordinary emit.
#[test]
fn a_scripted_status_refresh_emit_lands_as_a_segments_dirty_request() {
    let dir = TempDir::new("dirty");
    script(
        &dir,
        "pull.lua",
        &format!(
            "{PORT}\n\
                 d.emit('status-refresh', {{}})\n\
                 d.emit('unrelated', {{}})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // The emits fire at load, and the load needs a first command
    // under the lazy pin; the drain to quiet collects the whole
    // reaction so a second dirty (if one existed) would be
    // collected, not cut off.
    emit(&host, "boot");
    let all = events_until_quiet(&host);
    assert_eq!(
        all.iter()
            .filter(|event| matches!(event, HostEvent::SegmentsDirty))
            .count(),
        1,
        "the reserved emit translates into exactly one dirty request: {all:?}"
    );
}

/// An ask past the soft bound replies stale, matched by token. The
/// reply still carries its values (the drain side decides to drop
/// them), and the trip costs exactly one line.
#[test]
fn an_ask_past_the_soft_bound_replies_stale() {
    let dir = TempDir::new("stale-ask");
    // The slow handler sleeps wall-clock time (os.clock spins
    // count the whole process's CPU, which other threads of the
    // parallel suite advance), then spins a few instructions so
    // the debug hook gets its look past the bound.
    script(
        &dir,
        "slow.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('slow', {{ container = 'right-rail', title = 'S' }}, function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{ rows = {{ {{ text = 'late' }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let events = ask(&host, 1, &["slow"], serde_json::Value::Null);
    let Some(HostEvent::PanelAnswer {
        token: 1, stale, ..
    }) = events.last()
    else {
        panic!("the stale reply still lands: {events:?}");
    };
    assert!(
        *stale,
        "a trip past the soft bound replies stale: {events:?}"
    );
    // `answer_texts` takes the events, so the line count is read
    // first.
    let soft_bound_lines = log_lines(&events)
        .iter()
        .filter(|line| line.contains("ran past the soft bound"))
        .count();
    assert_eq!(
        answer_texts(events),
        vec![("slow".to_owned(), "late".to_owned())],
        "the stale reply carries its values; the drain side decides to drop them"
    );
    assert_eq!(soft_bound_lines, 1, "the stale trip costs exactly one line");
}

#[test]
fn the_dialog_port_opens_one_dialog_with_its_parsed_spec() {
    use crate::core::slots::{DialogSpec, SlotColor};
    let dir = TempDir::new("dialog");
    script(
        &dir,
        "dialog.lua",
        &format!(
            "{PORT}\n\
                 d.dialog {{ title = 'Build finished', body = {{ {{ text = 'done', style = {{ color = 'green' }} }} }}, buttons = {{ {{ id = 'restart', label = 'Restart', class = 'accent' }}, {{ id = 'dismiss', label = 'Dismiss' }} }} }}\n\
                 d.dialog {{ title = 'Minimal', buttons = {{ {{ id = 'ok', label = 'OK' }} }} }}"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let specs: Vec<DialogSpec> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OpenDialog { spec } => Some(spec.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        specs.len(),
        2,
        "each good call opens one dialog, nothing else on the channel: {events:?}"
    );
    assert_eq!(specs[0].title, "Build finished");
    let crate::core::slots::DialogKind::Buttons(buttons) = &specs[0].kind else {
        panic!("a table with no kind word is the button dialog");
    };
    assert_eq!(buttons.len(), 2);
    assert_eq!(
        buttons[0].class,
        Some("accent".to_owned()),
        "the accent class parses"
    );
    assert_eq!(
        specs[0].body[0].style,
        vec![crate::core::style_engine::Declaration::Color(
            SlotColor::Token("green".to_owned())
        )],
        "the body's span parses whole"
    );
    assert!(specs[1].body.is_empty(), "an absent body parses empty");
}

#[test]
fn each_bad_dialog_shape_costs_one_line_and_opens_nothing() {
    let dir = TempDir::new("dialog-bad");
    script(
        &dir,
        "dialog-bad.lua",
        &format!(
            "{PORT}\n\
                 d.dialog {{ title = 'zero', buttons = {{}} }}\n\
                 d.dialog {{ title = 'unknown', bogus = 1, buttons = {{ {{ id = 'a', label = 'A' }} }} }}\n\
                 d.dialog {{ title = 'label', buttons = {{ {{ id = 'a', label = 3 }} }} }}\n\
                 d.dialog {{ title = 'dup', buttons = {{ {{ id = 'a', label = 'A' }}, {{ id = 'a', label = 'B' }} }} }}\n\
                 d.dialog {{}}\n\
                 d.dialog {{ title = 'good', buttons = {{ {{ id = 'ok', label = 'OK' }} }} }}"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let opened = events
        .iter()
        .filter(|event| matches!(event, HostEvent::OpenDialog { .. }))
        .count();
    assert_eq!(opened, 1, "only the good shape opens: {events:?}");
    let lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    let expected = [
        "0 buttons",
        "unknown key 'bogus'",
        "the 'label' key",
        "share the id 'a'",
        "the 'title' key",
    ];
    for shape in expected {
        assert_eq!(
            lines.iter().filter(|line| line.contains(shape)).count(),
            1,
            "'{shape}' costs exactly one line: {lines:?}"
        );
    }
}

#[test]
fn the_dialog_port_opens_the_input_and_pick_kinds() {
    use crate::core::slots::{DialogItem, DialogKind, DialogSpec};
    let dir = TempDir::new("dialog-kinds");
    script(
        &dir,
        "dialog-kinds.lua",
        &format!(
            "{PORT}\n\
                 d.dialog {{ kind = 'input', title = 'New branch', placeholder = 'feature/…', request_id = 'new-branch' }}\n\
                 d.dialog {{ kind = 'pick', title = 'Deploy where?', items = {{ {{ id = 'staging', label = 'Staging' }}, {{ id = 'prod', label = 'Production', class = 'danger' }} }}, request_id = 'pick-target' }}"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let specs: Vec<DialogSpec> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OpenDialog { spec } => Some(spec.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        specs.len(),
        2,
        "each kind opens one dialog, nothing else on the channel: {events:?}"
    );
    assert_eq!(specs[0].request_id.as_deref(), Some("new-branch"));
    assert_eq!(
        specs[0].kind,
        DialogKind::Input {
            placeholder: Some("feature/…".to_owned()),
            value: None,
        }
    );
    assert_eq!(specs[1].request_id.as_deref(), Some("pick-target"));
    assert_eq!(
        specs[1].kind,
        DialogKind::Pick {
            items: vec![
                DialogItem {
                    id: "staging".to_owned(),
                    label: "Staging".to_owned(),
                    class: None,
                    style: Vec::new(),
                },
                DialogItem {
                    id: "prod".to_owned(),
                    label: "Production".to_owned(),
                    class: Some("danger".to_owned()),
                    style: Vec::new(),
                },
            ],
        }
    );
}

#[test]
fn each_bad_input_or_pick_shape_costs_one_line_and_opens_nothing() {
    let dir = TempDir::new("dialog-kinds-bad");
    script(
        &dir,
        "dialog-kinds-bad.lua",
        &format!(
            "{PORT}\n\
                 d.dialog {{ kind = 'text', title = 'Not a kind' }}\n\
                 d.dialog {{ kind = 'input', title = 'Buttons on an input', buttons = {{ {{ id = 'ok', label = 'OK' }} }} }}\n\
                 d.dialog {{ kind = 'pick', title = 'No items', items = {{}} }}\n\
                 d.dialog {{ kind = 'pick', title = 'Dup', items = {{ {{ id = 'a', label = 'A' }}, {{ id = 'a', label = 'B' }} }} }}\n\
                 d.dialog {{ kind = 'input', title = 'Good' }}"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let opened = events
        .iter()
        .filter(|event| matches!(event, HostEvent::OpenDialog { .. }))
        .count();
    assert_eq!(opened, 1, "only the good shape opens: {events:?}");
    let lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    let expected = [
        "is neither 'input' nor 'pick'",
        "unknown key 'buttons'",
        "0 items",
        "share the id 'a'",
    ];
    for shape in expected {
        assert_eq!(
            lines.iter().filter(|line| line.contains(shape)).count(),
            1,
            "'{shape}' costs exactly one line: {lines:?}"
        );
    }
}

#[test]
fn panel_view_registration_syncs_and_replaces_one_seat() {
    let dir = TempDir::new("panels");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function(ctx)\n\
                   return {{ kind = 'panel', rows = {{ {{ icon = '◯', text = 'ship the review' }} }} }}\n\
                 end)\n\
                 d.panel_view('git', {{ container = 'right-rail', title = 'Git' }}, function()\n\
                   return {{ rows = {{}} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let rows = events.iter().find_map(|event| match event {
        HostEvent::PanelViewsSync { views } => Some(views.clone()),
        _ => None,
    });
    assert_eq!(
        rows,
        Some(vec![
            PanelViewRow {
                id: "tasks".to_owned(),
                title: "Tasks".to_owned(),
                container: RIGHT_RAIL.to_owned(),
                panel: None,
                plugin: Some("views".to_owned()),
            },
            PanelViewRow {
                id: "git".to_owned(),
                title: "Git".to_owned(),
                container: RIGHT_RAIL.to_owned(),
                panel: None,
                plugin: Some("views".to_owned()),
            },
        ]),
        "the load reports the views in registration order, titled: {events:?}"
    );
    // The reload clears the seats (the interpreter is the seat's
    // life) — a fresh dir without the script reports empty.
}

/// The author's container word decides the rail (left-rail spec):
/// one view on each rail seats, the rows come in registration
/// order, and each row's rail reads off its word.
#[test]
fn a_view_on_each_rail_seats_and_the_row_names_its_rail() {
    let dir = TempDir::new("panel-two-rails");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() end)\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let rows = the_rows(&events).expect("the registry reports");
    assert_eq!(
        rows,
        vec![
            seated("tasks", "Tasks", RIGHT_RAIL, "views"),
            seated("notes", "Notes", LEFT_RAIL, "views"),
        ],
        "one seat per view, each on its own rail: {events:?}"
    );
    assert_eq!(
        rows.iter().map(PanelViewRow::seat).collect::<Vec<_>>(),
        vec![Some(PanelSeat::RightRail), Some(PanelSeat::LeftRail)],
        "each row names its rail"
    );
    assert!(
        panel_view_lines(&events).is_empty(),
        "a good shape costs no line: {events:?}"
    );
}

/// The seat reads its rail off the word and nothing else: the two
/// rails' words name their rails; the strip's word, a band's id,
/// and an empty word name none. `word` gives each rail its
/// spelling back.
#[test]
fn a_seat_reads_its_rail_off_the_word_and_nothing_else() {
    assert_eq!(PanelSeat::of(RIGHT_RAIL), Some(PanelSeat::RightRail));
    assert_eq!(PanelSeat::of(LEFT_RAIL), Some(PanelSeat::LeftRail));
    for other in ["tab-strip", "build", "top-rail", ""] {
        assert_eq!(PanelSeat::of(other), None, "'{other}' names no rail");
    }
    assert_eq!(PanelSeat::RightRail.word(), RIGHT_RAIL);
    assert_eq!(PanelSeat::LeftRail.word(), LEFT_RAIL);
}

/// One seat per id across both rails (left-rail spec): the same id
/// registered again on the other rail moves with its seat, and the
/// one replacement line says from where.
#[test]
fn a_view_registered_again_on_the_other_rail_moves_with_its_seat() {
    let dir = TempDir::new("panel-rail-move");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() return {{ rows = {{}} }} end)\n\
                 d.panel_view('tasks', {{ container = 'left-rail', title = 'Notes' }}, function() return {{ rows = {{}} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let rows = the_rows(&events).expect("the registry reports");
    assert_eq!(
        rows,
        vec![seated("tasks", "Notes", LEFT_RAIL, "views")],
        "one seat, on the rail it was last registered on: {events:?}"
    );
    assert_eq!(rows[0].seat(), Some(PanelSeat::LeftRail), "the seat moved");
    let lines = the_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("replaced"))
            .count(),
        1,
        "the move costs exactly one line: {lines:?}"
    );
    assert!(
        lines.contains(
            &"panel_view 'tasks' replaced (one live seat, moved from 'right-rail' \
                 to 'left-rail')"
                .to_owned()
        ),
        "the line says the move: {lines:?}"
    );
}

#[test]
fn a_panel_view_replacement_is_logged_and_takes_the_seat() {
    let dir = TempDir::new("panel-replace");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() return {{ rows = {{}} }} end)\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks v2' }}, function() return {{ rows = {{}} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let rows = events.iter().find_map(|event| match event {
        HostEvent::PanelViewsSync { views } => Some(views.clone()),
        _ => None,
    });
    assert_eq!(
        rows,
        Some(vec![PanelViewRow {
            id: "tasks".to_owned(),
            title: "Tasks v2".to_owned(),
            container: RIGHT_RAIL.to_owned(),
            panel: None,
            plugin: Some("views".to_owned()),
        }]),
        "the replacement takes the seat: {events:?}"
    );
    let lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("replaced"))
            .count(),
        1,
        "the replacement costs exactly one line: {lines:?}"
    );
}

#[test]
fn each_bad_panel_view_costs_one_line_and_takes_no_seat() {
    let dir = TempDir::new("panel-bad");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('', {{ container = 'right-rail', title = 't' }}, function() end)\n\
                 d.panel_view('x', {{ container = 'top-rail', title = 't' }}, function() end)\n\
                 d.panel_view('y', {{ container = 'right-rail' }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let rows = events.iter().find_map(|event| match event {
        HostEvent::PanelViewsSync { views } => Some(views.clone()),
        _ => None,
    });
    assert_eq!(
        rows,
        Some(vec![PanelViewRow {
            id: "ok".to_owned(),
            title: "Fine".to_owned(),
            container: RIGHT_RAIL.to_owned(),
            panel: None,
            plugin: Some("views".to_owned()),
        }]),
        "only the good shape takes a seat: {events:?}"
    );
    let lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    for shape in [
        "the view id is empty",
        "is not 'right-rail', 'left-rail'",
        "the title key is missing",
    ] {
        assert_eq!(
            lines.iter().filter(|line| line.contains(shape)).count(),
            1,
            "'{shape}' costs exactly one line: {lines:?}"
        );
    }
}

// --- a view seats into a band (panel-bands, PB4) ---

/// One plugin declaring the band `build`, its script seating `w`
/// in the band and `s` in the strip.
fn banded_views(dir: &TempDir) {
    manifest(
        dir,
        "bands",
        r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
    );
    script(
        dir,
        "bands.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'Build' }}, function() end)\n\
                 d.panel_view('s', {{ container = 'tab-strip', title = 'Strip' }}, function() end)"
        ),
    );
}

/// A sync row as the pins compare one.
fn seated(id: &str, title: &str, container: &str, plugin: &str) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: title.to_owned(),
        container: container.to_owned(),
        panel: None,
        plugin: Some(plugin.to_owned()),
    }
}

/// The sync rows in one wake's events, the first report.
fn the_rows(events: &[HostEvent]) -> Option<Vec<PanelViewRow>> {
    events.iter().find_map(|event| match event {
        HostEvent::PanelViewsSync { views } => Some(views.clone()),
        _ => None,
    })
}

/// The log lines in one wake's events, in order, without the
/// `dropterm: plugins:` prefix.
fn the_lines(events: &[HostEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(
                line.strip_prefix("dropterm: plugins: ")
                    .unwrap_or(line)
                    .to_owned(),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn a_declared_band_and_the_strip_take_seats_and_the_sync_row_names_the_container() {
    let dir = TempDir::new("panel-band-seat");
    banded_views(&dir);
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![
            seated("w", "Build", "build", "bands"),
            seated("s", "Strip", "tab-strip", "bands"),
        ]),
        "each takes its seat, and the row says where: {events:?}"
    );
}

#[test]
fn a_container_no_rail_no_strip_and_no_declared_band_costs_one_line() {
    let dir = TempDir::new("panel-band-none");
    script(
        &dir,
        "nowhere.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('x', {{ container = 'nowhere', title = 't' }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![seated("ok", "Fine", RIGHT_RAIL, "nowhere")]),
        "the word takes no seat: {events:?}"
    );
    let line = "panel_view 'x' rejected: the container 'nowhere' is not 'right-rail', \
                    'left-rail', 'tab-strip', or a band a manifest declares";
    assert_eq!(
        the_lines(&events)
            .iter()
            .filter(|kept| *kept == line)
            .count(),
        1,
        "one line naming the rule: {events:?}"
    );
}

#[test]
fn a_view_registered_again_on_another_surface_moves_and_the_line_says_so() {
    let dir = TempDir::new("panel-band-move");
    manifest(
        &dir,
        "bands",
        r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
    );
    script(
        &dir,
        "bands.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'Build' }}, function() end)\n\
                 d.panel_view('w', {{ container = 'right-rail', title = 'W' }}, function() end)\n\
                 d.panel_view('r', {{ container = 'right-rail', title = 'R' }}, function() end)\n\
                 d.panel_view('r', {{ container = 'right-rail', title = 'R2' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![
            seated("w", "W", RIGHT_RAIL, "bands"),
            seated("r", "R2", RIGHT_RAIL, "bands")
        ]),
        "one seat per id, on its last surface: {events:?}"
    );
    let lines = the_lines(&events);
    assert!(
        lines.contains(
            &"panel_view 'w' replaced (one live seat, moved from 'build' to 'right-rail')"
                .to_owned()
        ),
        "the move is said: {lines:?}"
    );
    assert!(
        lines.contains(&"panel_view 'r' replaced (one live seat)".to_owned()),
        "a replacement on the same surface keeps its line: {lines:?}"
    );
}

#[test]
fn a_rail_views_ask_ctx_is_exactly_its_settings() {
    // The rail's contract, byte for byte: the mirror a band view
    // receives is a later task's, and it must not reach a rail view.
    let dir = TempDir::new("panel-ctx-keys");
    script(
        &dir,
        "keys.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'T' }}, function(ctx)\n\
                   local keys = {{}}\n\
                   for key in pairs(ctx) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   return {{ rows = {{ {{ text = table.concat(keys, ',') }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    host.send(HostCommand::PanelAsk {
        token: 7,
        views: vec!["v".to_owned()],
        mirror: serde_json::Value::Null,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelAnswer { token: 7, .. }),
        LONG_WAIT,
    );
    let text = events.iter().find_map(|event| match event {
        HostEvent::PanelAnswer { values, .. } => match &values[0].content {
            Some(crate::core::slots::PanelContent::Rows { rows }) => match &rows[0] {
                crate::core::slots::PanelItem::Row(row) => Some(row.spans[0].text.clone()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    });
    assert_eq!(
        text.as_deref(),
        Some("settings"),
        "a rail view's ctx is exactly its settings: {events:?}"
    );
}

/// Ask `views` carrying `mirror`; the events up to the answer.
fn ask(host: &LuaHost, token: u64, views: &[&str], mirror: serde_json::Value) -> Vec<HostEvent> {
    host.send(HostCommand::PanelAsk {
        token,
        views: views.iter().map(|view| (*view).to_owned()).collect(),
        mirror,
    });
    events_until(
        host,
        |event| matches!(event, HostEvent::PanelAnswer { token: asked, .. } if *asked == token),
        LONG_WAIT,
    )
}

/// Each answer's first row's text in `events`, by view id.
fn answer_texts(events: Vec<HostEvent>) -> Vec<(String, String)> {
    events
        .into_iter()
        .filter_map(|event| match event {
            HostEvent::PanelAnswer { values, .. } => Some(values),
            _ => None,
        })
        .flatten()
        .map(|row| {
            let text = match row.content {
                Some(crate::core::slots::PanelContent::Rows { rows }) => match rows.as_slice() {
                    [crate::core::slots::PanelItem::Row(row), ..] => row.spans[0].text.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            (row.id, text)
        })
        .collect()
}

/// Ask `views` carrying `mirror`; each answer's first row's text,
/// by view id.
fn asked_texts(
    host: &LuaHost,
    token: u64,
    views: &[&str],
    mirror: serde_json::Value,
) -> Vec<(String, String)> {
    answer_texts(ask(host, token, views, mirror))
}

/// One registry, one ask (left-rail spec): a single trip over the
/// views of both rails is answered by every view, so the shell's
/// one `due_views()` list still names them all.
#[test]
fn one_ask_names_the_views_of_both_rails() {
    let dir = TempDir::new("panel-two-rails-ask");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function()\n\
                   return {{ rows = {{ {{ text = 'right' }} }} }}\n\
                 end)\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes' }}, function()\n\
                   return {{ rows = {{ {{ text = 'left' }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    assert_eq!(
        asked_texts(&host, 7, &["tasks", "notes"], serde_json::Value::Null),
        vec![
            ("tasks".to_owned(), "right".to_owned()),
            ("notes".to_owned(), "left".to_owned()),
        ],
        "one trip asks both rails' views"
    );
}

/// A left rail view's ctx is the rail's contract too (left-rail
/// spec): `{ settings }` alone. The mirror a band view receives
/// must not reach it, whichever rail it stands on.
#[test]
fn a_left_rail_views_ask_ctx_is_exactly_its_settings() {
    let dir = TempDir::new("panel-ctx-left");
    script(
        &dir,
        "keys.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('v', {{ container = 'left-rail', title = 'T' }}, function(ctx)\n\
                   local keys = {{}}\n\
                   for key in pairs(ctx) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   return {{ rows = {{ {{ text = table.concat(keys, ',') }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    assert_eq!(
        asked_texts(&host, 7, &["v"], serde_json::json!({ "clock": "10:09" })),
        vec![("v".to_owned(), "settings".to_owned())],
        "a left rail view's ctx is exactly its settings"
    );
}

/// The channels `events` saw opened, as `(plugin, name)`.
fn opened_channels(events: &[HostEvent]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputOpen { plugin, name, .. } => Some((plugin.clone(), name.clone())),
            _ => None,
        })
        .collect()
}

// --- a view's and a channel's `panel` (panel-float, PF2) ---

/// A sync row as the membership pins compare one: seated in the
/// rail, under `plugin`, a member of `panel` when it names one.
fn member(id: &str, title: &str, plugin: &str, panel: Option<&str>) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: title.to_owned(),
        container: RIGHT_RAIL.to_owned(),
        panel: panel.map(str::to_owned),
        plugin: Some(plugin.to_owned()),
    }
}

/// The lines `events` carry that mention `panel_view`, in order:
/// every line the port says about a view, rejections and quiet
/// notes alike.
fn panel_view_lines(events: &[HostEvent]) -> Vec<String> {
    the_lines(events)
        .into_iter()
        .filter(|line| line.starts_with("panel_view "))
        .collect()
}

#[test]
fn a_view_with_a_panel_syncs_a_row_carrying_it_and_its_plugin() {
    // A view with no `panel` key, and one with an explicit `nil`,
    // both register as before: the row's two new fields are `None`.
    let dir = TempDir::new("panel-member");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks', panel = 'review' }}, function() end)\n\
                 d.panel_view('loose', {{ container = 'right-rail', title = 'Loose' }}, function() end)\n\
                 d.panel_view('blank', {{ container = 'right-rail', title = 'Blank', panel = nil }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![
            member("tasks", "Tasks", "views", Some("review")),
            member("loose", "Loose", "views", None),
            member("blank", "Blank", "views", None),
        ]),
        "the row carries the Panel a view names, and its plugin: {events:?}"
    );
    assert!(
        panel_view_lines(&events).is_empty(),
        "a good shape costs no line: {events:?}"
    );
}

#[test]
fn a_panel_that_is_not_a_string_and_one_that_is_not_a_slug_each_cost_one_line_and_take_no_seat() {
    let dir = TempDir::new("panel-bad-value");
    let long = "x".repeat(65);
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('num', {{ container = 'right-rail', title = 'Number', panel = 7 }}, function() end)\n\
                 d.panel_view('spaced', {{ container = 'right-rail', title = 'Spaced', panel = 'Web Prod' }}, function() end)\n\
                 d.panel_view('long', {{ container = 'right-rail', title = 'Long', panel = '{long}' }}, function() end)\n\
                 d.panel_view('bin', {{ container = 'right-rail', title = 'Binary', panel = string.char(255) }}, function() end)\n\
                 d.panel_view('ok', {{ container = 'right-rail', title = 'Fine', panel = 'build' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![member("ok", "Fine", "views", Some("build"))]),
        "a bad panel takes no seat, and its siblings stand: {events:?}"
    );
    let slug = "is not a lowercase slug (letters, digits, hyphens) up to 64 characters";
    assert_eq!(
        panel_view_lines(&events),
        vec![
            "panel_view 'num' rejected: the panel key is not a string".to_owned(),
            format!("panel_view 'spaced' rejected: the panel 'Web Prod' {slug}"),
            format!("panel_view 'long' rejected: the panel '{long}' {slug}"),
            "panel_view 'bin' rejected: the panel is not UTF-8 text".to_owned(),
        ],
        "one line per bad value, in registration order: {events:?}"
    );
}

#[test]
fn a_view_registered_inside_a_handler_syncs_its_plugin() {
    // `a-late` registers its view from a handler that `b-emits`'s
    // load calls into (scripts load in id order, so the handler
    // stands first). The view's plugin is the handler's owner,
    // read off the frame, never the load under way.
    let dir = TempDir::new("panel-in-handler");
    script(
        &dir,
        "a-late.lua",
        &format!(
            "{PORT}\n\
                 d.on('cross', function()\n\
                   d.panel_view('late-view', {{ container = 'right-rail', title = 'Late', panel = 'review' }}, function() end)\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b-emits.lua",
        &format!("{PORT}\nd.emit('cross', {{}})"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![member("late-view", "Late", "a-late", Some("review"))]),
        "the view belongs to the plugin whose handler registered it: {events:?}"
    );
}

#[test]
fn a_panel_on_a_view_seated_outside_the_rail_costs_one_line_and_the_seat_stands_without_it() {
    // A band-seated view and a strip-seated view join no Panel
    // whatever their `panel` says (the owner's ruling of
    // 2026-11-30): the note is said once, and the seat stands.
    let dir = TempDir::new("panel-seated-elsewhere");
    manifest(
        &dir,
        "bands",
        r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
    );
    script(
        &dir,
        "bands.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'Build', panel = 'review' }}, function() end)\n\
                 d.panel_view('s', {{ container = 'tab-strip', title = 'Strip', panel = 'review' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let seated_under = |id: &str, title: &str, container: &str| PanelViewRow {
        id: id.to_owned(),
        title: title.to_owned(),
        container: container.to_owned(),
        panel: None,
        plugin: Some("bands".to_owned()),
    };
    assert_eq!(
        the_rows(&events),
        Some(vec![
            seated_under("w", "Build", "build"),
            seated_under("s", "Strip", "tab-strip"),
        ]),
        "each keeps its seat, and joins no Panel: {events:?}"
    );
    assert_eq!(
        panel_view_lines(&events),
        vec![
            "panel_view 'w' carries the panel 'review' but is seated in 'build': \
                 that view joins no panel"
                .to_owned(),
            "panel_view 's' carries the panel 'review' but is seated in 'tab-strip': \
                 that view joins no panel"
                .to_owned(),
        ],
        "one quiet line each: {events:?}"
    );
}

/// Membership is read on a rail view, on either rail (left-rail
/// spec): a left-rail view naming a Panel keeps it, at no line.
#[test]
fn a_view_on_either_rail_joins_the_panel_it_names() {
    let dir = TempDir::new("panel-left-member");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('notes', {{ container = 'left-rail', title = 'Notes', panel = 'review' }}, function() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        the_rows(&events),
        Some(vec![PanelViewRow {
            container: "left-rail".to_owned(),
            ..member("notes", "Notes", "views", Some("review"))
        }]),
        "the view keeps the Panel it names: {events:?}"
    );
    assert!(
        panel_view_lines(&events).is_empty(),
        "a rail view costs no line, on either rail: {events:?}"
    );
}

/// The channel opens the events carry, with their Panel: the
/// `(plugin, name, panel)` triple off every `OutputOpen`.
fn output_opens_with_panel(events: &[HostEvent]) -> Vec<(String, String, Option<String>)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputOpen {
                plugin,
                name,
                panel,
            } => Some((plugin.clone(), name.clone(), panel.clone())),
            _ => None,
        })
        .collect()
}

/// The log lines `events` carry about an output channel, without
/// the `dropterm: plugins:` prefix.
fn output_lines(events: &[HostEvent]) -> Vec<String> {
    the_lines(events)
        .into_iter()
        .filter(|line| line.contains("output channel '"))
        .collect()
}

#[test]
fn an_output_call_naming_a_panel_opens_the_channel_and_the_event_carries_it() {
    let dir = TempDir::new("output-panel");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('review-log', {{ panel = 'review' }}) ~= nil, 'a handle comes back')\n\
                 assert(d.output('loose-log') ~= nil, 'the one-argument call stands')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens_with_panel(&events),
        vec![
            (
                "toolkit".to_owned(),
                "review-log".to_owned(),
                Some("review".to_owned()),
            ),
            ("toolkit".to_owned(), "loose-log".to_owned(), None),
        ],
        "each call opens its channel, and the event carries the Panel: {events:?}"
    );
    assert!(
        output_lines(&events).is_empty(),
        "a good shape costs no line: {events:?}"
    );
}

#[test]
fn the_latest_output_call_for_a_channel_sets_its_panel() {
    let dir = TempDir::new("output-panel-latest");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.output('log')\n\
                 d.output('log', {{ panel = 'review' }})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens_with_panel(&events),
        vec![
            ("toolkit".to_owned(), "log".to_owned(), None),
            (
                "toolkit".to_owned(),
                "log".to_owned(),
                Some("review".to_owned()),
            ),
        ],
        "every successful call sends its event, so the last one stands: {events:?}"
    );
}

#[test]
fn a_bad_panel_on_an_output_call_costs_one_line_and_returns_nil() {
    let dir = TempDir::new("output-panel-bad");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('spaced', {{ panel = 'Web Prod' }}) == nil, 'a bad panel answers nil')\n\
                 assert(d.output('numbered', {{ panel = 7 }}) == nil, 'a number is no slug')\n\
                 assert(d.output('binary', {{ panel = string.char(255) }}) == nil, 'a panel is UTF-8 text')\n\
                 assert(d.output('keyed', {{ [7] = 'review' }}) == nil, 'an option key is a string')\n\
                 assert(d.output('plain-opts', 'review') == nil, 'the options are a table')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert!(
        output_opens_with_panel(&events).is_empty(),
        "nothing opens: {events:?}"
    );
    let slug = "is not a lowercase slug (letters, digits, hyphens) up to 64 characters";
    assert_eq!(
        output_lines(&events),
        vec![
            format!("output channel 'spaced' rejected: the panel 'Web Prod' {slug}"),
            format!("output channel 'numbered' rejected: the panel '7' {slug}"),
            "output channel 'binary' rejected: the panel is not UTF-8 text".to_owned(),
            "output channel 'keyed' rejected: an option key is of type integer, not string"
                .to_owned(),
            "output channel 'plain-opts' rejected: the options are a string, not a table"
                .to_owned(),
        ],
        "one line per bad call, and no raise into the script: {events:?}"
    );
}

#[test]
fn an_unknown_output_option_costs_one_line_and_returns_nil() {
    let dir = TempDir::new("output-panel-unknown");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('log', {{ panel = 'review', window = true }}) == nil, 'an unknown option answers nil')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert!(
        output_opens_with_panel(&events).is_empty(),
        "nothing opens: {events:?}"
    );
    assert_eq!(
        output_lines(&events),
        vec!["output channel 'log' rejected: unknown option 'window' (panel)".to_owned()],
        "one line, the clipboard options' rule: {events:?}"
    );
}
// --- the chip press (panel-bands, PB6) ---

/// Two plugins: `owner`, declaring the band `chips` and seating
/// in it a view that answers what its `slot-event` handler has
/// seen, and `neighbor`, which opens a channel for every
/// `slot-event` it hears.
fn chip_press_plugins(dir: &TempDir) {
    manifest(
        dir,
        "owner",
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    );
    script(
        dir,
        "owner.lua",
        &format!(
            "{PORT}\n{}",
            r"local seen = {}
d.on('slot-event', function(p)
  local keys = {}
  for key in pairs(p) do keys[#keys + 1] = key end
  table.sort(keys)
  seen[#seen + 1] = table.concat(keys, ',') .. '|' .. p.kind .. '|' .. p.element_id
end)
d.panel_view('w', { container = 'chips', title = 'W' }, function()
  return { rows = { { text = table.concat(seen, ';') } } }
end)"
        ),
    );
    script(
        dir,
        "neighbor.lua",
        &format!(
            "{PORT}\n{}",
            r"d.on('slot-event', function(p)
  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))
end)"
        ),
    );
}

const CHIP_PRESS_KEYS: &str = "element_id,kind,slot,surface|chip:press|clock";

#[test]
fn a_chip_press_reaches_the_owning_plugin_alone_with_exactly_four_keys() {
    let dir = TempDir::new("chip-press");
    chip_press_plugins(&dir);
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    host.panel_chip("w", "clock");
    let events = ask(&host, 3, &["w"], serde_json::Value::Null);
    assert!(
        opened_channels(&events)
            .iter()
            .all(|(_, name)| !name.starts_with("neighbor-saw")),
        "the neighbor heard nothing of the chip press: {events:?}"
    );
    assert_eq!(
        answer_texts(events),
        [("w".to_owned(), CHIP_PRESS_KEYS.to_owned())],
        "the owner's handler saw exactly the four keys"
    );
    // A row press of the same view is bus-wide, as it always was.
    host.send(HostCommand::Emit {
        event: "slot-event".to_owned(),
        payload: serde_json::json!({
            "surface": "panel", "slot": "w", "element_id": "1", "kind": "press"
        }),
    });
    let events = ask(&host, 4, &["w"], serde_json::Value::Null);
    assert!(
        opened_channels(&events)
            .contains(&("neighbor".to_owned(), "neighbor-saw-press".to_owned())),
        "the neighbor hears the row press: {events:?}"
    );
    assert_eq!(
        answer_texts(events),
        [(
            "w".to_owned(),
            format!("{CHIP_PRESS_KEYS};element_id,kind,slot,surface|press|1")
        )],
        "the owner saw both"
    );
}

#[test]
fn a_chip_press_on_a_view_nobody_registered_costs_one_line() {
    let dir = TempDir::new("chip-press-gone");
    script(&dir, "quiet.lua", &format!("{PORT}\n"));
    let host = LuaHost::new(&dir.0);
    host.panel_chip("nope", "clock");
    emit(&host, "wake");
    let lines = the_lines(&events_until_quiet(&host));
    assert_eq!(
        lines
            .iter()
            .filter(|line| *line
                == "panel chip press on view 'nope' reached nobody: the view is not registered")
            .count(),
        1,
        "{lines:?}"
    );
}

#[test]
fn a_chip_press_held_across_a_reload_is_served_on_the_reloaded_generation() {
    let dir = TempDir::new("chip-press-reload");
    chip_press_plugins(&dir);
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    host.send(HostCommand::Reload);
    host.panel_chip("w", "clock");
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    let events = ask(&host, 5, &["w"], serde_json::Value::Null);
    let seen = format!("{events:?}");
    assert_eq!(
        answer_texts(events),
        [("w".to_owned(), CHIP_PRESS_KEYS.to_owned())],
        "the press queued behind the reload reached the owner once, on the new generation: {seen}"
    );
}

// --- the embedded core plugin (panel-bands, PB7) ---

/// A host built the way `boot` builds it: over `dir`, carrying
/// the binary's embedded plugins.
fn booted_host(dir: &TempDir) -> LuaHost {
    LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins())
}

/// One wake's events, drained to silence.
fn woken(host: &LuaHost) -> Vec<HostEvent> {
    emit(host, "wake");
    events_until_quiet(host)
}

/// The core chips' eight views, in the script's order.
fn core_views() -> Vec<PanelViewRow> {
    [
        seated("process", "Process", "chips", "core-chips"),
        seated("cwd", "Directory", "chips", "core-chips"),
        seated("branch", "Branch", "chips", "core-chips"),
        seated("command", "Command", "chips", "core-chips"),
        seated("scrolled", "Scrolled", "chips", "core-chips"),
        seated("clock", "Clock", "chips", "core-chips"),
        seated("activity", "Activity", "chips", "core-chips"),
        seated("pasted", "Pasted images", "chips", "core-chips"),
    ]
    .to_vec()
}

#[test]
fn the_embedded_core_plugin_loads_first_and_seats_its_eight_views() {
    let dir = TempDir::new("embedded-load");
    // Two user plugins, one whose id sorts before the core plugin's
    // and one after: each loads after it.
    for (id, view) in [("aaa", "user-a"), ("zzz", "user-z")] {
        script(
            &dir,
            &format!("{id}.lua"),
            &format!(
                "{PORT}\nd.panel_view('{view}', {{ container = 'right-rail', title = 'U' }}, function() end)"
            ),
        );
    }
    let events = woken(&booted_host(&dir));
    let mut rows = core_views();
    rows.extend([
        seated("user-a", "U", RIGHT_RAIL, "aaa"),
        seated("user-z", "U", RIGHT_RAIL, "zzz"),
    ]);
    assert_eq!(the_rows(&events), Some(rows), "the core chips lead");
    let loads: Vec<String> = the_lines(&events)
        .into_iter()
        .filter(|line| line.starts_with("loaded "))
        .collect();
    assert_eq!(
        loads,
        [
            "loaded core-chips",
            "loaded core-labels",
            "loaded core-links",
            "loaded aaa",
            "loaded zzz"
        ],
        "through the one load path, the embedded three first"
    );
}

/// The pasted chip's answer (py-6 revival): the ledger count off
/// the mirror, pluralized, the click the panel's door, and zero
/// or an absent key no chip at all — the visibility is the
/// conditionality.
#[test]
fn the_pasted_chip_answers_the_count_and_hides_at_zero() {
    let dir = TempDir::new("embedded-pasted-chip");
    let host = booted_host(&dir);
    let _ = woken(&host);
    let chip = |events: Vec<HostEvent>| {
        events.iter().find_map(|event| match event {
            HostEvent::PanelAnswer { values, .. } => match &values[0].content {
                Some(crate::core::slots::PanelContent::Rows { rows }) => match rows.first() {
                    Some(crate::core::slots::PanelItem::Chip(chip)) => Some(chip.clone()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
    };
    let two = chip(ask(
        &host,
        9,
        &["pasted"],
        serde_json::json!({ "pasted": 2 }),
    ));
    assert_eq!(
        two.as_ref().and_then(|chip| chip.text.as_deref()),
        Some("▦ 2 images"),
        "the count, pluralized"
    );
    assert_eq!(
        two.as_ref().and_then(|chip| chip.tip.as_deref()),
        Some("2 pasted images. Click to open the images panel."),
        "the tip names the count and the click"
    );
    assert_eq!(
        two.and_then(|chip| chip.action),
        Some(crate::core::slots::ChipAction::OpenImagesPanel),
        "the click is the panel's door"
    );
    assert_eq!(
        chip(ask(
            &host,
            10,
            &["pasted"],
            serde_json::json!({ "pasted": 1 })
        ))
        .and_then(|chip| chip.text)
        .as_deref(),
        Some("▦ 1 image"),
        "singular at one"
    );
    assert!(
        chip(ask(
            &host,
            11,
            &["pasted"],
            serde_json::json!({ "pasted": 0 })
        ))
        .is_none(),
        "zero pastes reads as absent"
    );
    assert!(
        chip(ask(&host, 12, &["pasted"], serde_json::Value::Null)).is_none(),
        "the key absent reads as absent"
    );
}

#[test]
fn a_user_plugin_registering_a_core_chip_s_id_takes_the_seat_whatever_its_id() {
    let dir = TempDir::new("embedded-seat");
    // `aaa` sorts before `core-chips`: the order alone could not
    // let it take the seat; loading first is what does.
    script(
        &dir,
        "aaa.lua",
        &format!(
            "{PORT}\nd.panel_view('clock', {{ container = 'right-rail', title = 'Mine' }}, function() end)"
        ),
    );
    let events = woken(&booted_host(&dir));
    // A replacement takes the seat at the end of the registration
    // order, today's rule: the old slot is emptied and the new
    // entry pushed. So the user's clock lays last in the band,
    // not where the core's did.
    let mut rows = core_views();
    rows.remove(5);
    rows.push(seated("clock", "Mine", RIGHT_RAIL, "aaa"));
    assert_eq!(
        the_rows(&events),
        Some(rows),
        "the user's clock holds the core's seat, at the end"
    );
    assert!(
        the_lines(&events).contains(
            &"panel_view 'clock' replaced (one live seat, moved from 'chips' to 'right-rail')"
                .to_owned()
        ),
        "logged: {:?}",
        the_lines(&events)
    );
}

#[test]
fn the_embedded_plugin_writes_nothing_to_the_user_s_disk() {
    let dir = TempDir::new("embedded-disk");
    let before = fs::read_dir(&dir.0).expect("the dir lists").count();
    let _ = woken(&booted_host(&dir));
    let after: Vec<String> = fs::read_dir(&dir.0)
        .expect("the dir lists")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(before, 0);
    assert!(
        after.is_empty(),
        "the embedded source never lands in the plugins dir: {after:?}"
    );
}

#[test]
fn a_user_dir_with_the_core_plugin_s_id_shadows_it_whole() {
    let dir = TempDir::new("embedded-shadow");
    // No manifest, so the user's script loads eager, as the
    // embedded one does; it opens a channel and seats no view.
    script(
        &dir,
        "core-chips.lua",
        &format!("{PORT}\nd.output('the-user-s-core-ran')"),
    );
    let events = woken(&booted_host(&dir));
    assert!(
        the_rows(&events).is_none_or(|rows| rows.is_empty()),
        "the embedded script never ran: no core chip stands: {:?}",
        the_rows(&events)
    );
    assert!(
        opened_channels(&events)
            .contains(&("core-chips".to_owned(), "the-user-s-core-ran".to_owned())),
        "the user's script ran in its place"
    );
    assert_eq!(
        the_lines(&events)
            .iter()
            .filter(
                |line| *line == "core-chips: shadowed whole by the user's plugin dir with its id"
            )
            .count(),
        1,
        "one line: {:?}",
        the_lines(&events)
    );
}

#[test]
fn a_host_built_without_the_embedded_list_never_loads_it() {
    // Every other host pin's baseline: `new` carries no embedded
    // plugin, over any dir.
    let dir = TempDir::new("embedded-baseline");
    let events = woken(&LuaHost::new(&dir.0));
    assert!(the_rows(&events).is_none_or(|rows| rows.is_empty()));
    assert!(
        the_lines(&events)
            .iter()
            .all(|line| !line.contains("core-chips")),
        "{:?}",
        the_lines(&events)
    );
}

#[test]
fn a_band_views_ctx_carries_the_mirror_beside_its_settings() {
    // The fork (panel-bands): a view seated in a band receives
    // the mirror's keys flattened beside `settings`; a rail view's
    // ctx stays `{ settings }`, asked in the same trip.
    let dir = TempDir::new("panel-mirror");
    manifest(
        &dir,
        "bands",
        r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
    );
    let echo = "function(ctx)
          local keys = {}
          for key in pairs(ctx) do keys[#keys + 1] = key end
          table.sort(keys)
          return { rows = { { text = table.concat(keys, ',') .. '|' .. tostring(ctx.scrolled_back) } } }
        end";
    script(
        &dir,
        "bands.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('w', {{ container = 'build', title = 'W' }}, {echo})\n\
                 d.panel_view('r', {{ container = 'right-rail', title = 'R' }}, {echo})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    assert_eq!(
        asked_texts(
            &host,
            5,
            &["w", "r"],
            serde_json::json!({ "scrolled_back": 12, "cwd": "/x" })
        ),
        [
            ("w".to_owned(), "cwd,scrolled_back,settings|12".to_owned()),
            ("r".to_owned(), "settings|nil".to_owned()),
        ]
    );
}

#[test]
fn a_reload_clears_the_panel_seats() {
    let dir = TempDir::new("panel-reload");
    script(
        &dir,
        "views.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function() return {{ rows = {{}} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    // The script unlinks first (the reload rescans current disk),
    // then the tests' reload lever (the resync test's own): the
    // host command, not the watcher's inotify timing.
    std::fs::remove_file(dir.0.join("views").join("plugin.lua")).expect("the script unlinks");
    host.send(HostCommand::Reload);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelViewsSync { views } if views.is_empty()),
        LONG_WAIT,
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::PanelViewsSync { views } if views.is_empty())),
        "the reload reports the cleared seats: {events:?}"
    );
}

/// A styled answer crosses the port typed through a panel ask:
/// every declaration survives to the reply's spans.
#[test]
fn a_styled_panel_answer_round_trips_host_side_as_typed_content() {
    use crate::core::slots::{PanelContent, SlotColor, SlotContent, Span};
    let dir = TempDir::new("styled");
    script(
        &dir,
        "styled.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('net', {{ container = 'right-rail', title = 'N' }}, function()\n\
                   return {{ kind = 'styled', spans = {{\n\
                     {{ text = '▼', style = {{ icon = 'arrow-down', color = 'accent' }} }},\n\
                     {{ text = ' 1.2 MB/s' }},\n\
                   }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let events = ask(&host, 5, &["net"], serde_json::Value::Null);
    let Some(HostEvent::PanelAnswer { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}");
    };
    let [row] = values.as_slice() else {
        panic!("one view answers: {values:?}");
    };
    let Some(PanelContent::Slot(SlotContent::Styled { spans })) = row.content.as_ref() else {
        panic!("a styled answer crosses typed: {row:?}");
    };
    // The declarations' order is not observable (mlua's table
    // crossing is not order-stable across runs): each property
    // stands alone in the cascade, so both sides sort before the
    // compare.
    let mut spans = spans.clone();
    let mut expected = vec![
        Span {
            text: "▼".to_owned(),
            class: None,
            id: None,
            style: vec![
                crate::core::style_engine::Declaration::Icon("arrow-down".to_owned()),
                crate::core::style_engine::Declaration::Color(SlotColor::Token(
                    "accent".to_owned(),
                )),
            ],
        },
        Span {
            text: " 1.2 MB/s".to_owned(),
            class: None,
            id: None,
            style: Vec::new(),
        },
    ];
    for span in spans.iter_mut().chain(expected.iter_mut()) {
        span.style
            .sort_by(|a, b| std::format!("{a:?}").cmp(&std::format!("{b:?}")));
    }
    assert_eq!(spans, expected, "the styled answer crosses typed");
}

/// Every invalid styled shape costs one line by name and omits its
/// view; a well-formed answer stands beside them.
#[test]
fn each_invalid_styled_shape_costs_one_line_and_omits_the_view() {
    let dir = TempDir::new("styled-bad");
    script(
        &dir,
        "styled-bad.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('badkey', {{ container = 'right-rail', title = 'K' }}, function()\n\
                   return {{ kind = 'styled', spans = {{ {{ text = 'x', bogus = 1 }} }} }}\n\
                 end)\n\
                 d.panel_view('badtext', {{ container = 'right-rail', title = 'T' }}, function()\n\
                   return {{ kind = 'styled', spans = {{ {{ text = 3 }} }} }}\n\
                 end)\n\
                 d.panel_view('badkind', {{ container = 'right-rail', title = 'F' }}, function()\n\
                   return {{ kind = 'fancy', spans = {{ {{ text = 'x' }} }} }}\n\
                 end)\n\
                 d.panel_view('empty', {{ container = 'right-rail', title = 'E' }}, function()\n\
                   return {{ kind = 'styled', spans = {{}} }}\n\
                 end)\n\
                 d.panel_view('notarray', {{ container = 'right-rail', title = 'Y' }}, function()\n\
                   return {{ kind = 'styled', spans = 'x' }}\n\
                 end)\n\
                 d.panel_view('good', {{ container = 'right-rail', title = 'G' }}, function()\n\
                   return {{ rows = {{ {{ text = 'fine' }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let events = ask(
        &host,
        6,
        &["badkey", "badtext", "badkind", "empty", "notarray", "good"],
        serde_json::Value::Null,
    );
    let lines: Vec<String> = log_lines(&events)
        .iter()
        .map(|line| (*line).clone())
        .collect();
    assert_eq!(
        answer_texts(events),
        vec![("good".to_owned(), "fine".to_owned())],
        "every broken styled shape omits its view; the well-formed answer stands"
    );
    for name in ["badkey", "badtext", "badkind", "empty", "notarray"] {
        assert_eq!(
            lines.iter().filter(|line| line.contains(name)).count(),
            1,
            "'{name}' costs exactly one line: {lines:?}"
        );
    }
}

#[test]
fn status_ctx_mirrors_the_pinned_status_inputs_fields() {
    use crate::core::status::{ProgressItem, StatusInputs};
    use crate::core::terminal::{
        ProgramState, ProgramStatus, ProgressState, ReportedCwd, ReportedProgress,
    };
    let full = StatusInputs {
        home: Some(Path::new("/home/u")),
        cwd: Some(Path::new("/home/u/src")),
        reported_cwd: Some(ReportedCwd {
            host: Some("other".to_owned()),
            path: "/srv".to_owned(),
        }),
        hostname: Some("here"),
        shell: "/usr/bin/fish",
        profile_name: Some("dev"),
        zoom_adj: 2,
        zoom_step_mul_100: 125,
        foreground: Some("cargo"),
        branch: Some("main"),
        grid: Some((100, 24)),
        spawn_grid: Some((80, 24)),
        tab_position: Some((2, 5)),
        clock: Some("14:32"),
        running_elapsed: Some(Duration::from_millis(41_500)),
        frozen: Some(("cargo", Duration::from_secs(161))),
        exit_status: Some(3),
        scrolled_back: Some(12),
        pasted: Some(2),
        progress: Some(ReportedProgress {
            state: ProgressState::InProgress,
            value: Some(40),
            refreshed_at: Instant::now(),
        }),
        program_status: Some(ProgramStatus {
            state: ProgramState::Blocked,
            progress: Some(55),
        }),
        ssh_destination: Some("web-prod"),
        missed_activity: true,
        attention_red: None,
        attention_bright_red: None,
        // An item stands and does not cross: the ctx mirrors the
        // band's inputs, and the chip is the item's own seat.
        script_progress: Some(&ProgressItem {
            id: "deploy".to_owned(),
            title: "Deploying".to_owned(),
            total: Some(10),
            done: 3,
            cancellable: true,
        }),
    };
    assert_eq!(
        status_ctx(&full),
        serde_json::json!({
            "home": "/home/u",
            "cwd": "/home/u/src",
            "reported_cwd": { "host": "other", "path": "/srv" },
            "hostname": "here",
            "shell": "/usr/bin/fish",
            "profile_name": "dev",
            "zoom_adj": 2,
            "zoom_step_mul_100": 125,
            "foreground": "cargo",
            "branch": "main",
            "grid": { "cols": 100, "rows": 24 },
            "spawn_grid": { "cols": 80, "rows": 24 },
            "tab_position": { "index": 2, "total": 5 },
            "clock": "14:32",
            "running_elapsed": 41.5,
            "frozen": { "name": "cargo", "duration_seconds": 161.0 },
            "exit_status": 3,
            "scrolled_back": 12,
            "pasted": 2,
            "progress": { "state": "in_progress", "value": 40 },
            "program_status": { "state": "blocked", "progress": 55 },
            "ssh_destination": "web-prod",
            "missed_activity": true,
        }),
        "the ctx is the StatusInputs mirror — the pinned field list"
    );
    // Absent inputs mirror as absent keys: the minimal-payload
    // rule (nothing stands in for a fact the band does not have).
    let bare = StatusInputs {
        home: None,
        cwd: None,
        reported_cwd: None,
        hostname: None,
        shell: "",
        profile_name: None,
        zoom_adj: 0,
        zoom_step_mul_100: 0,
        foreground: None,
        branch: None,
        grid: None,
        spawn_grid: None,
        tab_position: None,
        clock: None,
        running_elapsed: None,
        frozen: None,
        exit_status: None,
        scrolled_back: None,
        pasted: None,
        progress: None,
        program_status: None,
        ssh_destination: None,
        missed_activity: false,
        attention_red: None,
        attention_bright_red: None,
        script_progress: None,
    };
    assert_eq!(
        status_ctx(&bare),
        serde_json::json!({
            "shell": "",
            "zoom_adj": 0,
            "zoom_step_mul_100": 0,
            "missed_activity": false,
        })
    );
}

// --- script tab titles (tab-titles spec, task TT2) ---

/// Send one tab-title ask under `token`.
fn ask_titles(host: &LuaHost, token: u64, tabs: &[(u32, &str)]) {
    host.send(HostCommand::QueryTabTitles {
        token,
        tabs: tabs
            .iter()
            .map(|&(tab, title)| TabTitleAsk {
                tab,
                title: title.to_owned(),
                cwd: None,
                profile: None,
            })
            .collect(),
    });
}

#[test]
fn a_tab_title_provider_registers_syncs_and_answers_a_batch() {
    let dir = TempDir::new("tabtitle");
    script(
        &dir,
        "titles.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return 'tab ' .. p.tab .. ': ' .. p.title\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 3, &[(0, "vim"), (1, "")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
        LONG_WAIT,
    );
    // The load reports the provider seat — SG1's registry-sync
    // shape instantiated for one provider.
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the load must report a present provider: {events:?}"
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 3,
                stale,
                values,
            } => Some((*stale, values.clone())),
            _ => None,
        })
        .expect("the reply lands");
    assert!(!values.0, "a swift trip replies fresh: {events:?}");
    assert_eq!(
        values.1,
        vec![
            TabTitleValue {
                tab: 0,
                title: Some("tab 0: vim".to_owned()),
            },
            TabTitleValue {
                tab: 1,
                title: Some("tab 1: ".to_owned()),
            },
        ],
        "one trip answers every entry, matched by tab, the ctx crossed: {events:?}"
    );
}

#[test]
fn nil_answers_default_empty_strings_honor_verbatim_and_raises_omit() {
    let dir = TempDir::new("tabtitle-answers");
    script(
        &dir,
        "answers.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                   if p.tab == 0 then return nil end\n\
                   if p.tab == 1 then return '' end\n\
                   if p.tab == 2 then return 'named' end\n\
                   error('kaboom')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "a"), (1, "b"), (2, "c"), (3, "d")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 1, values, ..
            } => Some(values.clone()),
            _ => None,
        })
        .expect("the reply lands");
    assert_eq!(
        values,
        vec![
            TabTitleValue {
                tab: 0,
                title: None,
            },
            TabTitleValue {
                tab: 1,
                title: Some(String::new()),
            },
            TabTitleValue {
                tab: 2,
                title: Some("named".to_owned()),
            },
        ],
        "nil maps to None, the empty string honors verbatim, the raising tab omits: {events:?}"
    );
    // The raise costs exactly one line for the whole trip — not
    // one per tab.
    let lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("raised") && line.contains("tab title"))
            .count(),
        1,
        "the raising provider costs exactly one line per trip: {lines:?}"
    );
    // The host answers again after the raise.
    ask_titles(&host, 2, &[(2, "c")]);
    let second = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 2, .. }),
        LONG_WAIT,
    );
    assert!(
        second.iter().any(|event| matches!(
            event,
            HostEvent::TabTitles { values, .. }
                if values == &[TabTitleValue {
                    tab: 2,
                    title: Some("named".to_owned()),
                }]
        )),
        "the host still answers after the raise: {second:?}"
    );
}

#[test]
fn a_later_tab_title_registration_replaces_with_one_line() {
    let dir = TempDir::new("tabtitle-replace");
    script(
        &dir,
        "seat.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function() return 'first' end)\n\
                 d.tab_title(function() return 'second' end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "x")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    let lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("tab title provider"))
            .count(),
        2,
        "the first registration and the replacement each spend one line: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("replaced"))
            .count(),
        1,
        "the replacement is named as such: {lines:?}"
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 1, values, ..
            } => Some(values.clone()),
            _ => None,
        })
        .expect("the reply lands");
    assert_eq!(
        values,
        vec![TabTitleValue {
            tab: 0,
            title: Some("second".to_owned()),
        }],
        "the last registration wins: {events:?}"
    );
}

#[test]
fn a_reload_clears_the_provider_seat_and_reregistration_resumes() {
    let dir = TempDir::new("tabtitle-reload");
    script(
        &dir,
        "titles.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function() return 'v1' end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "x")]);
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    assert!(
        first
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the first load reports the provider: {first:?}"
    );
    // The edit drops the registration whole: a reload into a
    // script with no provider clears the seat — the empty
    // report included, exactly the registry-sync rule.
    script(&dir, "titles.lua", &format!("{PORT}\nprint('no provider')"));
    host.send(HostCommand::Reload);
    let reloaded = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitleProvider { present: false }),
        LONG_WAIT,
    );
    assert!(
        reloaded
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: false })),
        "the reload reports the cleared seat: {reloaded:?}"
    );
    // Re-registration (the script's next run) resumes service.
    script(
        &dir,
        "titles.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function() return 'v2' end)"
        ),
    );
    host.send(HostCommand::Reload);
    let second = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitleProvider { present: true }),
        LONG_WAIT,
    );
    assert!(
        second
            .iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the re-registered provider reports present: {second:?}"
    );
    ask_titles(&host, 2, &[(0, "x")]);
    let third = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 2, .. }),
        LONG_WAIT,
    );
    assert!(
        third.iter().any(|event| matches!(
            event,
            HostEvent::TabTitles { values, .. }
                if values == &[TabTitleValue {
                    tab: 0,
                    title: Some("v2".to_owned()),
                }]
        )),
        "the re-registered provider answers: {third:?}"
    );
}

#[test]
fn a_query_without_a_provider_sends_no_reply() {
    let dir = TempDir::new("tabtitle-absent");
    script(
        &dir,
        "plain.lua",
        &format!("{PORT}\nprint('no provider here')"),
    );
    let host = LuaHost::new(&dir.0);
    ask_titles(&host, 1, &[(0, "x")]);
    let all = events_until_quiet(&host);
    assert!(
        !all.iter()
            .any(|event| matches!(event, HostEvent::TabTitles { .. })),
        "no provider, no reply — the asking side keeps its priors: {all:?}"
    );
    assert!(
        !all.iter()
            .any(|event| matches!(event, HostEvent::TabTitleProvider { present: true })),
        "the sync reports the seat honestly absent: {all:?}"
    );
}

// --- script commands (script-commands spec, task SC1) ---

/// The sync report a command's registration must produce, or
/// `None` when no report landed.
fn command_sync(events: &[HostEvent]) -> Option<Vec<CommandRow>> {
    events.iter().find_map(|event| match event {
        HostEvent::CommandsSync { commands } => Some(commands.clone()),
        _ => None,
    })
}

#[test]
fn command_registrations_sync_the_live_set_in_registration_order() {
    let dir = TempDir::new("commands");
    script(
        &dir,
        "cmds.lua",
        &format!(
            "{PORT}\n\
                 d.command('paste-uptime', 'Paste system uptime', function(p) end)\n\
                 d.command('git-status', 'Show git status', function(p) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::CommandsSync { .. }),
        LONG_WAIT,
    );
    let commands = command_sync(&events).expect("the load must report the live command set");
    assert_eq!(
        commands,
        vec![
            CommandRow {
                name: "paste-uptime".to_owned(),
                description: "Paste system uptime".to_owned(),
                plugin: Some("cmds".to_owned()),
            },
            CommandRow {
                name: "git-status".to_owned(),
                description: "Show git status".to_owned(),
                plugin: Some("cmds".to_owned()),
            },
        ],
        "the sync carries name + description in registration order: {events:?}"
    );
    assert_eq!(commands[0].id(), "script/paste-uptime");
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("command 'paste-uptime' registered"))
            .count(),
        1,
        "each registration costs exactly one line: {lines:?}"
    );
}

/// The sync names the plugin behind each row (plugin-audience): a
/// load-time registration reports its script's id, and an entry no
/// scan stamped reports `None` — the ownerless shape stays
/// representable, never a read error.
#[test]
fn the_commands_sync_reports_each_owner() {
    let dir = TempDir::new("command-owner");
    script(
        &dir,
        "owned.lua",
        &format!("{PORT}\nd.command('greet', 'Greet', function(p) end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::CommandsSync { .. }),
        LONG_WAIT,
    );
    let commands = command_sync(&events).expect("the load must report the live command set");
    assert_eq!(
        commands,
        vec![CommandRow {
            name: "greet".to_owned(),
            description: "Greet".to_owned(),
            plugin: Some("owned".to_owned()),
        }],
        "a load-time registration carries its script's id: {events:?}"
    );
    // An entry with no owner field (the registry's shape for a
    // handler registered from inside a handler) syncs as `None`.
    let lua = Lua::new();
    let registry = lua.create_table().expect("the registry table");
    let entry = lua.create_table().expect("the entry");
    entry.set("name", "ghost").expect("the name");
    entry
        .set("description", "Ownerless")
        .expect("the description");
    let handler = lua.create_function(|_, ()| Ok(())).expect("the handler");
    entry.set("handler", handler).expect("the handler seat");
    registry.set(1, entry).expect("the seat");
    let (events_tx, events_rx) = mpsc::channel();
    sync_commands(&registry, &events_tx);
    let report = events_rx.recv_timeout(LONG_WAIT).expect("the report lands");
    let HostEvent::CommandsSync { commands } = report else {
        panic!("the sync sends one CommandsSync and nothing else: {report:?}");
    };
    assert_eq!(
        commands,
        vec![CommandRow {
            name: "ghost".to_owned(),
            description: "Ownerless".to_owned(),
            plugin: None,
        }],
        "an ownerless entry reports None, never an error"
    );
}

// --- the runtime sheet (style-engine SE3) ---

/// Every event until the host goes quiet (200 ms with no event):
/// the styles verb's whole reaction to one load, sync reports
/// included.
fn all_events_until_quiet(host: &LuaHost) -> Vec<HostEvent> {
    let mut events = Vec::new();
    loop {
        match host.events.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => events.push(event),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
        }
    }
}

/// The `StylesSync` reports from a drained event list, in arrival
/// order.
fn styles_syncs(events: &[HostEvent]) -> Vec<(String, Vec<crate::core::style_engine::Rule>)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::StylesSync { plugin, rules } => Some((plugin.clone(), rules.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn the_styles_verb_reports_the_whole_sheet_per_call_and_drops_shapes() {
    let dir = TempDir::new("stylesverb");
    script(
        &dir,
        "styler.lua",
        &format!(
            "{PORT}\n\
                 d.styles({{\n\
                   {{ selector = 'band.right', declarations = {{ color = 'red' }} }},\n\
                 }})\n\
                 d.styles({{\n\
                   {{ selector = '.warn', declarations = {{ color = 'red', frob = 'x' }} }},\n\
                   {{ selector = 'tab.active', declarations = {{ color = 'accent' }} }},\n\
                 }})\n\
                 d.styles({{\n\
                   {{ selector = '', declarations = {{ color = 'red' }} }},\n\
                 }})\n\
                 d.styles('not an array')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = all_events_until_quiet(&host);
    let syncs = styles_syncs(&events);
    // Three usable calls, one report each; the fourth raised (the
    // string argument crosses no table) — the standing error path.
    assert_eq!(syncs.len(), 3, "{events:?}");
    let (plugin, first) = &syncs[0];
    assert_eq!(plugin, "styler");
    assert_eq!(first.len(), 1);
    // The second call's sheet replaces the caller's: the report
    // carries the second call's rules, not the first's.
    let (_, second) = &syncs[1];
    assert_eq!(second.len(), 2);
    // The bad rule dropped with its line; the good rule stands.
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("the selector '' does not parse")),
        "the junk selector's drop line: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("ignoring unknown style property 'frob'")),
        "the declaration drop line rides the report's logs: {lines:?}"
    );
}

#[test]
fn the_runtime_sheet_dies_with_its_interpreter() {
    let dir = TempDir::new("sheetlife");
    script(
        &dir,
        "styler.lua",
        &format!(
            "{PORT}\n\
                 d.styles({{ {{ selector = '.live', declarations = {{ color = 'red' }} }} }})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::StylesSync { .. }),
        LONG_WAIT,
    );
    assert_eq!(styles_syncs(&events).len(), 1, "{events:?}");
    // The reload: the interpreter dies, one StylesReset marker,
    // and the reload's own re-run of the script re-reports the
    // sheet (the script calls styles again from its top).
    host.send(HostCommand::Reload);
    let events = all_events_until_quiet(&host);
    let reset = events
        .iter()
        .filter(|event| matches!(event, HostEvent::StylesReset))
        .count();
    assert!(reset >= 1, "the birth marker rides the reload: {events:?}");
    // The fresh generation re-ran the script: a fresh report.
    let syncs = styles_syncs(&events);
    assert!(
        !syncs.is_empty(),
        "the re-run's own styles call re-reports: {events:?}"
    );
}

#[test]
fn a_duplicate_command_registration_replaces_with_one_line() {
    let dir = TempDir::new("replaced");
    script(
        &dir,
        "twice.lua",
        &format!(
            "{PORT}\n\
                 d.command('greet', 'first description', function(p) end)\n\
                 d.command('greet', 'second description', function(p) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::CommandsSync { .. }),
        LONG_WAIT,
    );
    let commands = command_sync(&events).expect("the load must report");
    assert_eq!(
        commands,
        vec![CommandRow {
            name: "greet".to_owned(),
            description: "second description".to_owned(),
            plugin: Some("twice".to_owned()),
        }],
        "one live seat per name, the last registration's description: {events:?}"
    );
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("command 'greet' replaced"))
            .count(),
        1,
        "the replacement costs exactly one line: {lines:?}"
    );
}

#[test]
fn invalid_command_names_reject_at_the_port_with_one_line() {
    let dir = TempDir::new("badname");
    let overlong = "x".repeat(65);
    script(
        &dir,
        "bad.lua",
        &format!(
            "{PORT}\n\
                 d.command('Bad Name', 'uppercase and space', function(p) end)\n\
                 d.command('', 'empty name', function(p) end)\n\
                 d.command('{overlong}', 'overlong name', function(p) end)\n\
                 d.command('good-name', 'the one that lands', function(p) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::CommandsSync { .. }),
        LONG_WAIT,
    );
    let commands = command_sync(&events).expect("the load must report");
    assert_eq!(
        commands,
        vec![CommandRow {
            name: "good-name".to_owned(),
            description: "the one that lands".to_owned(),
            plugin: Some("bad".to_owned()),
        }],
        "only the valid name registers: {events:?}"
    );
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    for rejected in ["Bad Name", overlong.as_str()] {
        assert_eq!(
            lines.iter().filter(|line| line.contains(rejected)).count(),
            1,
            "the invalid name {rejected:?} costs exactly one line: {lines:?}"
        );
    }
    // The empty name's line is the empty-shaped one; its own count
    // rides the shared "would not register" wording.
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("would not register"))
            .count(),
        3,
        "three invalid registrations, one line each: {lines:?}"
    );
}

#[test]
fn a_reload_clears_the_command_registry_until_reregistration() {
    let dir = TempDir::new("cmdreload");
    let registering = |desc: &str| format!("{PORT}\nd.command('greet', '{desc}', function(p) end)");
    script(&dir, "cmd.lua", &registering("v1"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::CommandsSync { .. }),
        LONG_WAIT,
    );
    assert!(
        command_sync(&first).is_some_and(|commands| commands.len() == 1),
        "the first load reports the command: {first:?}"
    );
    // The script stops registering: the reload clears the registry
    // (the empty report included), and the row set follows.
    script(
        &dir,
        "cmd.lua",
        &format!("{PORT}\nprint('no commands now')"),
    );
    host.send(HostCommand::Reload);
    let second = events_until(
        &host,
        |event| matches!(event, HostEvent::CommandsSync { commands } if commands.is_empty()),
        LONG_WAIT,
    );
    assert!(
        command_sync(&second).is_some_and(|commands| commands.is_empty()),
        "a reload into no registrations clears the registry: {second:?}"
    );
    // Re-registration resumes on the next reload.
    script(&dir, "cmd.lua", &registering("v2"));
    host.send(HostCommand::Reload);
    let third = events_until(
        &host,
        |event| {
            matches!(
                event,
                HostEvent::CommandsSync { commands }
                    if commands.len() == 1
                        && commands[0].description == "v2"
            )
        },
        LONG_WAIT,
    );
    assert!(
        command_sync(&third).is_some_and(|commands| commands.len() == 1),
        "the re-registered command reports again: {third:?}"
    );
}

// --- command dispatch (script-commands spec, task SC2) ---

#[test]
fn a_command_dispatch_runs_the_handler_with_the_ctx_tab() {
    let dir = TempDir::new("runcmd");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('greet', 'Greet the tab', function(p)\n\
                   print('greet tab ' .. tostring(p.tab))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "greet".to_owned(),
        tab: 7,
    });
    // The dispatch wakes the host (the lazy pin), the load
    // reports, and the handler answers — drain to the match, then
    // to quiet so the no-reply assertion sees the whole reaction.
    let mut events = events_until(&host, |event| matches!(event, HostEvent::Log(_)), LONG_WAIT);
    events.extend(events_until_quiet(&host));
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("greet tab 7"))
            .count(),
        1,
        "the handler runs with the ctx tab: {lines:?}"
    );
    // No reply arm exists to wait on: everything beside the logs
    // is a sync report from the load (every registry and provider
    // seat reports on every load), never a dispatch answer.
    for event in &events {
        assert!(
            matches!(
                event,
                HostEvent::Log(_)
                        | HostEvent::CommandsSync { .. }
                        | HostEvent::TabTitleProvider { .. }
                        | HostEvent::TabChipsProvider { .. }
                        | HostEvent::TabRowsProvider { .. }
                        | HostEvent::PanelViewsSync { .. }
                        | HostEvent::PanelAnswer { .. }
                        // The generation births send one marker
                        // each (SE3): a sync report, never a
                        // dispatch answer.
                        | HostEvent::StylesReset
                        // The same births report the progress seat
                        // empty (progress-slot spec), beside the
                        // marker: a report, never a dispatch answer.
                        | HostEvent::Progress { item: None }
            ),
            "a command dispatch has no reply arm: {event:?}"
        );
    }
}

#[test]
fn an_unknown_command_dispatches_to_nobody_with_one_line() {
    let dir = TempDir::new("ghost");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('real', 'The live one', function(p) print('real ran') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "ghost".to_owned(),
        tab: 1,
    });
    let lines = logs_until(&host, |line| line.contains("ghost"), LONG_WAIT);
    assert_eq!(
        lines.iter().filter(|line| line.contains("ghost")).count(),
        1,
        "the unknown id costs exactly one line: {lines:?}"
    );
    // The host and the live command are unaffected.
    host.send(HostCommand::RunCommand {
        name: "real".to_owned(),
        tab: 2,
    });
    let second = logs_until(&host, |line| line.contains("real ran"), LONG_WAIT);
    assert!(
        second.iter().any(|line| line.contains("real ran")),
        "the live command still answers: {second:?}"
    );
}

#[test]
fn a_raising_command_handler_costs_one_line_and_siblings_survive() {
    let dir = TempDir::new("boomcmd");
    script(
        &dir,
        "cmds.lua",
        &format!(
            "{PORT}\n\
                 d.command('boom', 'Raises', function(p) error('kaboom') end)\n\
                 d.command('fine', 'Behaves', function(p) print('fine ran') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "boom".to_owned(),
        tab: 3,
    });
    let first = logs_until(&host, |line| line.contains("kaboom"), LONG_WAIT);
    assert_eq!(
        first.iter().filter(|line| line.contains("kaboom")).count(),
        1,
        "the handler's raise costs exactly one line: {first:?}"
    );
    host.send(HostCommand::RunCommand {
        name: "fine".to_owned(),
        tab: 4,
    });
    let second = logs_until(&host, |line| line.contains("fine ran"), LONG_WAIT);
    assert!(
        second.iter().any(|line| line.contains("fine ran")),
        "the sibling command answers after the raise: {second:?}"
    );
}

// --- the per-tab plugin scope (plugin-audience) ---

/// Scope `tab` to `plugins` alone: one whole-map push.
fn scope(host: &LuaHost, tab: u32, plugins: &[&str]) {
    host.send(HostCommand::SetTabScopes {
        scopes: TabScopes::from([(
            tab,
            plugins.iter().map(|plugin| (*plugin).to_owned()).collect(),
        )]),
    });
}

/// Emit `event` for `tab`, the engine events' payload shape.
fn emit_tab(host: &LuaHost, event: &str, tab: u32) {
    host.send(HostCommand::Emit {
        event: event.to_owned(),
        payload: serde_json::json!({ "tab": tab }),
    });
}

/// Two plugins, `a` and `b`, each printing when it hears `evt`.
fn two_listeners(dir: &TempDir) {
    script(
        dir,
        "a.lua",
        &format!("{PORT}\nd.on('evt', function() print('a', 'saw') end)"),
    );
    script(
        dir,
        "b.lua",
        &format!("{PORT}\nd.on('evt', function() print('b', 'saw') end)"),
    );
}

#[test]
fn an_emit_for_a_scoped_tab_reaches_only_the_allowed_plugins() {
    let dir = TempDir::new("scope-emit");
    two_listeners(&dir);
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "tab 7 is scoped to a, so b's handler is left out"
    );
    emit_tab(&host, "evt", 8);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
        "tab 8 is absent from the map: the bus, in registration order"
    );
}

#[test]
fn an_emit_with_no_tab_or_no_scope_is_the_bus() {
    let dir = TempDir::new("scope-bus");
    two_listeners(&dir);
    let host = LuaHost::new(&dir.0);
    scope(&host, 8, &["a"]);
    emit(&host, "evt");
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
        "an emit whose payload carries no tab is never scoped"
    );
    host.send(HostCommand::Emit {
        event: "evt".to_owned(),
        payload: serde_json::json!({ "tab": "seven" }),
    });
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
        "a tab the payload does not spell as a number names no scope"
    );
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
        "a tab the map does not list is the bus"
    );
    emit_tab(&host, "evt", 8);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "the control: the map was in force, and scoped tab 8 alone"
    );
}

#[test]
fn a_nested_scripted_emit_inherits_the_tab_scope() {
    let dir = TempDir::new("scope-nested");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('outer', function() d.emit('inner', {{}}) end)\n\
                 d.on('inner', function() print('a', 'inner') end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.on('inner', function() print('b', 'inner') end)"),
    );
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    emit_tab(&host, "outer", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tinner".to_owned()],
        "the nested emit reads the enclosing dispatch's ctx tab, so it inherits tab 7's scope"
    );
    emit_tab(&host, "outer", 8);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tinner".to_owned(), "b\tinner".to_owned()],
        "an unscoped tab's nested emit is the bus"
    );
}

#[test]
fn an_ownerless_handler_is_skipped_under_a_scoped_tab_and_runs_under_an_unscoped_one() {
    let dir = TempDir::new("scope-ownerless");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('arm', function()\n\
                 d.on('evt', function() print('ownerless', 'saw') end)\n\
                 end)\n\
                 d.on('evt', function() print('a', 'saw') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // A handler registered from inside a handler carries no owner.
    emit(&host, "arm");
    let _ = logs_until_quiet(&host);
    scope(&host, 7, &["a"]);
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "the ownerless handler is in no scope, so a scoped tab leaves it out"
    );
    emit_tab(&host, "evt", 8);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned(), "ownerless\tsaw".to_owned()],
        "on the bus both run, in registration order"
    );
}

#[test]
fn set_tab_scopes_replaces_the_whole_map() {
    let dir = TempDir::new("scope-replace");
    two_listeners(&dir);
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "tab 7 starts scoped to a"
    );
    // The next push is the whole truth, never a merge: tab 7
    // leaves the map, and tab 8 enters it.
    scope(&host, 8, &["a"]);
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned(), "b\tsaw".to_owned()],
        "a tab the push no longer lists is back on the bus"
    );
    emit_tab(&host, "evt", 8);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "a tab the push newly lists is scoped"
    );
}

#[test]
fn the_tab_scopes_survive_a_reload() {
    let dir = TempDir::new("scope-reload");
    two_listeners(&dir);
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "tab 7 is scoped before the reload"
    );
    // The reload recreates the interpreter whole. The map is
    // host-thread state, so it stays in force.
    host.send(HostCommand::Reload);
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("loaded a")),
        "the reload rebuilt the generation: {lines:?}"
    );
    emit_tab(&host, "evt", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tsaw".to_owned()],
        "the scope outlives the interpreter that stood when it was pushed"
    );
}

/// Run `name` from `tab`, a chord press's shape.
fn press_tab(host: &LuaHost, name: &str, tab: u32) {
    host.send(HostCommand::RunCommand {
        name: name.to_owned(),
        tab,
    });
}

#[test]
fn a_command_run_outside_the_tab_scope_is_dropped_with_one_line() {
    let dir = TempDir::new("scope-run");
    script(
        &dir,
        "a.lua",
        &format!("{PORT}\nd.command('a-run', 'A', function() print('a', 'ran') end)"),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.command('b-run', 'B', function() print('b', 'ran') end)"),
    );
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    press_tab(&host, "b-run", 7);
    let lines = logs_until_quiet(&host);
    assert!(
        prints(&lines).is_empty(),
        "b's command never runs on a tab scoped to a: {lines:?}"
    );
    assert_eq!(
        lines.iter().filter(|line| line.contains("dropped")).count(),
        1,
        "the drop costs exactly one line: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "command 'b-run' dropped: b is outside tab 7's plugin scope"),
        "the line names the command, its plugin, and the tab: {lines:?}"
    );
    press_tab(&host, "a-run", 7);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["a\tran".to_owned()],
        "the allowed plugin's command runs on the scoped tab"
    );
    press_tab(&host, "b-run", 8);
    assert_eq!(
        prints(&logs_until_quiet(&host)),
        ["b\tran".to_owned()],
        "an unscoped tab runs b's command as before"
    );
}

#[test]
fn an_excluded_command_never_activates_its_lazy_plugin() {
    let dir = TempDir::new("scope-lazy");
    manifest(
        &dir,
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
    );
    script(
        &dir,
        "lazy.lua",
        &format!("{PORT}\nd.command('go', 'Go', function() print('lazy', 'ran') end)"),
    );
    let host = LuaHost::new(&dir.0);
    scope(&host, 1, &["someone-else"]);
    press_tab(&host, "go", 1);
    let lines = logs_until_quiet(&host);
    assert!(prints(&lines).is_empty(), "nothing runs: {lines:?}");
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("activating for command")),
        "the drop comes ahead of the activation gate, so no activation line: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("loaded lazy")),
        "the lazy plugin's script never loads for a dropped run: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "command 'go' dropped: lazy is outside tab 1's plugin scope"),
        "the line names the lazy declarer as the owner: {lines:?}"
    );
    // The control: the same press on an unscoped tab pays the
    // activation, so the fixture would have activated.
    host.send(HostCommand::SetTabScopes {
        scopes: TabScopes::new(),
    });
    press_tab(&host, "go", 1);
    let lines = logs_until_quiet(&host);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("lazy: activating for command 'go'")),
        "unscoped, the press activates the declarer: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["lazy\tran".to_owned()],
        "and the press dispatches on the fresh generation"
    );
}

#[test]
fn a_scoped_tab_is_left_out_of_the_title_ask_and_the_chips_ask() {
    // What a seat printed after a marker, per ask: the tabs it was
    // shown, without the host's log prefix.
    let shown = |events: &[HostEvent], marker: &str| -> Vec<String> {
        log_lines(events)
            .iter()
            .filter_map(|line| bare(line).strip_prefix(marker))
            .map(str::to_owned)
            .collect()
    };
    let titles_of = |events: &[HostEvent], token: u64| {
        events
            .iter()
            .find_map(|event| match event {
                HostEvent::TabTitles {
                    token: at, values, ..
                } if *at == token => Some(values.clone()),
                _ => None,
            })
            .expect("the reply lands")
    };
    let chips_of = |events: &[HostEvent], token: u64| {
        events
            .iter()
            .find_map(|event| match event {
                HostEvent::TabChips {
                    token: at, values, ..
                } if *at == token => Some(values.clone()),
                _ => None,
            })
            .expect("the reply lands")
    };
    let dir = TempDir::new("scope-asks");
    // The title seat belongs to `b` alone. The chips seat holds a
    // source from each plugin (tab-chips-compose: a scope per
    // source), and each prints the tabs it is shown: the title
    // provider one ctx per call, a chips source the whole list in
    // one call. `a`'s source decorates every tab it is shown.
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                 local seen = {{}}\n\
                 local out = {{}}\n\
                 for _, tab in ipairs(tabs) do\n\
                 seen[#seen + 1] = tostring(tab.id)\n\
                 out[tab.id] = {{ badge = 'a' .. tostring(tab.id) }}\n\
                 end\n\
                 print('achips', table.concat(seen, ','))\n\
                 return out\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                 print('title', tostring(p.tab))\n\
                 return 't' .. p.tab\n\
                 end)\n\
                 d.tab_chips(function(tabs)\n\
                 local seen = {{}}\n\
                 for _, tab in ipairs(tabs) do seen[#seen + 1] = tostring(tab.id) end\n\
                 print('chips', table.concat(seen, ','))\n\
                 return {{}}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // Tab 7 admits `a` alone, so `b`'s seats are left out of it;
    // tab 9 admits `c` alone, a plugin with no seat, so nobody is
    // admitted to it.
    host.send(HostCommand::SetTabScopes {
        scopes: TabScopes::from([
            (7, ["a"].into_iter().map(str::to_owned).collect()),
            (9, ["c"].into_iter().map(str::to_owned).collect()),
        ]),
    });
    ask_titles(&host, 1, &[(7, "seven"), (8, "eight"), (9, "nine")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        shown(&events, "title\t"),
        ["8".to_owned()],
        "the title provider is shown tab 8 alone: {events:?}"
    );
    assert_eq!(
        titles_of(&events, 1),
        vec![TabTitleValue {
            tab: 8,
            title: Some("t8".to_owned()),
        }],
        "the reply omits the scoped tabs: {events:?}"
    );
    ask_chips(
        &host,
        2,
        &[
            chips_row(7, "seven"),
            chips_row(8, "eight"),
            chips_row(9, "nine"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 2, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        shown(&events, "chips\t"),
        ["8".to_owned()],
        "`b`'s source is shown tab 8 alone, its owner's list: {events:?}"
    );
    assert_eq!(
        shown(&events, "achips\t"),
        ["7,8".to_owned()],
        "`a`'s source is shown tab 7 beside it, its own owner's list: {events:?}"
    );
    let values = chips_of(&events, 2);
    let asked: Vec<u32> = values.iter().map(|value| value.tab).collect();
    assert_eq!(
        asked,
        [7, 8],
        "the reply covers every tab some source was asked about, and omits the tab no source may reach: {events:?}"
    );
    assert_eq!(
        values,
        vec![
            TabChipValue {
                tab: 7,
                decoration: Some(TabDecoration {
                    badge: Some("a7".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 8,
                decoration: Some(TabDecoration {
                    badge: Some("a8".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
        ],
        "a tab `b` is left out of wears `a`'s answer alone: {events:?}"
    );
    // The control: with every tab unscoped, each source is shown
    // the whole list.
    host.send(HostCommand::SetTabScopes {
        scopes: TabScopes::new(),
    });
    ask_titles(&host, 3, &[(7, "seven"), (8, "eight"), (9, "nine")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        shown(&events, "title\t"),
        ["7".to_owned(), "8".to_owned(), "9".to_owned()],
        "an unscoped tab's entry is asked as before: {events:?}"
    );
    ask_chips(
        &host,
        4,
        &[
            chips_row(7, "seven"),
            chips_row(8, "eight"),
            chips_row(9, "nine"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 4, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        shown(&events, "chips\t"),
        ["7,8,9".to_owned()],
        "the chips list carries every tab again: {events:?}"
    );
    assert_eq!(
        shown(&events, "achips\t"),
        ["7,8,9".to_owned()],
        "and so does the other source's: {events:?}"
    );
}

// --- the menu run's ctx (context-menu-rows, CM3) ---

/// A plugin whose one command prints the ctx keys it saw, sorted,
/// and the site's three values beside the tab.
fn ctx_script() -> String {
    format!(
        "{PORT}\n\
             local function show(p)\n\
               local names = {{}}\n\
               for key in pairs(p) do names[#names + 1] = key end\n\
               table.sort(names)\n\
               print('ctx ' .. table.concat(names, ','))\n\
             print('site ' .. tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
             end\n\
             d.command('show', 'Show the ctx', show)"
    )
}

/// A site with all three values set.
fn full_site() -> MenuSite {
    MenuSite {
        selection: Some("git status".to_owned()),
        word: Some("status".to_owned()),
        cwd: Some("/home/jpt/src".to_owned()),
    }
}

/// A menu row's pick of `name`, run in `tab` over `site`.
fn menu_press(host: &LuaHost, name: &str, tab: u32, site: MenuSite) {
    host.send(HostCommand::RunMenuCommand {
        name: name.to_owned(),
        tab,
        site,
    });
}

#[test]
fn a_menu_run_gives_the_handler_exactly_five_ctx_keys() {
    // The handler sorts the keys it sees, so the pin never depends
    // on a table's iteration order.
    let dir = TempDir::new("menu-run-ctx");
    script(&dir, "ctx.lua", &ctx_script());
    let host = LuaHost::new(&dir.0);
    menu_press(&host, "show", 4, full_site());
    let lines = logs_until(&host, |line| line.contains("site 4|"), LONG_WAIT);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("ctx cwd,selection,settings,tab,word")),
        "exactly the five keys: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("site 4|git status|status|/home/jpt/src")),
        "each with the site's value: {lines:?}"
    );
    // A site with nothing set reads as nil in the handler: the
    // key is absent, never a null userdata (the ruling's "or nil").
    menu_press(&host, "show", 2, MenuSite::default());
    let lines = logs_until(&host, |line| line.contains("site 2|"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("site 2|nil|nil|nil")),
        "an empty site: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("ctx settings,tab")),
        "the three keys are absent, not null: {lines:?}"
    );
}

/// The label mirror rides no load and every command run's ctx
/// carries the ctx tab's label when it has one — a chord/palette
/// run and a menu run alike — and no key when it has none.
#[test]
fn the_label_mirror_carries_a_context_label_on_every_run() {
    let dir = TempDir::new("label-ctx");
    script(
        &dir,
        "ctx.lua",
        &format!(
            "{PORT}\n\
                 local function show(p)\n\
                   local names = {{}}\n\
                   for key in pairs(p) do names[#names + 1] = key end\n\
                   table.sort(names)\n\
                   print('ctx ' .. table.concat(names, ','))\n\
                   print('label ' .. tostring(p.label and p.label.text) .. '|' .. tostring(p.label and p.label.color))\n\
                 end\n\
                 d.command('show', 'Show the ctx', show)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // A run before any label is pushed: two keys, and no label.
    host.send(HostCommand::RunCommand {
        name: "show".to_owned(),
        tab: 8,
    });
    let lines = logs_until(&host, |line| line.contains("label nil|nil"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("ctx settings,tab")),
        "no label on a tab with none: {lines:?}"
    );
    // The push is passive: no load rides it.
    host.send(HostCommand::TabLabelsSync {
        labels: vec![(
            7,
            TabLabel {
                text: "prod".to_owned(),
                color: "red".to_owned(),
            },
        )],
    });
    let passive = events_until_quiet(&host);
    assert!(
        !log_lines(&passive)
            .into_iter()
            .any(|line| line.contains("loaded ctx")),
        "the label push rides no load: {passive:?}"
    );
    // A palette run on the labelled tab sees the label.
    host.send(HostCommand::RunCommand {
        name: "show".to_owned(),
        tab: 7,
    });
    let lines = logs_until(&host, |line| line.contains("label prod|red"), LONG_WAIT);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("ctx label,settings,tab")),
        "the label is the third key: {lines:?}"
    );
    // A menu run sees it beside the site's keys.
    menu_press(&host, "show", 7, full_site());
    let lines = logs_until(&host, |line| line.contains("site 7|git status|"), LONG_WAIT);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("ctx cwd,label,selection,settings,tab,word")),
        "the label rides beside the site's keys: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("label prod|red")),
        "the label rides a menu run too: {lines:?}"
    );
}

#[test]
fn a_palette_run_keeps_its_two_key_ctx() {
    // The same handler, run from the palette: `settings` and `tab`
    // alone, and the three site keys nil.
    let dir = TempDir::new("palette-run-ctx");
    script(&dir, "ctx.lua", &ctx_script());
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "show".to_owned(),
        tab: 7,
    });
    let lines = logs_until(&host, |line| line.contains("site 7|"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("ctx settings,tab")),
        "exactly the two keys: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("site 7|nil|nil|nil")),
        "no site on a palette run: {lines:?}"
    );
}

#[test]
fn a_menu_run_activates_a_lazy_plugin_like_a_palette_run() {
    let dir = TempDir::new("menu-run-lazy");
    manifest(
        &dir,
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
    );
    script(
        &dir,
        "lazy.lua",
        &format!(
            "{PORT}\n\
                 d.command('go', 'Go', function(p)\n\
                   print('go ' .. tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let lines = logs_until_quiet(&host);
    assert!(
        !lines.iter().any(|line| line.contains("loaded lazy")),
        "a lazy plugin loads nothing at the mark: {lines:?}"
    );
    // The menu run pays the load with the palette's own line, then
    // runs with the five keys.
    menu_press(
        &host,
        "go",
        1,
        MenuSite {
            selection: Some("x".to_owned()),
            ..MenuSite::default()
        },
    );
    let lines = logs_until_quiet(&host);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("lazy: activating for command 'go'")),
        "the gate names the activation: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded lazy")),
        "the recreation loads the activated plugin: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("go 1|x|nil|nil")),
        "the run reaches the handler with its site: {lines:?}"
    );
}

// --- the wake: a summon wakes a sleeping plugin (panel-float, PF8) ---

/// A lazy plugin `id` declaring the Panel `panel`, its script
/// seating one view in it (and, with `command`, declaring that
/// command too).
fn lazy_declarer(dir: &TempDir, id: &str, panel: &str, command: Option<&str>) {
    let commands = command.map_or(String::new(), |command| {
        format!(r#", "commands": [{{ "id": "{command}", "description": "Go" }}]"#)
    });
    manifest(
        dir,
        id,
        &format!(r#"{{ "panels": [{{ "id": "{panel}", "title": "P" }}]{commands} }}"#),
    );
    script(
        dir,
        &format!("{id}.lua"),
        &format!(
            "{PORT}\n\
                 d.panel_view('mail-{id}', {{ container = 'right-rail', title = 'Mail', panel = '{panel}' }}, function()\n\
                   return {{ rows = {{}} }}\n\
                 end)\n\
                 d.command('go-{id}', 'Go', function() print('went {id}') end)"
        ),
    );
}

/// The wake's lines in `events`, in order, without their prefix.
fn wake_lines(events: &[HostEvent]) -> Vec<String> {
    the_lines(events)
        .into_iter()
        .filter(|line| line.contains("activating for panel"))
        .collect()
}

#[test]
fn summoning_a_declared_memberless_panel_wakes_an_inactive_lazy_declarer() {
    let dir = TempDir::new("panel-wake");
    lazy_declarer(&dir, "inbox", "inbox", None);
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let lines = logs_until_quiet(&host);
    assert!(
        !lines.iter().any(|line| line.contains("loaded inbox")),
        "a lazy plugin loads nothing at the mark: {lines:?}"
    );
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        wake_lines(&events),
        vec!["inbox: activating for panel 'inbox'".to_owned()],
        "the wake's line, once"
    );
    let lines = the_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded inbox"))
            .count(),
        1,
        "the reload loads the declarer, once: {lines:?}"
    );
    let rows = the_rows(&events).unwrap_or_default();
    assert!(
        rows.iter()
            .any(|row| row.id == "mail-inbox" && row.panel.as_deref() == Some("inbox")),
        "and the report that follows carries its view in the Panel: {events:?}"
    );
    // An awake declarer costs no line, and the bare report follows.
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert!(
        the_lines(&events).is_empty(),
        "an active declarer costs no line: {:?}",
        the_lines(&events)
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, HostEvent::PanelViewsSync { .. }))
            .count(),
        1,
        "one views report, so a parked summon always has the report it waits for"
    );
}

#[test]
fn two_plugins_declaring_one_panel_both_wake_in_id_order() {
    let dir = TempDir::new("panel-wake-two");
    lazy_declarer(&dir, "zed", "review", None);
    lazy_declarer(&dir, "alpha", "review", None);
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::WakePanel {
        id: "review".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        wake_lines(&events),
        vec![
            "alpha: activating for panel 'review'".to_owned(),
            "zed: activating for panel 'review'".to_owned(),
        ],
        "one line each, in id order"
    );
    let lines = the_lines(&events);
    for id in ["alpha", "zed"] {
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains(&format!("loaded {id}")))
                .count(),
            1,
            "{id} loads once: {lines:?}"
        );
    }
    let rows = the_rows(&events).unwrap_or_default();
    assert_eq!(rows.len(), 2, "one report carries both views: {rows:?}");
}

#[test]
fn a_command_press_behind_the_wake_is_served_on_the_reloaded_generation() {
    let dir = TempDir::new("panel-wake-press");
    lazy_declarer(&dir, "inbox", "inbox", Some("go-inbox"));
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    press(&host, "go-inbox");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("activating for panel 'inbox'"))
            .count(),
        1,
        "the wake: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("went inbox"))
            .count(),
        1,
        "the press served once, on the reloaded generation: {lines:?}"
    );
}

#[test]
fn a_wake_panel_riding_a_reload_burst_is_held_and_served_after_it() {
    let dir = TempDir::new("panel-wake-ride");
    lazy_declarer(&dir, "inbox", "inbox", None);
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::Reload);
    host.send(HostCommand::WakePanel {
        id: "inbox".to_owned(),
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        wake_lines(&events),
        vec!["inbox: activating for panel 'inbox'".to_owned()],
        "held through the reload, then served once: {events:?}"
    );
    let lines = the_lines(&events);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded inbox"))
            .count(),
        1,
        "and the declarer loads once: {lines:?}"
    );
}

#[test]
fn a_menu_run_riding_a_reload_burst_is_served_on_the_reloaded_generation() {
    let dir = TempDir::new("menu-run-reload");
    script(&dir, "ctx.lua", &ctx_script());
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    // The press lands right behind a reload: held through it, and
    // served once on the generation it builds.
    host.send(HostCommand::Reload);
    menu_press(&host, "show", 3, full_site());
    emit(&host, "wake");
    let lines = logs_until_quiet(&host);
    let served = lines
        .iter()
        .filter(|line| line.contains("site 3|git status|status|/home/jpt/src"))
        .count();
    assert_eq!(served, 1, "served once, site intact: {lines:?}");
}

#[test]
fn a_menu_run_of_an_unknown_command_dispatches_to_nobody_with_one_line() {
    let dir = TempDir::new("menu-run-ghost");
    script(&dir, "ctx.lua", &ctx_script());
    let host = LuaHost::new(&dir.0);
    menu_press(&host, "ghost", 1, full_site());
    let lines = logs_until(&host, |line| line.contains("ghost"), LONG_WAIT);
    assert_eq!(
        lines.iter().filter(|line| line.contains("ghost")).count(),
        1,
        "the unknown id costs exactly one line: {lines:?}"
    );
    // The host and the live command are unaffected.
    menu_press(&host, "show", 2, MenuSite::default());
    let second = logs_until(&host, |line| line.contains("site 2|"), LONG_WAIT);
    assert!(
        second
            .iter()
            .any(|line| line.contains("site 2|nil|nil|nil")),
        "the live command still answers: {second:?}"
    );
}

#[test]
fn a_raising_menu_run_handler_costs_one_line() {
    let dir = TempDir::new("menu-run-boom");
    script(
        &dir,
        "cmds.lua",
        &format!(
            "{PORT}\n\
                 d.command('boom', 'Raises', function(p) error('kaboom') end)\n\
                 d.command('fine', 'Behaves', function(p) print('fine ran') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    menu_press(&host, "boom", 3, full_site());
    let first = logs_until(&host, |line| line.contains("kaboom"), LONG_WAIT);
    assert_eq!(
        first.iter().filter(|line| line.contains("kaboom")).count(),
        1,
        "the handler's raise costs exactly one line: {first:?}"
    );
    menu_press(&host, "fine", 4, full_site());
    let second = logs_until(&host, |line| line.contains("fine ran"), LONG_WAIT);
    assert!(
        second.iter().any(|line| line.contains("fine ran")),
        "the sibling command answers after the raise: {second:?}"
    );
}

// --- send_text (script-commands spec, task SC3) ---

#[test]
fn send_text_carries_the_ctx_tab_and_returns_immediately() {
    let dir = TempDir::new("sendtext");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('paste-uptime', 'Paste uptime', function(p)\n\
                   d.send_text('uptime output\\n')\n\
                   print('returned from send_text')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "paste-uptime".to_owned(),
        tab: 5,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::SendText { .. }),
        LONG_WAIT,
    );
    // The request carries the ctx tab and the exact bytes,
    // verbatim — raw input, no wrapping, the newline the script
    // asked for included.
    let sent = events
        .iter()
        .find_map(|event| match event {
            HostEvent::SendText { tab, text } => Some((*tab, text.clone())),
            _ => None,
        })
        .expect("the outbound request lands");
    assert_eq!(sent, (5, "uptime output\n".to_owned()));
    // Immediate return: the line after the call runs, so the call
    // came back without waiting on the UI — waited for by name,
    // the reply surfaces' own rule.
    let tail = logs_until(
        &host,
        |line| line.contains("returned from send_text"),
        LONG_WAIT,
    );
    assert!(
        tail.iter()
            .any(|line| line.contains("returned from send_text")),
        "send_text returns before the handler continues: {tail:?}"
    );
}

#[test]
fn send_text_from_an_event_handler_uses_the_events_tab() {
    let dir = TempDir::new("sendbell");
    script(
        &dir,
        "ev.lua",
        &format!(
            "{PORT}\n\
                 d.on('bell', function(p) d.send_text('ring') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::Emit {
        event: "bell".to_owned(),
        payload: serde_json::json!({ "tab": 3 }),
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::SendText { .. }),
        LONG_WAIT,
    );
    // The verb is bus-global (spec assumption 2): an event
    // handler holds it too, and the payload's tab — the engine
    // events' own shape — is the ctx tab.
    let sent = events
        .iter()
        .find_map(|event| match event {
            HostEvent::SendText { tab, text } => Some((*tab, text.clone())),
            _ => None,
        })
        .expect("the outbound request lands");
    assert_eq!(sent, (3, "ring".to_owned()));
}

#[test]
fn send_text_without_a_ctx_tab_drops_with_one_line() {
    let dir = TempDir::new("orphan");
    // A load-time call — no dispatch, no ctx tab — drops with one
    // line and never reaches the channel.
    script(
        &dir,
        "orphan.lua",
        &format!("{PORT}\nd.send_text('orphan')"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until_quiet(&host);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::SendText { .. })),
        "no ctx tab, no request: {events:?}"
    );
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("send_text dropped: no ctx tab"))
            .count(),
        1,
        "the contextless call costs exactly one line: {lines:?}"
    );
}

// --- the three calls (clickable-text spec, link-hooks Task 5) ---

/// Every `HostEvent::OpenUrl` in the events, `(url, hide)` in
/// arrival order.
fn open_urls(events: &[HostEvent]) -> Vec<(String, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OpenUrl { url, hide } => Some((url.clone(), *hide)),
            _ => None,
        })
        .collect()
}

/// Every `HostEvent::RunRow` in the events, `(tab, name, args)` in
/// arrival order.
#[expect(clippy::type_complexity)]
fn row_runs(events: &[HostEvent]) -> Vec<(u32, String, Vec<(String, String)>)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::RunRow { tab, name, args } => Some((*tab, name.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn open_url_emits_its_host_event() {
    let dir = TempDir::new("open-url");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('open-it', 'Open it', function()\n\
                   d.open_url('https://example.org/a', {{ hide = true }})\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "open-it".to_owned(),
        tab: 4,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::OpenUrl { .. }),
        LONG_WAIT,
    );
    // The address verbatim and the option as written: one request,
    // fire-and-forget, `send_text`'s shape.
    assert_eq!(
        open_urls(&events),
        [("https://example.org/a".to_owned(), true)],
        "the outbound request lands once, with the address and the flag: {events:?}"
    );
}

#[test]
fn open_url_without_opts_hides_nothing() {
    let dir = TempDir::new("open-url-quiet");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('open-them', 'Open them', function()\n\
                   d.open_url('https://example.org/absent')\n\
                   d.open_url('https://example.org/nil', nil)\n\
                   d.open_url('https://example.org/empty', {{}})\n\
                   d.open_url('https://example.org/false', {{ hide = false }})\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "open-them".to_owned(),
        tab: 1,
    });
    let events = events_until_quiet(&host);
    // The four ways to say nothing about hiding — absent, nil, an
    // empty table, an explicit false — each land with `hide` false.
    assert_eq!(
        open_urls(&events),
        [
            ("https://example.org/absent".to_owned(), false),
            ("https://example.org/nil".to_owned(), false),
            ("https://example.org/empty".to_owned(), false),
            ("https://example.org/false".to_owned(), false),
        ],
        "hide is false whenever the call did not set it: {events:?}"
    );
}

#[test]
fn a_bad_open_url_shape_costs_one_line_and_emits_nothing() {
    let dir = TempDir::new("open-url-bad");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('open-bad', 'Open bad', function()\n\
                   d.open_url(42)\n\
                   d.open_url()\n\
                   d.open_url('https://example.org', 'yes')\n\
                   d.open_url('https://example.org', {{ other = true }})\n\
                   d.open_url('https://example.org', {{ hide = 'yes' }})\n\
                   print('after the bad calls')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "open-bad".to_owned(),
        tab: 1,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("after the bad calls")),
        LONG_WAIT,
    );
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    let refused: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("open_url rejected"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        refused,
        [
            "dropterm: plugins: open_url rejected: the address is of type integer, not string",
            "dropterm: plugins: open_url rejected: the address is of type nil, not string",
            "dropterm: plugins: open_url rejected: the options are a string, not a table",
            "dropterm: plugins: open_url rejected: unknown option 'other' (hide)",
            "dropterm: plugins: open_url rejected: hide is of type string, not boolean",
        ],
        "each bad shape costs exactly one line, naming it: {lines:?}"
    );
    assert!(
        open_urls(&events).is_empty(),
        "no bad call reaches the channel: {events:?}"
    );
    // The wait ended on the line after the calls, so no raise
    // reached the handler: it ran on past every bad one.
}

#[test]
fn hide_emits_its_host_event() {
    let dir = TempDir::new("hide");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('go-away', 'Go away', function() d.hide() end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "go-away".to_owned(),
        tab: 1,
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, HostEvent::Hide))
            .count(),
        1,
        "one hide request lands: {events:?}"
    );
}

#[test]
fn run_emits_a_row_run_for_the_ctx_tab() {
    let dir = TempDir::new("run-row");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('open-tab', 'Open tab', function() d.run('new-tab') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "open-tab".to_owned(),
        tab: 7,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::RunRow { .. }),
        LONG_WAIT,
    );
    // The row's id verbatim, the handler's ctx tab, and no
    // arguments until dropterm-scheme gives the call its second one.
    assert_eq!(
        row_runs(&events),
        [(7, "new-tab".to_owned(), Vec::new())],
        "the outbound request lands once, on the ctx tab: {events:?}"
    );
}

#[test]
fn run_with_no_ctx_tab_drops_with_one_line() {
    let dir = TempDir::new("run-orphan");
    // A load-time call — no dispatch, no ctx tab — drops with one
    // line, `send_text`'s rule, and never reaches the channel.
    script(&dir, "orphan.lua", &format!("{PORT}\nd.run('orphan')"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let events = events_until_quiet(&host);
    assert!(
        row_runs(&events).is_empty(),
        "no ctx tab, no request: {events:?}"
    );
    assert_eq!(
        log_lines(&events)
            .iter()
            .filter(|line| line.contains("run dropped: no ctx tab"))
            .count(),
        1,
        "the contextless call costs exactly one line: {events:?}"
    );
}

#[test]
fn a_bad_run_shape_costs_one_line_and_emits_nothing() {
    let dir = TempDir::new("run-bad");
    script(
        &dir,
        "cmd.lua",
        &format!(
            "{PORT}\n\
                 d.command('run-bad', 'Run bad', function()\n\
                   d.run(42)\n\
                   d.run()\n\
                   print('after the bad calls')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "run-bad".to_owned(),
        tab: 1,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("after the bad calls")),
        LONG_WAIT,
    );
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    let refused: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("run rejected"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        refused,
        [
            "dropterm: plugins: run rejected: the name is of type integer, not string",
            "dropterm: plugins: run rejected: the name is of type nil, not string",
        ],
        "each bad shape costs exactly one line, naming it: {lines:?}"
    );
    assert!(
        row_runs(&events).is_empty(),
        "no bad call reaches the channel: {events:?}"
    );
}

// --- the activation machine (plugin-manifest PM2) ---

/// Write one fixture manifest: `plugin.json` in the plugin dir the
/// same id the `script` helper builds.
fn manifest(dir: &TempDir, id: &str, json: &str) {
    let plugin_dir = dir.join(id);
    fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    fs::write(plugin_dir.join("plugin.json"), json).expect("write fixture manifest");
}

fn press(host: &LuaHost, name: &str) {
    host.send(HostCommand::RunCommand {
        name: name.to_owned(),
        tab: 1,
    });
}

fn mark(host: &LuaHost, elapsed_ms: u64) {
    host.send(HostCommand::StartupMark { elapsed_ms });
}

#[test]
fn a_lazy_manifest_plugin_costs_zero_interpreter_work_until_its_dispatch() {
    let dir = TempDir::new("lazy-manifest");
    manifest(
        &dir,
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
    );
    script(
        &dir,
        "lazy.lua",
        &format!("{PORT}\nd.command('go', 'Go', function() print('go ran') end)"),
    );
    let host = LuaHost::new(&dir.0);
    // The mark is a work item: it spawns the host and scans, but
    // the lazy plugin joins nothing.
    mark(&host, 10);
    let lines = logs_until_quiet(&host);
    assert!(host.spawned(), "the mark materialized the host");
    assert!(
        !lines.iter().any(|line| line.contains("loaded lazy")),
        "a lazy plugin loads nothing at the mark: {lines:?}"
    );
    // The first press pays the load, then dispatches.
    press(&host, "go");
    let lines = logs_until_quiet(&host);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("lazy: activating for command 'go'")),
        "the gate names the activation: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded lazy")),
        "the recreation loads the activated plugin: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("go ran")),
        "the press dispatches on the fresh generation: {lines:?}"
    );
}

#[test]
fn on_startup_loads_at_the_first_work_item() {
    let dir = TempDir::new("on-startup");
    manifest(&dir, "eager", r#"{ "activation": ["on_startup"] }"#);
    script(&dir, "eager.lua", &format!("{PORT}\nprint('eager up')"));
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("loaded eager")),
        "on_startup loads at the mark with no dispatch: {lines:?}"
    );
}

#[test]
fn on_startup_finished_under_the_window_activates_at_the_mark() {
    let dir = TempDir::new("under-window");
    manifest(
        &dir,
        "defer",
        r#"{ "activation": ["on_startup_finished"] }"#,
    );
    script(&dir, "defer.lua", &format!("{PORT}\nprint('defer up')"));
    let host = LuaHost::new(&dir.0);
    // The mark loads at itself; the later press's own line lands
    // after the load's — the ordering is the pin.
    mark(&host, 10);
    press(&host, "ghost");
    let lines = logs_until_quiet(&host);
    let loaded = lines
        .iter()
        .position(|line| line.contains("loaded defer"))
        .expect("the mark loaded the AfterStartup plugin");
    let nobody = lines
        .iter()
        .position(|line| line.contains("dispatched to nobody"))
        .expect("the press dispatched");
    assert!(
        loaded < nobody,
        "under the window the load lands before the later press: {lines:?}"
    );
}

#[test]
fn on_startup_finished_over_the_window_defers_to_the_idle_window() {
    let dir = TempDir::new("over-window");
    manifest(
        &dir,
        "defer",
        r#"{ "activation": ["on_startup_finished"] }"#,
    );
    script(&dir, "defer.lua", &format!("{PORT}\nprint('defer up')"));
    let host = LuaHost::new(&dir.0);
    // Past the window the mark defers: the queued press serves
    // first, the activation waits for the queue to drain.
    mark(&host, 100);
    press(&host, "ghost");
    let lines = logs_until_quiet(&host);
    let loaded = lines
        .iter()
        .position(|line| line.contains("loaded defer"))
        .expect("the idle window loaded the AfterStartup plugin");
    let nobody = lines
        .iter()
        .position(|line| line.contains("dispatched to nobody"))
        .expect("the press dispatched before the idle activation");
    assert!(
        nobody < loaded,
        "over the window the activation waits for the idle: {lines:?}"
    );
}

#[test]
fn the_active_set_survives_a_forced_teardown_recreation() {
    let dir = TempDir::new("survive-teardown");
    manifest(
        &dir,
        "lazy",
        r#"{
                "commands": [
                    { "id": "spin", "description": "Runaway" },
                    { "id": "hello", "description": "Prints" }
                ]
            }"#,
    );
    script(
        &dir,
        "lazy.lua",
        &format!(
            "{PORT}\n\
                 d.command('spin', 'Runaway', function() while true do end end)\n\
                 d.command('hello', 'Prints', function() print('hello from active') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    // The spin trips the hard cap: teardown, recreation.
    press(&host, "spin");
    let _ = logs_until(&host, |line| line.contains("hard cap"), LONG_WAIT);
    // The successor generation loads the same active set: the
    // press dispatches with no new activation.
    press(&host, "hello");
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("hello from active")),
        "the activated plugin survived the teardown: {lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("activating for command 'hello'")),
        "an active plugin's press never re-activates: {lines:?}"
    );
}

#[test]
fn a_declared_but_never_registered_slug_dispatches_to_nobody_with_one_line() {
    let dir = TempDir::new("ghost");
    manifest(
        &dir,
        "lazy",
        r#"{ "commands": [ { "id": "ghost", "description": "Nobody" } ] }"#,
    );
    script(
        &dir,
        "lazy.lua",
        &format!("{PORT}\nprint('registered nothing')"),
    );
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    press(&host, "ghost");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("dispatched to nobody"))
            .count(),
        1,
        "exactly one nobody line: {lines:?}"
    );
}

#[test]
fn skip_shapes_flow_through_the_log_arm_exactly_once_each() {
    let dir = TempDir::new("skips");
    // The loose file is the break's subject: a raw top-level .lua,
    // not a plugin dir.
    fs::write(dir.0.join("stray.lua"), "print('never loads')").expect("write the loose fixture");
    script(&dir, "Bad_Dir.lua", "print('never loads')");
    script(&dir, "ok.lua", &format!("{PORT}\nprint('fine')"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "x");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("skipped loose stray.lua"))
            .count(),
        1,
        "exactly one loose-skip line: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("skipped Bad_Dir:"))
            .count(),
        1,
        "exactly one non-slug skip line: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded ok")),
        "the slug dir still loads: {lines:?}"
    );
}

#[test]
fn a_reloaded_active_lazy_plugin_stays_active_for_the_session() {
    let dir = TempDir::new("reload-active");
    manifest(
        &dir,
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
    );
    script(
        &dir,
        "lazy.lua",
        &format!("{PORT}\nd.command('go', 'Go', function() print('go ran') end)"),
    );
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    press(&host, "go");
    let _ = logs_until_quiet(&host);
    // The watcher's wake rides the same command channel in tests:
    // the reload re-runs the scan and re-gates — the activated
    // plugin stays in the active set and loads with the recreation.
    host.send(HostCommand::Reload);
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("loaded lazy")),
        "the reload carries the active set: {lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("activating for command")),
        "staying active is not a re-activation: {lines:?}"
    );
}
// --- the settings carry (plugin-manifest PM4) ---

/// Write one fixture manifest with two rows (a string and a
/// boolean), the ctx-carry tests' common shape.
fn settings_manifest(dir: &TempDir, extra_activation: &str) {
    manifest(
        dir,
        "p",
        &format!(
            r#"{{ "commands": [ {{ "id": "show", "description": "Show" }} ],
                    "settings": [
                        {{ "key": "prefix", "type": "string", "label": "P", "default": "" }},
                        {{ "key": "enabled", "type": "boolean", "label": "E", "default": false }}
                    ]{extra_activation} }}"#
        ),
    );
}

fn sync(host: &LuaHost, prefix: &str) {
    let mut values = StoreValues::new();
    values.insert(
        "p".to_owned(),
        std::collections::BTreeMap::from([("prefix".to_owned(), serde_json::json!(prefix))]),
    );
    host.send(HostCommand::SettingsSync { values });
}

#[test]
fn settings_ride_the_command_ctx_with_defaults_for_unset_keys() {
    let dir = TempDir::new("carry-command");
    settings_manifest(&dir, "");
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show', function(p)\n\
                   print('prefix=' .. tostring(p.settings.prefix) .. ' enabled=' .. tostring(p.settings.enabled))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    sync(&host, "hello");
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    press(&host, "show");
    let lines = logs_until_quiet(&host);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("prefix=hello enabled=false")),
        "the stored value rides and the unset key takes its default: {lines:?}"
    );
}

#[test]
fn a_plugin_without_declared_settings_carries_an_empty_table() {
    let dir = TempDir::new("carry-empty");
    // A manifest-less eager plugin: no rows at all.
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show', function(p)\n\
                   local n = 0\n\
                   for _ in pairs(p.settings or {{}}) do n = n + 1 end\n\
                   print('settings=' .. n)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    press(&host, "show");
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("settings=0")),
        "an empty table, never a missing key: {lines:?}"
    );
}

#[test]
fn a_wrong_typed_store_value_falls_to_the_default_with_one_line() {
    let dir = TempDir::new("carry-wrong");
    settings_manifest(&dir, "");
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show', function(p)\n\
                   print('enabled=' .. tostring(p.settings.enabled))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // The store's boolean row holds a string: fail-to-default at
    // the merge, one line.
    let mut values = StoreValues::new();
    values.insert(
        "p".to_owned(),
        std::collections::BTreeMap::from([("enabled".to_owned(), serde_json::json!("yes"))]),
    );
    host.send(HostCommand::SettingsSync { values });
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    press(&host, "show");
    let lines = logs_until_quiet(&host);
    assert!(
        lines.iter().any(|line| line.contains("enabled=false")),
        "the wrong-typed value fell to the declared default: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("is the wrong type; using the declared default"))
            .count(),
        1,
        "exactly one wrong-type line: {lines:?}"
    );
}

#[test]
fn settings_ride_the_event_ctx_beside_an_untouched_payload() {
    let dir = TempDir::new("carry-event");
    settings_manifest(&dir, r#", "activation": ["on_startup"]"#);
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.on('x', function(payload, ctx)\n\
                   print('evset=' .. tostring(ctx.settings.prefix) .. ' payload=' .. tostring(payload.mark))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    sync(&host, "ev");
    mark(&host, 10);
    let _ = logs_until_quiet(&host);
    host.send(HostCommand::Emit {
        event: "x".to_owned(),
        payload: serde_json::json!({ "mark": "kept" }),
    });
    let lines = logs_until_quiet(&host);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("evset=ev payload=kept")),
        "the carry rides the second argument, the payload verbatim: {lines:?}"
    );
}

#[test]
fn settings_ride_the_tab_title_ctx() {
    let dir = TempDir::new("carry-titles");
    settings_manifest(&dir, r#", "activation": ["on_startup"]"#);
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return 'title:' .. tostring(p.settings.prefix)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    sync(&host, "tt");
    host.send(HostCommand::QueryTabTitles {
        token: 3,
        tabs: vec![TabTitleAsk {
            tab: 1,
            title: "osc".to_owned(),
            cwd: None,
            profile: None,
        }],
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 3, .. }),
        LONG_WAIT,
    );
    let answered = events.iter().any(|event| {
        matches!(
            event,
            HostEvent::TabTitles { token: 3, values, .. }
                if values.len() == 1 && values[0].title == Some("title:tt".to_owned())
        )
    });
    assert!(
        answered,
        "the provider ctx carries the seat owner's settings: {events:?}"
    );
}

/// The provider's ctx carries the folder and the profile name
/// beside `{ tab, title, settings }` (panel-bands decision 14):
/// each is the value the shell latched, and nil when the tab has
/// neither.
#[test]
fn the_tab_title_ctx_carries_the_cwd_and_the_profile_name() {
    let dir = TempDir::new("title-ctx");
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function(p)\n\
                   return tostring(p.cwd) .. '|' .. tostring(p.profile)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::QueryTabTitles {
        token: 1,
        tabs: vec![
            TabTitleAsk {
                tab: 0,
                title: String::new(),
                cwd: Some("/home/me/src".to_owned()),
                profile: Some("work".to_owned()),
            },
            TabTitleAsk {
                tab: 1,
                title: String::new(),
                cwd: None,
                profile: None,
            },
        ],
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    let values = events
        .iter()
        .find_map(|event| match event {
            HostEvent::TabTitles {
                token: 1, values, ..
            } => Some(values.clone()),
            _ => None,
        })
        .expect("the reply lands");
    assert_eq!(
        values,
        vec![
            TabTitleValue {
                tab: 0,
                title: Some("/home/me/src|work".to_owned()),
            },
            TabTitleValue {
                tab: 1,
                title: Some("nil|nil".to_owned()),
            },
        ],
        "the ctx carries the cwd and the profile, nil when the tab has neither: {events:?}"
    );
}

// --- the strip's decoration source (panel-bands decision 13) ---

/// Send one tab-chips ask under `token`.
fn ask_chips(host: &LuaHost, token: u64, tabs: &[TabChipsAsk]) {
    host.send(HostCommand::QueryTabChips {
        token,
        tabs: tabs.to_vec(),
    });
}

/// One ask row by hand: the tab and its raw report, with neither
/// a folder nor a profile name nor a label.
fn chips_row(tab: u32, title: &str) -> TabChipsAsk {
    TabChipsAsk {
        tab,
        title: title.to_owned(),
        cwd: None,
        profile: None,
        label: None,
    }
}

/// The chips and rows asks carry the tab's label when it has one
/// (tab-labels), and no `label` key when it has none — an absent
/// fact is an absent key, the `put_tab_facts` rule.
#[test]
fn the_chip_and_row_asks_carry_a_label_when_the_tab_has_one() {
    let dir = TempDir::new("asks-label");
    script(
        &dir,
        "asks.lua",
        &format!(
            "{PORT}\n\
                 local function note(seat, tabs)\n\
                   for _, tab in ipairs(tabs) do\n\
                     local l = tab.label\n\
                     print(seat .. ' ' .. tab.id .. ' '\n\
                       .. (l and (l.text .. '|' .. l.color) or 'none'))\n\
                   end\n\
                 end\n\
                 d.tab_chips(function(tabs) note('chip', tabs) return {{}} end)\n\
                 d.tab_rows(function(tabs) note('row', tabs) return {{}} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let label = TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    ask_chips(
        &host,
        1,
        &[
            TabChipsAsk {
                tab: 0,
                title: String::new(),
                cwd: None,
                profile: None,
                label: Some(label.clone()),
            },
            chips_row(1, ""),
        ],
    );
    let lines = logs_until(&host, |line| line.contains("chip 1 none"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("chip 0 prod|red")),
        "the labelled tab's row carries the pair: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("chip 1 none")),
        "a tab with no label has no key: {lines:?}"
    );
    ask_rows(
        &host,
        2,
        &[
            TabRowsAsk {
                tab: 0,
                title: String::new(),
                name: "Terminal 1".to_owned(),
                cwd: None,
                profile: None,
                label: Some(label),
            },
            rows_row(1, ""),
        ],
    );
    let lines = logs_until(&host, |line| line.contains("row 1 none"), LONG_WAIT);
    assert!(
        lines.iter().any(|line| line.contains("row 0 prod|red")),
        "the rows ask carries the pair too: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("row 1 none")),
        "and an absent label stays absent: {lines:?}"
    );
}

/// A plugin registering the decoration seat again replaces its own
/// entry in place (tab-chips-compose), each registration spending
/// its line with the plugin's id leading, and the source answers per
/// tab (panel-bands decision 13): the tab list crosses as the source
/// reads it (`id`, `title`, the folder, and the profile name, nil
/// when a tab has neither), the three keys cross whole, and a tab
/// the answer leaves out, or gives an empty entry, has no decoration.
#[test]
fn a_plugin_registering_tab_chips_again_replaces_its_entry_in_place() {
    let dir = TempDir::new("tabchips");
    script(
        &dir,
        "chips.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return 'replaced' end)\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ badge = 'remote', class = 'ssh', tip = 'A remote shell' }}\n\
                     elseif tab.title == 'part' then\n\
                       out[tab.id] = {{ tip = 'only a tip' }}\n\
                     elseif tab.title == 'seen' then\n\
                       out[tab.id] = {{ badge = tostring(tab.id) .. '|' .. tab.title\n\
                         .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'empty' then\n\
                       out[tab.id] = {{}}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(
        &host,
        3,
        &[
            chips_row(0, "ssh"),
            chips_row(1, "part"),
            TabChipsAsk {
                tab: 2,
                title: "seen".to_owned(),
                cwd: Some("/srv/app".to_owned()),
                profile: Some("ops".to_owned()),
                label: None,
            },
            chips_row(3, "empty"),
            chips_row(4, "vim"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 3, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "chips: a tab chips source registered"),
        "the first registration spends its line: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "chips: the tab chips source was replaced"),
        "the replacement spends its: {lines:?}"
    );
    assert_eq!(
        chips_reports(&events),
        vec![vec![Some("chips".to_owned())]],
        "the load reports the plugin once, its entry replaced in place: {events:?}"
    );
    let Some(HostEvent::TabChips {
        token: 3,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "a swift trip replies fresh: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("remote".to_owned()),
                    class: Some("ssh".to_owned()),
                    tip: Some("A remote shell".to_owned()),
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: Some(TabDecoration {
                    badge: None,
                    class: None,
                    tip: Some("only a tip".to_owned()),
                }),
            },
            TabChipValue {
                tab: 2,
                decoration: Some(TabDecoration {
                    badge: Some("2|seen|/srv/app|ops".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 3,
                decoration: None,
            },
            TabChipValue {
                tab: 4,
                decoration: None,
            },
        ],
        "each asked tab answers in order: {events:?}"
    );
}

/// A malformed entry costs one line, the source's plugin id
/// leading, and that source sets nothing on the tab (tab-chips-
/// compose): with no other source setting a key there, the tab's
/// value is `None`, so it clears. Its siblings land. A `text` key is
/// refused as any other key is: a tab's label is never the source's.
#[test]
fn a_malformed_tab_chips_entry_costs_one_line_and_clears_its_tab() {
    let dir = TempDir::new("tabchips-refusal");
    script(
        &dir,
        "chips.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'text' then\n\
                       out[tab.id] = {{ text = 'HACKED', badge = 'x' }}\n\
                     elseif tab.title == 'number' then\n\
                       out[tab.id] = {{ badge = 3 }}\n\
                     elseif tab.title == 'string' then\n\
                       out[tab.id] = 'remote'\n\
                     else\n\
                       out[tab.id] = {{ badge = 'ok' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(
        &host,
        1,
        &[
            chips_row(0, "text"),
            chips_row(1, "number"),
            chips_row(2, "string"),
            chips_row(3, "vim"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let refusals: Vec<String> = lines
        .iter()
        .filter(|line| line.contains("was refused"))
        .map(|line| bare(line).to_owned())
        .collect();
    assert_eq!(
            refusals,
            vec![
                "chips: the tab chips source's entry for tab 0 was refused: unknown key 'text'; the keys are 'badge', 'class', and 'tip'".to_owned(),
                "chips: the tab chips source's entry for tab 1 was refused: the 'badge' key is not a string".to_owned(),
                "chips: the tab chips source's entry for tab 2 was refused: the entry is not a table".to_owned(),
            ],
            "one line per malformed entry, naming the source and its tab: {lines:?}"
        );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: None,
            },
            TabChipValue {
                tab: 1,
                decoration: None,
            },
            TabChipValue {
                tab: 2,
                decoration: None,
            },
            TabChipValue {
                tab: 3,
                decoration: Some(TabDecoration {
                    badge: Some("ok".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
        ],
        "the malformed tabs clear, having no other source, and their sibling lands: {events:?}"
    );
}

/// A raising source costs one line, the source's plugin id leading,
/// and contributes nothing to the round (tab-chips-compose): with
/// no other source setting a key, the asked tabs clear, until the
/// source answers again.
#[test]
fn a_raising_tab_chips_source_costs_one_line_and_contributes_nothing() {
    let dir = TempDir::new("tabchips-raise");
    script(
        &dir,
        "chips.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   error('the source broke')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let raises = log_lines(&events)
        .iter()
        .filter(|line| line.contains("the tab chips source raised"))
        .map(|line| bare(line).to_owned())
        .collect::<Vec<_>>();
    assert_eq!(raises.len(), 1, "one line names the raise: {events:?}");
    assert!(
        raises[0].starts_with("chips: the tab chips source raised: "),
        "the source's plugin id leads the line: {raises:?}"
    );
    let Some(HostEvent::TabChips {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "a raise is not a slow trip: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: None,
            },
            TabChipValue {
                tab: 1,
                decoration: None,
            },
        ],
        "the source sets nothing, so the asked tabs clear: {events:?}"
    );
}

/// A decoration trip past the soft bound replies stale, matched by
/// token, still carries its values (the drain side decides to drop
/// them), and costs exactly one line. The slow source registers
/// first and a swift one after it (tab-chips-compose): the swift
/// trip restarts the frame's clock, so a stale read once after the
/// walk would call the round fresh — the slow trip's stale is
/// carried across the trips instead.
#[test]
fn a_slow_tab_chips_trip_replies_stale_beside_a_swift_source() {
    let dir = TempDir::new("tabchips-stale");
    // The slow source sleeps wall-clock time (os.clock would spin
    // the CPU the parallel suite shares), then spins a few
    // instructions so the debug hook gets its look past the bound.
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{}}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'swift' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let soft_bound_lines: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("ran past the soft bound"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        soft_bound_lines,
        ["the tab chips query (a) ran past the soft bound (100ms), going stale"],
        "the slow trip alone costs the stale line: {events:?}"
    );
    let Some(HostEvent::TabChips {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the stale reply still lands: {events:?}")
    };
    assert!(
        *stale,
        "a trip past the soft bound replies stale, the swift trip after it notwithstanding: {events:?}"
    );
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("swift".to_owned()),
                class: None,
                tip: None,
            }),
        }],
        "the stale reply carries the merged values: {events:?}"
    );
}

/// Two plugins register the decoration seat, and one round's reply
/// carries both answers (tab-chips-compose, SC 1): the keys each set
/// land where it set them, a tab only one decorated wears that one's,
/// and a tab neither set a key on takes `None`.
#[test]
fn two_tab_chips_sources_both_land_in_one_reply() {
    let dir = TempDir::new("tabchips-two");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ badge = 'remote', tip = 'A remote shell' }}\n\
                     elseif tab.title == 'part' then\n\
                       out[tab.id] = {{ tip = 'only a tip' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ class = 'ssh' }}\n\
                     elseif tab.title == 'vim' then\n\
                       out[tab.id] = {{ badge = 'edit' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(
        &host,
        1,
        &[
            chips_row(0, "ssh"),
            chips_row(1, "vim"),
            chips_row(2, "part"),
            chips_row(3, "plain"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let registered: Vec<&str> = lines
        .iter()
        .filter(|line| bare(line).ends_with("a tab chips source registered"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        registered,
        [
            "a: a tab chips source registered",
            "b: a tab chips source registered"
        ],
        "each registration spends its line, the plugin's id leading, in registration order: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("stands over")),
        "no key is set twice, so no clash line: {lines:?}"
    );
    let Some(HostEvent::TabChips {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "two swift trips reply fresh: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("remote".to_owned()),
                    class: Some("ssh".to_owned()),
                    tip: Some("A remote shell".to_owned()),
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: Some(TabDecoration {
                    badge: Some("edit".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 2,
                decoration: Some(TabDecoration {
                    badge: None,
                    class: None,
                    tip: Some("only a tip".to_owned()),
                }),
            },
            TabChipValue {
                tab: 3,
                decoration: None,
            },
        ],
        "both sources land, merged per tab, in the ask's order: {events:?}"
    );
}

/// On a key two sources both set, the later registration's value
/// stands and exactly one line names both sources (tab-chips-compose,
/// SC 2); a key the later source leaves alone keeps the earlier's.
#[test]
fn a_later_tab_chips_source_wins_a_clashed_key_at_one_line() {
    let dir = TempDir::new("tabchips-clash");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'one', class = 'first', tip = 'a tip' }} }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'two', tip = 'b tip' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let clashes: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("stands over"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        clashes,
        [
            "b: the tab chips source's 'badge' for tab 0 stands over a's",
            "b: the tab chips source's 'tip' for tab 0 stands over a's",
        ],
        "one line per clashed key, naming both sources, and none for the key b left alone: {events:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("two".to_owned()),
                class: Some("first".to_owned()),
                tip: Some("b tip".to_owned()),
            }),
        }],
        "the later source's values stand on the clashed keys: {events:?}"
    );
}

/// A plugin registering again keeps its precedence (tab-chips-compose,
/// SC 4): its entry is replaced where it stands, between the plugin
/// before it and the one after, so the later one still stands over
/// its key and it still stands over the earlier one's.
#[test]
fn a_plugin_registering_tab_chips_again_keeps_its_precedence() {
    let dir = TempDir::new("tabchips-in-place");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'a' }} }} end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b-old' }} }} end)\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
        ),
    );
    script(
        &dir,
        "c.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'c' }} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let replaced: Vec<&str> = lines
        .iter()
        .filter(|line| bare(line).contains("was replaced"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        replaced,
        ["b: the tab chips source was replaced"],
        "the second registration spends its line, once: {lines:?}"
    );
    let clashes: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("stands over"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        clashes,
        [
            "b: the tab chips source's 'badge' for tab 0 stands over a's",
            "c: the tab chips source's 'badge' for tab 0 stands over b's",
        ],
        "b stands where it registered, after a and before c: {lines:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("c".to_owned()),
                class: None,
                tip: None,
            }),
        }],
        "the last registration's value stands: {events:?}"
    );
}

/// A malformed entry from one source costs one line naming the
/// source and drops that entry alone (tab-chips-compose, SC 5): the
/// other sources' entries for that tab land, and the source's own
/// good entries on other tabs land with them.
#[test]
fn a_malformed_entry_from_one_tab_chips_source_costs_that_entry_alone() {
    let dir = TempDir::new("tabchips-refusal-two");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ badge = 'a' }}, [1] = {{ badge = 'a' }} }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   return {{ [0] = {{ text = 'HACKED' }}, [1] = {{ tip = 'b' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let refusals: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("was refused"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        refusals,
        [
            "b: the tab chips source's entry for tab 0 was refused: unknown key 'text'; the keys are 'badge', 'class', and 'tip'"
        ],
        "one line names the source and the entry it refused: {lines:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("a".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: Some(TabDecoration {
                    badge: Some("a".to_owned()),
                    class: None,
                    tip: Some("b".to_owned()),
                }),
            },
        ],
        "the refused entry alone is dropped; its sibling entry and the other source's land: {events:?}"
    );
}

/// A raising source costs one line and contributes nothing while
/// the other source lands (tab-chips-compose, SC 6): one plugin's
/// raise never costs a sibling its paint.
#[test]
fn a_raising_tab_chips_source_costs_one_line_beside_a_landing_one() {
    let dir = TempDir::new("tabchips-raise-two");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() error('the source broke') end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh"), chips_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let raises: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("the tab chips source raised"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(raises.len(), 1, "one line names the raise: {events:?}");
    assert!(
        raises[0].starts_with("a: the tab chips source raised: "),
        "the raising source's plugin id leads the line: {raises:?}"
    );
    let Some(HostEvent::TabChips { stale, values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert!(
        !*stale,
        "a raise beside a swift trip is not stale: {events:?}"
    );
    assert_eq!(
        values,
        &vec![
            TabChipValue {
                tab: 0,
                decoration: Some(TabDecoration {
                    badge: Some("b".to_owned()),
                    class: None,
                    tip: None,
                }),
            },
            TabChipValue {
                tab: 1,
                decoration: None,
            },
        ],
        "the raising source sets nothing and its sibling lands: {events:?}"
    );
}

/// A source answering without a table costs one line naming the
/// source and sets nothing (tab-chips-compose): the other source
/// lands, as it does beside a raise.
#[test]
fn a_tab_chips_source_answering_without_a_table_costs_one_line_and_sets_nothing() {
    let dir = TempDir::new("tabchips-no-table");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return 'remote' end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function() return {{ [0] = {{ badge = 'b' }} }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let refusals: Vec<&str> = log_lines(&events)
        .iter()
        .filter(|line| line.contains("answered without a table"))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        refusals,
        ["a: the tab chips source answered without a table: nothing lands"],
        "one line names the source: {events:?}"
    );
    let Some(HostEvent::TabChips { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("b".to_owned()),
                class: None,
                tip: None,
            }),
        }],
        "the source sets nothing and its sibling lands: {events:?}"
    );
}

/// A hard-cap abort on any trip sends no reply and begins no
/// further unit (tab-chips-compose, SC 7): the sources behind the
/// runaway one are never asked, the flag the host loop reads stands
/// (the interpreter is recreated), and once the source answers
/// again the round lands.
#[test]
fn a_hard_cap_abort_on_a_tab_chips_trip_sends_no_reply_and_asks_no_further_source() {
    let dir = TempDir::new("tabchips-hard-cap");
    let marker = marker(&dir);
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 local recovered = io.open('{}', 'r')\n\
                 d.tab_chips(function()\n\
                   if not recovered then while true do end end\n\
                   return {{ [0] = {{ badge = 'a' }} }}\n\
                 end)",
            marker.display(),
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.tab_chips(function()\n\
                   print('b', 'asked')\n\
                   return {{ [0] = {{ tip = 'b' }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "ssh")]);
    // The phase's last line ends the wait: the quiet-window drain
    // cannot bridge the silence between the two bounds.
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("ran past the hard cap")),
        LONG_WAIT,
    );
    let mut events = first;
    events.extend(events_until_quiet(&host));
    assert!(
            events.iter().any(|event| matches!(event, HostEvent::Log(line)
                if bare(line) == "the tab chips query (a) ran past the hard cap (1s), reloading the interpreter")),
            "the runaway trip is named by its source: {events:?}"
        );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::TabChips { token: 1, .. })),
        "a hard-cap abort sends no reply: {events:?}"
    );
    assert!(
        !log_lines(&events)
            .iter()
            .any(|line| bare(line).starts_with("b\t")),
        "the source behind the runaway one is never asked: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::StylesReset)),
        "the host loop read the flag and recreated the interpreter: {events:?}"
    );
    // The escape hatch: with the runaway paid for, the next ask
    // loads the scripts again, and the recovered source answers.
    fs::write(&marker, "").expect("write recovery marker");
    ask_chips(&host, 2, &[chips_row(0, "ssh")]);
    let after = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 2, .. }),
        LONG_WAIT,
    );
    let Some(HostEvent::TabChips { values, .. }) = after.last() else {
        panic!("the recovered round's reply lands: {after:?}")
    };
    assert_eq!(
        values,
        &vec![TabChipValue {
            tab: 0,
            decoration: Some(TabDecoration {
                badge: Some("a".to_owned()),
                class: None,
                tip: Some("b".to_owned()),
            }),
        }],
        "both sources answer on the rebuilt interpreter: {after:?}"
    );
}

/// The decoration seat's reports among `events` (tab-chips-compose):
/// each report's owners, in registration order, as the seat named
/// them.
fn chips_reports(events: &[HostEvent]) -> Vec<Vec<Option<String>>> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::TabChipsProvider { sources } => Some(sources.clone()),
            _ => None,
        })
        .collect()
}

/// The decoration seat reports its owners at every load/reload
/// (tab-chips-compose): the sources in registration order, the same
/// list again after a reload into the same set, and empty after a
/// reload into none — and with no source standing, a round sends no
/// reply.
#[test]
fn the_decoration_seat_reports_its_owners_across_a_reload() {
    let dir = TempDir::new("tabchips-reload");
    let source = |id: &str| {
        script(
            &dir,
            id,
            &format!("{PORT}\nd.tab_chips(function() return {{}} end)"),
        );
    };
    source("a.lua");
    source("b.lua");
    let host = LuaHost::new(&dir.0);
    ask_chips(&host, 1, &[chips_row(0, "vim")]);
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::TabChips { token: 1, .. }),
        LONG_WAIT,
    );
    let owners = vec![Some("a".to_owned()), Some("b".to_owned())];
    assert_eq!(
        chips_reports(&first),
        vec![owners.clone()],
        "the load reports the owners in registration order: {first:?}"
    );
    // The same set again: the reload registers both sources afresh,
    // and the report names the same owners.
    host.send(HostCommand::Reload);
    let same = events_until_quiet(&host);
    assert_eq!(
        chips_reports(&same),
        vec![owners],
        "a reload into the same set reports the same list: {same:?}"
    );
    // The edits drop the registrations whole: a reload into scripts
    // with no source clears the seat, the empty report included.
    let gone = |id: &str| script(&dir, id, &format!("{PORT}\nprint('no source')"));
    gone("a.lua");
    gone("b.lua");
    host.send(HostCommand::Reload);
    let reloaded = events_until_quiet(&host);
    assert_eq!(
        chips_reports(&reloaded),
        vec![Vec::new()],
        "the reload reports the cleared seat: {reloaded:?}"
    );
    ask_chips(&host, 2, &[chips_row(0, "vim")]);
    let after = events_until_quiet(&host);
    assert!(
        !after
            .iter()
            .any(|event| matches!(event, HostEvent::TabChips { token: 2, .. })),
        "no source, no reply: {after:?}"
    );
}

// --- the tab rows source (tab-rows spec; TR3, R1) ---

/// The tab rows source takes one seat, each registration spending
/// its line, and the load reports the seat present: the naming and
/// badge seats' rule.
#[test]
fn a_tab_rows_source_takes_one_seat_and_reports_present() {
    let dir = TempDir::new("tabrows");
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 d.tab_rows(function() return {{}} end)\n\
                 d.tab_rows(function() return nil end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // The spawning wake is the generation's first load.
    host.send(HostCommand::Reload);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRowsProvider { present: true }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "a tab rows source registered"),
        "the first registration spends its line: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| bare(line) == "the tab rows source was replaced"),
        "the replacement spends its: {lines:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::TabRowsProvider { present: true })),
        "the load reports the seat present: {events:?}"
    );
}

/// The tab rows seat reports at every load/reload (the decoration
/// seat's rule): present while a `dropterm.tab_rows` handler
/// stands, empty after a reload into none.
#[test]
fn the_tab_rows_seat_reports_empty_after_a_reload_into_none() {
    let dir = TempDir::new("tabrows-reload");
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 d.tab_rows(function() return {{}} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::Reload);
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRowsProvider { present: true }),
        LONG_WAIT,
    );
    assert!(
        first
            .iter()
            .any(|event| matches!(event, HostEvent::TabRowsProvider { present: true })),
        "the load reports the seat present: {first:?}"
    );
    // The edit drops the registration whole: a reload into a
    // script with no source clears the seat, the empty report
    // included.
    script(&dir, "rows.lua", &format!("{PORT}\nprint('no source')"));
    host.send(HostCommand::Reload);
    let reloaded = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRowsProvider { present: false }),
        LONG_WAIT,
    );
    assert!(
        reloaded
            .iter()
            .any(|event| matches!(event, HostEvent::TabRowsProvider { present: false })),
        "the reload reports the cleared seat: {reloaded:?}"
    );
}

// --- the tab rows query (tab-rows spec; R2, R3, R4, R11) ---

/// Send one tab rows ask under `token`.
fn ask_rows(host: &LuaHost, token: u64, tabs: &[TabRowsAsk]) {
    host.send(HostCommand::QueryTabRows {
        token,
        tabs: tabs.to_vec(),
    });
}

/// One ask row by hand: the tab, its raw report, and the name the
/// strip shows (its default title), with neither a folder nor a
/// profile name.
fn rows_row(tab: u32, title: &str) -> TabRowsAsk {
    TabRowsAsk {
        tab,
        title: title.to_owned(),
        name: format!("Terminal {}", tab + 1),
        cwd: None,
        profile: None,
        label: None,
    }
}

/// The tab rows source answers per tab (tab-rows spec): the tab
/// list crosses as the source reads it (`id`, `title`, `name`, the
/// folder, and the profile name, nil when a tab has neither), the
/// three keys cross whole, and a tab the answer leaves out, or
/// gives an empty `rows`, is the app's own tab.
#[test]
fn a_tab_rows_source_answers_per_tab_with_the_tab_s_name() {
    use crate::core::slots::{PanelChip, PanelItem, PanelRow, Span};

    let dir = TempDir::new("tabrows-ask");
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 d.tab_rows(function() return 'replaced' end)\n\
                 d.tab_rows(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'ssh' then\n\
                       out[tab.id] = {{ class = 'remote', wrap = true, rows = {{\n\
                         {{ chip = 'host', text = tostring(tab.name) }},\n\
                         {{ text = 'the name' }},\n\
                       }} }}\n\
                     elseif tab.title == 'wrap' then\n\
                       out[tab.id] = {{ wrap = true }}\n\
                     elseif tab.title == 'seen' then\n\
                       out[tab.id] = {{ class = tostring(tab.id) .. '|' .. tab.title .. '|' .. tab.name\n\
                         .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'bare' then\n\
                       out[tab.id] = {{ class = tostring(tab.id) .. '|' .. tostring(tab.cwd) .. '|' .. tostring(tab.profile) }}\n\
                     elseif tab.title == 'empty' then\n\
                       out[tab.id] = {{ rows = {{}} }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_rows(
        &host,
        3,
        &[
            rows_row(0, "ssh"),
            rows_row(1, "wrap"),
            TabRowsAsk {
                tab: 2,
                title: "seen".to_owned(),
                name: "Terminal 3".to_owned(),
                cwd: Some("/srv/app".to_owned()),
                profile: Some("ops".to_owned()),
                label: None,
            },
            rows_row(3, "bare"),
            rows_row(4, "empty"),
            rows_row(5, "vim"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRows { token: 3, .. }),
        LONG_WAIT,
    );
    let Some(HostEvent::TabRows {
        token: 3,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "a swift trip replies fresh: {events:?}");
    assert_eq!(
        values,
        &vec![
            TabRowValue {
                tab: 0,
                content: Some(TabContent {
                    class: Some("remote".to_owned()),
                    wrap: true,
                    rows: Some(vec![
                        PanelItem::Chip(PanelChip {
                            chip: "host".to_owned(),
                            text: Some("Terminal 1".to_owned()),
                            spans: None,
                            badge: None,
                            tip: None,
                            class: None,
                            copy: None,
                            action: None,
                        }),
                        PanelItem::Row(PanelRow {
                            spans: vec![Span {
                                text: "the name".to_owned(),
                                class: None,
                                id: None,
                                style: Vec::new(),
                            }],
                            id: None,
                            class: None,
                            style: Vec::new(),
                        }),
                    ]),
                }),
            },
            TabRowValue {
                tab: 1,
                content: Some(TabContent {
                    class: None,
                    wrap: true,
                    rows: None,
                }),
            },
            TabRowValue {
                tab: 2,
                content: Some(TabContent {
                    class: Some("2|seen|Terminal 3|/srv/app|ops".to_owned()),
                    wrap: false,
                    rows: None,
                }),
            },
            TabRowValue {
                tab: 3,
                content: Some(TabContent {
                    class: Some("3|nil|nil".to_owned()),
                    wrap: false,
                    rows: None,
                }),
            },
            TabRowValue {
                tab: 4,
                content: None,
            },
            TabRowValue {
                tab: 5,
                content: None,
            },
        ],
        "each asked tab answers in order, the name among the ask's facts: {events:?}"
    );
}

/// A malformed entry costs one line and omits its tab from the
/// reply, so that tab keeps its prior content; its siblings land.
/// A field row is the one row a view takes and a tab refuses.
#[test]
fn a_malformed_tab_rows_entry_costs_one_line_and_omits_its_tab() {
    let dir = TempDir::new("tabrows-refusal");
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 d.tab_rows(function(tabs)\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     if tab.title == 'field' then\n\
                       out[tab.id] = {{ rows = {{ {{ field = 'search' }} }} }}\n\
                     elseif tab.title == 'wrap' then\n\
                       out[tab.id] = {{ wrap = 'yes' }}\n\
                     elseif tab.title == 'string' then\n\
                       out[tab.id] = 'remote'\n\
                     else\n\
                       out[tab.id] = {{ class = 'ok' }}\n\
                     end\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_rows(
        &host,
        1,
        &[
            rows_row(0, "field"),
            rows_row(1, "wrap"),
            rows_row(2, "string"),
            rows_row(3, "vim"),
        ],
    );
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
        LONG_WAIT,
    );
    let lines = log_lines(&events);
    let refusals: Vec<String> = lines
        .iter()
        .filter(|line| line.contains("was refused"))
        .map(|line| bare(line).to_owned())
        .collect();
    assert_eq!(
            refusals,
            vec![
                "the tab rows source's entry for tab 0 was refused: a row is a field; no text input goes inside a tab".to_owned(),
                "the tab rows source's entry for tab 1 was refused: the 'wrap' key is not a boolean".to_owned(),
                "the tab rows source's entry for tab 2 was refused: the entry is not a table".to_owned(),
            ],
            "one line per malformed entry, naming its tab: {lines:?}"
        );
    let Some(HostEvent::TabRows { values, .. }) = events.last() else {
        panic!("the reply lands: {events:?}")
    };
    assert_eq!(
        values,
        &vec![TabRowValue {
            tab: 3,
            content: Some(TabContent {
                class: Some("ok".to_owned()),
                wrap: false,
                rows: None,
            }),
        }],
        "the malformed tabs are left out and their sibling lands: {events:?}"
    );
}

/// A raising source costs one line and answers nothing, so every
/// tab keeps its prior content.
#[test]
fn a_raising_tab_rows_source_costs_one_line_and_lands_nothing() {
    let dir = TempDir::new("tabrows-raise");
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 d.tab_rows(function()\n\
                   error('the source broke')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_rows(&host, 1, &[rows_row(0, "ssh"), rows_row(1, "vim")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
        LONG_WAIT,
    );
    let raises = log_lines(&events)
        .iter()
        .filter(|line| line.contains("the tab rows source raised"))
        .count();
    assert_eq!(raises, 1, "one line names the raise: {events:?}");
    let Some(HostEvent::TabRows {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the reply lands: {events:?}")
    };
    assert!(!*stale, "a raise is not a slow trip: {events:?}");
    assert!(
        values.is_empty(),
        "no tab is answered, so every tab keeps its content: {events:?}"
    );
}

/// A `nil` answer returns every tab to the app's own (R11): after
/// a first answer that fills two tabs, the next ask's `nil` leaves
/// every asked tab with no content.
#[test]
fn a_nil_tab_rows_answer_clears_every_tab() {
    let dir = TempDir::new("tabrows-nil");
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 local round = 0\n\
                 d.tab_rows(function(tabs)\n\
                   round = round + 1\n\
                   if round > 1 then return nil end\n\
                   local out = {{}}\n\
                   for _, tab in ipairs(tabs) do\n\
                     out[tab.id] = {{ rows = {{ {{ text = 'filled' }} }} }}\n\
                   end\n\
                   return out\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    let filled = |tab| TabRowValue {
        tab,
        content: Some(TabContent {
            class: None,
            wrap: false,
            rows: Some(vec![crate::core::slots::PanelItem::Row(
                crate::core::slots::PanelRow {
                    spans: vec![crate::core::slots::Span {
                        text: "filled".to_owned(),
                        class: None,
                        id: None,
                        style: Vec::new(),
                    }],
                    id: None,
                    class: None,
                    style: Vec::new(),
                },
            )]),
        }),
    };
    ask_rows(&host, 1, &[rows_row(0, "ssh"), rows_row(1, "vim")]);
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
        LONG_WAIT,
    );
    let Some(HostEvent::TabRows { values, .. }) = first.last() else {
        panic!("the first reply lands: {first:?}")
    };
    assert_eq!(
        values,
        &vec![filled(0), filled(1)],
        "the first answer fills both tabs: {first:?}"
    );
    ask_rows(&host, 2, &[rows_row(0, "ssh"), rows_row(1, "vim")]);
    let second = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRows { token: 2, .. }),
        LONG_WAIT,
    );
    let Some(HostEvent::TabRows { values, .. }) = second.last() else {
        panic!("the second reply lands: {second:?}")
    };
    assert_eq!(
        values,
        &vec![
            TabRowValue {
                tab: 0,
                content: None
            },
            TabRowValue {
                tab: 1,
                content: None
            },
        ],
        "a nil answer leaves every asked tab with no content: {second:?}"
    );
}

/// A tab rows trip past the soft bound replies stale, matched by
/// token, still carries its values (the drain side decides to drop
/// them), and costs exactly one line.
#[test]
fn a_tab_rows_trip_past_the_soft_bound_replies_stale() {
    let dir = TempDir::new("tabrows-stale");
    // The slow source sleeps wall-clock time (os.clock would spin
    // the CPU the parallel suite shares), then spins a few
    // instructions so the debug hook gets its look past the bound.
    script(
        &dir,
        "rows.lua",
        &format!(
            "{PORT}\n\
                 d.tab_rows(function()\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{}}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_rows(&host, 1, &[rows_row(0, "ssh")]);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabRows { token: 1, .. }),
        LONG_WAIT,
    );
    let soft_bound_lines = log_lines(&events)
        .iter()
        .filter(|line| line.contains("ran past the soft bound"))
        .count();
    let Some(HostEvent::TabRows {
        token: 1,
        stale,
        values,
    }) = events.last()
    else {
        panic!("the stale reply still lands: {events:?}")
    };
    assert!(
        *stale,
        "a trip past the soft bound replies stale: {events:?}"
    );
    assert_eq!(
        values,
        &vec![TabRowValue {
            tab: 0,
            content: None,
        }],
        "the stale reply carries its values: {events:?}"
    );
    assert_eq!(soft_bound_lines, 1, "the stale trip costs exactly one line");
}

/// A script that calls a name this binary does not install is
/// skipped with one line, at the call, and a sound plugin beside
/// it still loads and answers: the raise stops that one script,
/// never the load. This is TR8's ground: a binary without
/// `dropterm.tab_rows` skips whole a plugin that calls it at its
/// top level, so the name lives in a call of its own.
#[test]
fn a_script_calling_an_unknown_name_is_skipped_with_one_line() {
    let dir = TempDir::new("unknown-name");
    script(
        &dir,
        "broken.lua",
        &format!(
            "{PORT}\n\
                 d.on('slot-event', function() print('broken', 'saw it') end)\n\
                 d.no_such_name(1)"
        ),
    );
    script(
        &dir,
        "sound.lua",
        &format!(
            "{PORT}\n\
                 d.on('wake', function() print('sound', 'ran') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    let skips: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("skipped broken: "))
        .map(|line| bare(line))
        .collect();
    assert_eq!(
        skips.len(),
        1,
        "one line skips the script that called an unknown name: {lines:?}"
    );
    assert!(
        skips[0].contains("attempt to call a nil value"),
        "the line names the call: {skips:?}"
    );
    assert!(
        lines.iter().any(|line| bare(line) == "loaded sound"),
        "the sound neighbor loads: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| bare(line) == "sound\tran"),
        "the neighbor's handler answers the bus event: {lines:?}"
    );
}

// --- a tab chip's press (tab-rows spec; R6) ---

/// A chip's press inside a tab reaches the plugin holding the
/// `tab_rows` seat alone: `chip:press` with `surface = 'tab'`, the
/// tab's id as the slot, a number, and the chip's id. A neighbor's
/// handler hears nothing.
#[test]
fn a_tab_chip_press_reaches_its_owner_alone_with_the_tab_id() {
    let dir = TempDir::new("tab-chip-press");
    script(
        &dir,
        "owner.lua",
        &format!(
            "{PORT}\n{}",
            r"d.on('slot-event', function(p)
  local keys = {}
  for key in pairs(p) do keys[#keys + 1] = key end
  table.sort(keys)
  d.output('saw'):line(table.concat(keys, ',') .. '|' .. p.element_id .. '|' .. p.kind
    .. '|' .. tostring(p.slot) .. '|' .. p.surface)
end)
d.tab_rows(function() return {} end)"
        ),
    );
    script(
        &dir,
        "neighbor.lua",
        &format!(
            "{PORT}\n{}",
            r"d.on('slot-event', function(p)
  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))
end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    host.tab_chip(3, "run");
    let events = events_until_quiet(&host);
    let owner_lines: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputLine { plugin, text, .. } if plugin == "owner" => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        owner_lines,
        ["element_id,kind,slot,surface|run|chip:press|3|tab".to_owned()],
        "the owner's handler saw the press, its four keys and the slot a number: {events:?}"
    );
    assert!(
        opened_channels(&events)
            .iter()
            .all(|(plugin, _)| plugin != "neighbor"),
        "the neighbor heard nothing: {events:?}"
    );
}

// --- the tab verbs (panel-bands decision 16) ---

/// The `TabVerb` events of a collected run, in arrival order.
fn tab_verbs_of(events: &[HostEvent]) -> Vec<TabVerb> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::TabVerb(verb) => Some(verb.clone()),
            _ => None,
        })
        .collect()
}

/// One line of a collected run containing `text`, without the
/// host's prefix.
fn line_with<'a>(events: &'a [HostEvent], text: &str) -> Option<&'a str> {
    log_lines(events)
        .into_iter()
        .find_map(|line| bare(line).contains(text).then_some(bare(line)))
}

/// The seven verbs answer `true` for a good call and each rides
/// its event, in call order. The mirror's push is passive: the
/// first work item loads nothing.
#[test]
fn the_seven_tabs_verbs_answer_true_and_ride_their_events() {
    let dir = TempDir::new("tabs-verbs");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('seven', d.tabs.new(), d.tabs.select(1), d.tabs.close(2),\n\
                     d.tabs.rename(0, 'work'), d.tabs.duplicate(1), d.tabs.move(0, 3), d.tabs.pin(1))\n\
                   print('profile', d.tabs.new('work'))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let passive = events_until_quiet(&host);
    assert!(
        line_with(&passive, "host thread up").is_some(),
        "the first work item spawns the host: {passive:?}"
    );
    assert!(
        line_with(&passive, "loaded tabs").is_none(),
        "no load rides the push: {passive:?}"
    );
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "seven"),
        Some("seven\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue\ttrue"),
        "each good call answers true: {events:?}"
    );
    assert_eq!(
        line_with(&events, "profile"),
        Some("profile\ttrue"),
        "a named profile is a good call: {events:?}"
    );
    assert_eq!(
        tab_verbs_of(&events),
        vec![
            TabVerb::New { profile: None },
            TabVerb::Select { tab: 1 },
            TabVerb::Close { tab: 2 },
            TabVerb::Rename {
                tab: 0,
                title: "work".to_owned(),
            },
            TabVerb::Duplicate { tab: 1 },
            TabVerb::Move { tab: 0, to: 2 },
            TabVerb::Pin { tab: 1 },
            TabVerb::New {
                profile: Some("work".to_owned())
            },
        ],
        "each good call rides its event, in call order: {events:?}"
    );
}

/// A bad call answers `false` with one line naming the verb and
/// the reason, and nothing raises: the handler runs on to its
/// print. No event rides a refusal.
#[test]
fn a_bad_tabs_call_answers_false_with_one_line_and_nothing_raises() {
    let dir = TempDir::new("tabs-bad");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.select(9), d.tabs.move(0, 4), d.tabs.move(0, 0),\n\
                     d.tabs.rename('x', 't'), d.tabs.rename(0, 7), d.tabs.pin(),\n\
                     d.tabs.close({{}}, nil), d.tabs.move(0, 'two'), d.tabs.new(7))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "bad"),
        Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
        "each bad call answers false, and the handler runs on: {events:?}"
    );
    let refusals: Vec<&str> = log_lines(&events)
        .into_iter()
        .map(|line| bare(line))
        .filter(|line| line.starts_with("dropterm.tabs."))
        .collect();
    assert_eq!(
        refusals,
        vec![
            "dropterm.tabs.select dropped: no tab has the id 9",
            "dropterm.tabs.move dropped: tab 0 cannot move to index 4 of 3",
            "dropterm.tabs.move dropped: tab 0 cannot move to index 0 of 3",
            "dropterm.tabs.rename rejected: the tab id must be a whole number",
            "dropterm.tabs.rename rejected: the title must be a string",
            "dropterm.tabs.pin rejected: the tab id must be a whole number",
            "dropterm.tabs.close rejected: the tab id must be a whole number",
            "dropterm.tabs.move rejected: the index must be a whole number",
            "dropterm.tabs.new rejected: the profile must be a name or nil",
        ],
        "one line per refusal, naming the verb and the reason: {events:?}"
    );
    assert!(
        tab_verbs_of(&events).is_empty(),
        "no event rides a refusal: {events:?}"
    );
}

/// The eighth verb: `tabs.label` answers `true` and rides one
/// `TabVerb::Label`, a nil color is `accent`, and an empty text
/// clears. The other seven keep their own pins beside it.
#[test]
fn the_label_verb_answers_true_and_rides_its_event() {
    let dir = TempDir::new("tabs-label");
    script(
        &dir,
        "label.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('label', d.tabs.label(0, 'prod', 'red'),\n\
                     d.tabs.label(1, 'solo'), d.tabs.label(2, ''))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "label\t"),
        Some("label\ttrue\ttrue\ttrue"),
        "each good call answers true: {events:?}"
    );
    assert_eq!(
        tab_verbs_of(&events),
        vec![
            TabVerb::Label {
                tab: 0,
                label: Some(TabLabel {
                    text: "prod".to_owned(),
                    color: "red".to_owned(),
                }),
            },
            TabVerb::Label {
                tab: 1,
                label: Some(TabLabel {
                    text: "solo".to_owned(),
                    color: "accent".to_owned(),
                }),
            },
            TabVerb::Label {
                tab: 2,
                label: None,
            },
        ],
        "each call rides one event, nil as accent and empty as a clear: {events:?}"
    );
}

/// Every documented `tabs.label` refusal answers `false` at
/// exactly one line, after the verb's name, and rides no event.
#[test]
fn a_bad_label_call_answers_false_with_one_line_and_nothing_raises() {
    let dir = TempDir::new("tabs-label-bad");
    script(
        &dir,
        "label.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('bad', d.tabs.label(9, 'x'), d.tabs.label('a', 'x'),\n\
                     d.tabs.label(0, 5), d.tabs.label(0, string.rep('x', 33)),\n\
                     d.tabs.label(0, 'a\\nb'), d.tabs.label(0, 'x', 'orange'),\n\
                     d.tabs.label(0, 'x', 5))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![0, 1, 2],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "bad"),
        Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
        "each bad call answers false, and the handler runs on: {events:?}"
    );
    let refusals: Vec<&str> = log_lines(&events)
        .into_iter()
        .map(|line| bare(line))
        .filter(|line| line.starts_with("dropterm.tabs.label "))
        .collect();
    assert_eq!(
        refusals,
        vec![
            "dropterm.tabs.label dropped: no tab has the id 9",
            "dropterm.tabs.label rejected: the tab id must be a whole number",
            "dropterm.tabs.label rejected: the text must be a string",
            "dropterm.tabs.label rejected: the text is longer than 32 characters",
            "dropterm.tabs.label rejected: the text must be one line",
            "dropterm.tabs.label rejected: the color must be a palette word or nil",
            "dropterm.tabs.label rejected: the color must be a palette word or nil",
        ],
        "one line per refusal, naming the verb and the reason: {events:?}"
    );
    assert!(
        tab_verbs_of(&events).is_empty(),
        "no event rides a refusal: {events:?}"
    );
}

/// The mirror is the pushed list, in order, and each push
/// replaces it: an id it holds answers however the ids run, a
/// `move` index counts from 1 over the pushed row, and an id the
/// last push left out is refused.
#[test]
fn the_tabs_mirror_is_the_pushed_list_in_order() {
    let dir = TempDir::new("tabs-mirror");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   print('mirror', d.tabs.select(7), d.tabs.select(0), d.tabs.move(2, 3), d.tabs.move(2, 4))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync {
        tabs: vec![4, 2, 7],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        line_with(&first, "mirror"),
        Some("mirror\ttrue\tfalse\ttrue\tfalse"),
        "the pushed ids, as they run: {first:?}"
    );
    assert_eq!(
        tab_verbs_of(&first),
        vec![TabVerb::Select { tab: 7 }, TabVerb::Move { tab: 2, to: 2 }],
        "the third row of the pushed list is index 3, the 0-based row 2: {first:?}"
    );
    host.send(HostCommand::TabsSync { tabs: vec![4] });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let second = events_until_quiet(&host);
    assert_eq!(
        line_with(&second, "mirror"),
        Some("mirror\tfalse\tfalse\tfalse\tfalse"),
        "the carry replaces: the ids the last push left out are refused: {second:?}"
    );
}

/// A push riding a reload burst is held, as the settings push is,
/// and served on the reloaded generation: the mirror is the
/// pushed list once the burst is over.
#[test]
fn a_tabs_push_riding_a_reload_burst_is_held() {
    let dir = TempDir::new("tabs-reload");
    script(
        &dir,
        "tabs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function() print('five', d.tabs.select(5)) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::TabsSync { tabs: vec![0] });
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        line_with(&first, "five"),
        Some("five\tfalse"),
        "the mirror holds one tab, and the generation is live: {first:?}"
    );
    // The burst: the reload, then the push right behind it.
    host.send(HostCommand::Reload);
    host.send(HostCommand::TabsSync { tabs: vec![0, 5] });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let after = events_until_quiet(&host);
    assert_eq!(
        line_with(&after, "five"),
        Some("five\ttrue"),
        "the push behind the reload lands on the reloaded generation: {after:?}"
    );
}

// --- the Panel calls (panel-verbs spec) ---

/// The `PanelVerb` events of a collected run, as `(call, panel,
/// suggestion)`, in arrival order.
fn panel_verbs_of(events: &[HostEvent]) -> Vec<(PanelCall, String, Option<PanelSuggestion>)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::PanelVerb {
                call,
                panel,
                bounds,
            } => Some((*call, panel.clone(), *bounds)),
            _ => None,
        })
        .collect()
}

/// The `dropterm.panels.` lines of a collected run, bare.
fn panel_call_lines(events: &[HostEvent]) -> Vec<&str> {
    log_lines(events)
        .into_iter()
        .map(|line| bare(line))
        .filter(|line| line.starts_with("dropterm.panels."))
        .collect()
}

/// The eager plugin `caller`, whose `go` handler runs `body`.
fn caller(dir: &TempDir, body: &str) {
    script(
        dir,
        "caller.lua",
        &format!("{PORT}\nd.on('go', function()\n{body}\nend)"),
    );
}

/// The lazy plugin `dev`, declaring the Panel `dev` and seating
/// nothing in it: the Panel stands from its manifest, and the
/// plugin stays asleep.
fn declared_dev(dir: &TempDir) {
    manifest(
        dir,
        "dev",
        r#"{ "panels": [{ "id": "dev", "title": "Dev" }] }"#,
    );
}

/// A declared Panel with no member answers `true` to each of the
/// three calls, each riding one event in call order, and costs no
/// line. The table holds three keys: `close` is not among them,
/// since close is dock back.
#[test]
fn the_three_panel_calls_answer_true_for_a_declared_panel_and_ride_their_events() {
    let dir = TempDir::new("panel-calls");
    declared_dev(&dir);
    caller(
        &dir,
        "print('three', d.panels.open('dev'), d.panels.float('dev'), d.panels.dock('dev'))\n\
             print('close', tostring(d.panels.close))\n\
             local n = 0\n\
             for _ in pairs(d.panels) do n = n + 1 end\n\
             print('keys', n)",
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "three\t"),
        Some("three\ttrue\ttrue\ttrue"),
        "each call answers true: {events:?}"
    );
    assert_eq!(
        line_with(&events, "close\t"),
        Some("close\tnil"),
        "no close call: {events:?}"
    );
    assert_eq!(
        line_with(&events, "keys\t"),
        Some("keys\t3"),
        "the table holds three keys and no fourth: {events:?}"
    );
    assert_eq!(
        panel_verbs_of(&events),
        vec![
            (PanelCall::Open, "dev".to_owned(), None),
            (PanelCall::Float, "dev".to_owned(), None),
            (PanelCall::Dock, "dev".to_owned(), None),
        ],
        "each call rides its event, in call order: {events:?}"
    );
    assert!(
        panel_call_lines(&events).is_empty(),
        "a standing Panel costs no line: {events:?}"
    );
}

/// What the host itself knows makes a Panel stand, with no push
/// behind it: a view's auto-Panel, a bare Panel a view names, and
/// a Panel a channel names, from the load or from the handler the
/// call is made in. A view seated in the strip joins no Panel, so
/// the Panel it names stands not.
#[test]
fn panel_calls_stand_on_what_the_host_itself_knows() {
    let dir = TempDir::new("panel-stands");
    script(
        &dir,
        "logs.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                 d.output('build')\n\
                 print('channel', d.panels.float('logs'))\n\
                 end)"
        ),
    );
    script(
        &dir,
        "tools.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'V' }}, function() end)\n\
                 d.panel_view('w', {{ container = 'right-rail', title = 'W', panel = 'review' }}, function() end)\n\
                 d.panel_view('t', {{ container = 'tab-strip', title = 'T', panel = 'x' }}, function() end)\n\
                 d.output('review-log', {{ panel = 'review2' }})\n\
                 d.on('go', function()\n\
                 print('known', d.panels.open('tools'), d.panels.open('review'), d.panels.open('review2'))\n\
                 print('strip', d.panels.open('x'))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "channel\t"),
        Some("channel\ttrue"),
        "a channel the handler opened makes its plugin's auto-Panel stand: {events:?}"
    );
    assert_eq!(
        line_with(&events, "known\t"),
        Some("known\ttrue\ttrue\ttrue"),
        "a view's auto-Panel, a bare Panel a view names, and a Panel a channel names: {events:?}"
    );
    assert_eq!(
        line_with(&events, "strip\t"),
        Some("strip\tfalse"),
        "a view seated in the strip makes no Panel stand: {events:?}"
    );
    assert_eq!(
        panel_verbs_of(&events),
        vec![
            (PanelCall::Float, "logs".to_owned(), None),
            (PanelCall::Open, "tools".to_owned(), None),
            (PanelCall::Open, "review".to_owned(), None),
            (PanelCall::Open, "review2".to_owned(), None),
        ],
        "each standing Panel rides its event: {events:?}"
    );
    assert_eq!(
        panel_call_lines(&events),
        vec!["dropterm.panels.open dropped: no panel 'x' stands"],
        "the one call nothing stands behind costs one line: {events:?}"
    );
}

/// What the host itself knows makes a Panel stand on either rail
/// (left-rail spec): a left-rail view's auto-Panel, and a bare
/// Panel a left-rail view names, both stand.
#[test]
fn panel_calls_stand_on_a_left_rail_view() {
    let dir = TempDir::new("panel-stands-left");
    script(
        &dir,
        "tools.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('v', {{ container = 'left-rail', title = 'V' }}, function() end)\n\
                 d.panel_view('w', {{ container = 'left-rail', title = 'W', panel = 'review' }}, function() end)\n\
                 d.on('go', function()\n\
                 print('left', d.panels.open('tools'), d.panels.open('review'))\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "left\t"),
        Some("left\ttrue\ttrue"),
        "a left-rail view's auto-Panel, and a bare Panel it names, stand: {events:?}"
    );
    assert!(
        panel_call_lines(&events).is_empty(),
        "a standing Panel costs no line: {events:?}"
    );
}

/// The mirror is the pushed list and each push replaces it: a
/// pushed id stands until a push leaves it out. The push is
/// passive: the first work item loads nothing.
#[test]
fn a_panel_call_judges_the_mirror_that_each_push_replaces() {
    let dir = TempDir::new("panels-mirror");
    caller(
        &dir,
        "print('mirror', d.panels.open('ghost'), d.panels.open('wisp'))",
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::PanelsSync {
        panels: vec!["ghost".to_owned(), "wisp".to_owned()],
    });
    let passive = events_until_quiet(&host);
    assert!(
        line_with(&passive, "host thread up").is_some(),
        "the first work item spawns the host: {passive:?}"
    );
    assert!(
        line_with(&passive, "loaded caller").is_none(),
        "no load rides the push: {passive:?}"
    );
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        line_with(&first, "mirror\t"),
        Some("mirror\ttrue\ttrue"),
        "the pushed ids stand: {first:?}"
    );
    assert_eq!(
        panel_verbs_of(&first),
        vec![
            (PanelCall::Open, "ghost".to_owned(), None),
            (PanelCall::Open, "wisp".to_owned(), None),
        ],
        "each good call rides its event: {first:?}"
    );
    host.send(HostCommand::PanelsSync {
        panels: vec!["wisp".to_owned()],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let second = events_until_quiet(&host);
    assert_eq!(
        line_with(&second, "mirror\t"),
        Some("mirror\tfalse\ttrue"),
        "the carry replaces: the ids the last push left out are refused: {second:?}"
    );
}

/// A push riding a reload burst is held, as the tab mirror's is,
/// and served on the reloaded generation: the mirror is the
/// pushed list once the burst is over.
#[test]
fn a_panel_call_mirror_push_riding_a_reload_burst_is_held() {
    let dir = TempDir::new("panels-reload");
    caller(&dir, "print('late', d.panels.open('late'))");
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let first = events_until_quiet(&host);
    assert_eq!(
        line_with(&first, "late\t"),
        Some("late\tfalse"),
        "nothing stands for 'late', and the generation is live: {first:?}"
    );
    // The burst: the reload, then the push right behind it.
    host.send(HostCommand::Reload);
    host.send(HostCommand::PanelsSync {
        panels: vec!["late".to_owned()],
    });
    let _ = events_until_quiet(&host);
    emit(&host, "go");
    let after = events_until_quiet(&host);
    assert_eq!(
        line_with(&after, "late\t"),
        Some("late\ttrue"),
        "the push behind the reload lands on the reloaded generation: {after:?}"
    );
}

/// A bad call answers `false` with one line naming the call and
/// the reason, and nothing raises: the handler runs on to its
/// print. No event rides a refusal.
#[test]
fn a_bad_panel_call_answers_false_with_one_line_and_nothing_raises() {
    let dir = TempDir::new("panels-bad");
    caller(
        &dir,
        "print('bad', d.panels.open('nope'), d.panels.open(7), d.panels.float('Dev'),\n\
             d.panels.dock(), d.panels.open({{}}), d.panels.float('\\xff'))",
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "bad\t"),
        Some("bad\tfalse\tfalse\tfalse\tfalse\tfalse\tfalse"),
        "each bad call answers false, and the handler runs on: {events:?}"
    );
    assert_eq!(
        panel_call_lines(&events),
        vec![
            "dropterm.panels.open dropped: no panel 'nope' stands",
            "dropterm.panels.open rejected: the panel id is of type integer, not string",
            "dropterm.panels.float rejected: the panel id 'Dev' is not a lowercase slug \
                 (letters, digits, hyphens) up to 64 characters",
            "dropterm.panels.dock rejected: the panel id is of type nil, not string",
            "dropterm.panels.open rejected: the panel id is of type table, not string",
            "dropterm.panels.float rejected: the panel id is not UTF-8 text",
        ],
        "one line per refusal, naming the call and the reason: {events:?}"
    );
    assert!(
        panel_verbs_of(&events).is_empty(),
        "no event rides a refusal: {events:?}"
    );
}

/// The port reads no ctx tab: a call inside a `slot-event`
/// handler and inside a panel view's handler rides its event,
/// where a `send_text` in the same handler drops with its
/// standing line.
#[test]
fn a_panel_call_inside_a_slot_event_handler_and_inside_a_view_s_handler_rides_its_event() {
    let dir = TempDir::new("panels-handlers");
    declared_dev(&dir);
    script(
        &dir,
        "tools.lua",
        &format!(
            "{PORT}\n\
                 d.on('slot-event', function()\n\
                 d.send_text('nope')\n\
                 print('press', d.panels.float('dev'))\n\
                 end)\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'V' }}, function()\n\
                 d.send_text('nope')\n\
                 print('ask', d.panels.dock('dev'))\n\
                 return {{ rows = {{ {{ text = 'row' }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "slot-event");
    host.send(HostCommand::PanelAsk {
        token: 7,
        views: vec!["v".to_owned()],
        mirror: serde_json::Value::Null,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelAnswer { token: 7, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        line_with(&events, "press\t"),
        Some("press\ttrue"),
        "the slot-event handler's call answers true: {events:?}"
    );
    assert_eq!(
        line_with(&events, "ask\t"),
        Some("ask\ttrue"),
        "the view handler's call answers true: {events:?}"
    );
    assert_eq!(
        panel_verbs_of(&events),
        vec![
            (PanelCall::Float, "dev".to_owned(), None),
            (PanelCall::Dock, "dev".to_owned(), None),
        ],
        "each call rides its event: {events:?}"
    );
    assert_eq!(
        log_lines(&events)
            .into_iter()
            .filter(|line| bare(line).contains("send_text dropped: no ctx tab"))
            .count(),
        2,
        "the send_text beside each call drops with its standing line: {events:?}"
    );
}

// --- the suggestion (panel-verbs, PV3) ---

/// One Lua value, evaluated on `lua`: the parse's pure pins build
/// their tables this way, on an interpreter each pin keeps alive
/// for the value's life.
fn lua_value(lua: &Lua, text: &str) -> Value {
    lua.load(text).eval().expect("the value evaluates")
}

/// The parsed suggestion, or the panic naming what parsed instead.
fn suggestion_of(parsed: Result<Bounds, String>) -> PanelSuggestion {
    match parsed.expect("a table parses") {
        Bounds::At(suggestion) => suggestion,
        other => panic!("a suggestion, not {other:?}"),
    }
}

/// Four numbers parse, integers and fractions alike, whichever
/// order the script wrote them in.
#[test]
fn panel_call_bounds_parse_four_numbers_integers_and_fractions_alike() {
    let lua = Lua::new();
    assert_eq!(
        suggestion_of(parse_panel_bounds(&lua_value(
            &lua,
            "{ x = 40, y = 48, width = 560, height = 320 }"
        ))),
        PanelSuggestion {
            x: 40.,
            y: 48.,
            w: 560.,
            h: 320.
        }
    );
    assert_eq!(
        suggestion_of(parse_panel_bounds(&lua_value(
            &lua,
            "{ x = 40.5, y = 48, width = 560, height = 320.25 }"
        ))),
        PanelSuggestion {
            x: 40.5,
            y: 48.,
            w: 560.,
            h: 320.25
        }
    );
    assert_eq!(
        suggestion_of(parse_panel_bounds(&lua_value(
            &lua,
            "{ height = 2, width = 3, y = 1, x = 0 }"
        ))),
        PanelSuggestion {
            x: 0.,
            y: 1.,
            w: 3.,
            h: 2.
        },
        "matched by name, not by position"
    );
}

/// Zero and a size under the minimum parse, and so does a place
/// past the drop-down's edge: the clamp is the shell's, at paint.
#[test]
fn panel_call_bounds_parse_zero_and_a_size_under_the_minimum() {
    let lua = Lua::new();
    assert_eq!(
        suggestion_of(parse_panel_bounds(&lua_value(
            &lua,
            "{ x = -50, y = 0, width = 0, height = 100 }"
        ))),
        PanelSuggestion {
            x: -50.,
            y: 0.,
            w: 0.,
            h: 100.
        }
    );
}

/// A table with a missing field, a non-number, a negative size, or
/// a non-finite number is malformed, and the reason names the
/// field.
#[test]
fn panel_call_bounds_parse_a_malformed_table_names_its_field() {
    let lua = Lua::new();
    for (text, reason) in [
        ("{ x = 40 }", "y is missing"),
        (
            "{ x = 40, y = 48, width = 560, height = nil }",
            "height is missing",
        ),
        (
            "{ x = '40', y = 48, width = 560, height = 320 }",
            "x is of type string, not number",
        ),
        (
            "{ x = true, y = 48, width = 560, height = 320 }",
            "x is of type boolean, not number",
        ),
        (
            "{ x = {}, y = 48, width = 560, height = 320 }",
            "x is of type table, not number",
        ),
        (
            "{ x = 40, y = 48, width = -560, height = 320 }",
            "width is negative",
        ),
        (
            "{ x = 40, y = 48, width = 560, height = -0.5 }",
            "height is negative",
        ),
        (
            "{ x = 0/0, y = 48, width = 560, height = 320 }",
            "x is not finite",
        ),
        (
            "{ x = 40, y = 1/0, width = 560, height = 320 }",
            "y is not finite",
        ),
        (
            "{ x = 40, y = 48, width = -1/0, height = 320 }",
            "width is not finite",
        ),
    ] {
        assert_eq!(
            parse_panel_bounds(&lua_value(&lua, text)),
            Ok(Bounds::Malformed(reason.to_owned())),
            "{text}"
        );
    }
}

/// Nil is no suggestion; anything else that is not a table is the
/// refusal, whose line names the type.
#[test]
fn panel_call_bounds_parse_nil_is_no_suggestion_and_a_non_table_is_the_refusal() {
    let lua = Lua::new();
    assert_eq!(parse_panel_bounds(&Value::Nil), Ok(Bounds::None));
    for (text, kind) in [
        ("7", "integer"),
        ("7.5", "number"),
        ("'x'", "string"),
        ("true", "boolean"),
        ("print", "function"),
    ] {
        assert_eq!(
            parse_panel_bounds(&lua_value(&lua, text)),
            Err(format!(
                "rejected: the bounds are of type {kind}, not table"
            )),
            "{text}"
        );
    }
}

/// A good suggestion rides the event with its four numbers; a
/// second argument that is no table refuses the call at one line
/// and no event; a malformed table costs one line and the call
/// goes on `true`, its event carrying no suggestion.
#[test]
fn a_panel_call_suggestion_rides_its_event_and_a_bad_one_costs_one_line() {
    let dir = TempDir::new("panel-suggestion");
    declared_dev(&dir);
    caller(
        &dir,
        "print('ride', d.panels.float('dev', { x = 40, y = 48, width = 560, height = 320 }))\n\
             print('refused', d.panels.float('dev', 7), d.panels.open('dev', 'wide'))\n\
             print('malformed', d.panels.open('dev', { x = 40 }), d.panels.dock('dev', { x = 40 }))",
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "ride\t"),
        Some("ride\ttrue"),
        "a good suggestion answers true: {events:?}"
    );
    assert_eq!(
        line_with(&events, "refused\t"),
        Some("refused\tfalse\tfalse"),
        "a second argument that is no table answers false, and the handler runs on: {events:?}"
    );
    assert_eq!(
        line_with(&events, "malformed\t"),
        Some("malformed\ttrue\ttrue"),
        "a malformed table answers true, and `dock` reads one argument: {events:?}"
    );
    assert_eq!(
        panel_verbs_of(&events),
        vec![
            (
                PanelCall::Float,
                "dev".to_owned(),
                Some(PanelSuggestion {
                    x: 40.,
                    y: 48.,
                    w: 560.,
                    h: 320.,
                }),
            ),
            (PanelCall::Open, "dev".to_owned(), None),
            (PanelCall::Dock, "dev".to_owned(), None),
        ],
        "the refused calls ride no event, the malformed one rides with no suggestion: {events:?}"
    );
    assert_eq!(
        panel_call_lines(&events),
        vec![
            "dropterm.panels.float rejected: the bounds are of type integer, not table",
            "dropterm.panels.open rejected: the bounds are of type string, not table",
            "dropterm.panels.open 'dev': the bounds are malformed (y is missing); the Panel \
                 opens where the cascade puts it",
        ],
        "one line per bad bounds, and none for the good one or for dock's extra argument: {events:?}"
    );
}

/// The refusal and the malformed line come after the id's own
/// refusals: a Panel nothing stands behind is dropped at one line
/// whatever its bounds say.
#[test]
fn a_panel_call_suggestion_never_outspeaks_a_panel_that_does_not_stand() {
    let dir = TempDir::new("panel-suggestion-order");
    caller(
        &dir,
        "print('order', d.panels.float('nope', 7), d.panels.open('nope', { x = 40 }))",
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        line_with(&events, "order\t"),
        Some("order\tfalse\tfalse"),
        "both answer false: {events:?}"
    );
    assert_eq!(
        panel_call_lines(&events),
        vec![
            "dropterm.panels.float dropped: no panel 'nope' stands",
            "dropterm.panels.open dropped: no panel 'nope' stands",
        ],
        "the id's line alone, for either bad bounds: {events:?}"
    );
    assert!(panel_verbs_of(&events).is_empty(), "no event: {events:?}");
}

#[test]
fn settings_ride_the_panel_ask_ctx() {
    let dir = TempDir::new("carry-panel");
    settings_manifest(&dir, r#", "activation": ["on_startup"]"#);
    script(
        &dir,
        "p.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('v', {{ container = 'right-rail', title = 'T' }}, function(ctx)\n\
                   return {{ rows = {{ {{ text = 'panel:' .. tostring(ctx.settings.prefix) }} }} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    sync(&host, "pv");
    host.send(HostCommand::PanelAsk {
        token: 4,
        views: vec!["v".to_owned()],
        mirror: serde_json::Value::Null,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelAnswer { token: 4, .. }),
        LONG_WAIT,
    );
    let answered = events.iter().any(|event| {
        matches!(
            event,
            HostEvent::PanelAnswer { token: 4, values, .. }
                if values.len() == 1
                    && matches!(
                        &values[0].content,
                        Some(crate::core::slots::PanelContent::Rows { rows })
                            if rows.len() == 1
                                && matches!(
                                    &rows[0],
                                    crate::core::slots::PanelItem::Row(row)
                                        if row.spans.len() == 1
                                            && row.spans[0].text == "panel:pv"
                                )
                    )
        )
    });
    assert!(
        answered,
        "the panel ctx carries the view owner's settings: {events:?}"
    );
}

// --- the panel field events (panel-controls, CTL3) ---

/// A log line without the host's `dropterm: plugins: ` prefix.
fn bare(line: &str) -> &str {
    line.strip_prefix("dropterm: plugins: ").unwrap_or(line)
}

/// A plugin registering the `search` view with one field, `q`,
/// followed by `extra`.
fn field_view(dir: &TempDir, id: &str, extra: &str) {
    script(
        dir,
        &format!("{id}.lua"),
        &format!(
            "{PORT}\n\
                 d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
                 return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }} }} }}\n\
                 end)\n\
                 {extra}"
        ),
    );
}

/// A `slot-event` handler printing one line per event under
/// `tag`: the payload's sorted keys, then the kind, the element,
/// the slot, the surface, and the value.
fn saw_handler(tag: &str) -> String {
    format!(
        "d.on('slot-event', function(p)\n\
             local keys = {{}}\n\
             for key in pairs(p) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             print('{tag}', table.concat(keys, ' '), p.kind, p.element_id, p.slot, p.surface, p.value)\n\
             end)"
    )
}

/// The lines one `saw_handler` printed, without the tag.
fn saw<'a>(lines: &'a [String], tag: &str) -> Vec<&'a str> {
    let tag = format!("{tag}\t");
    lines
        .iter()
        .filter_map(|line| bare(line).strip_prefix(tag.as_str()))
        .collect()
}

/// The host over the `owner` plugin, loaded and quiet.
fn field_host(dir: &TempDir) -> LuaHost {
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let _ = events_until_quiet(&host);
    host
}

#[test]
fn a_panel_answer_carries_a_field_row_whole() {
    use crate::core::slots::{PanelContent, PanelField, PanelItem};
    let dir = TempDir::new("panel-field-ask");
    field_view(&dir, "owner", "");
    let host = field_host(&dir);
    host.send(HostCommand::PanelAsk {
        token: 1,
        views: vec!["search".to_owned()],
        mirror: serde_json::Value::Null,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelAnswer { token: 1, .. }),
        LONG_WAIT,
    );
    let Some(HostEvent::PanelAnswer { values, stale, .. }) = events.last() else {
        panic!("the reply lands: {events:?}");
    };
    assert!(!stale);
    assert_eq!(values.len(), 1, "one view asked, one answered");
    assert_eq!(values[0].id, "search");
    assert_eq!(
        values[0].content,
        Some(PanelContent::Rows {
            rows: vec![PanelItem::Field(PanelField {
                field: "q".to_owned(),
                placeholder: Some("Filter…".to_owned()),
                value: None,
                set: None,
            })]
        }),
        "the field row crosses whole"
    );
}

#[test]
fn a_panel_input_change_reaches_the_owner_with_exactly_five_keys() {
    let dir = TempDir::new("panel-input-keys");
    field_view(&dir, "owner", &saw_handler("owner"));
    let host = field_host(&dir);
    host.panel_input("search", "q", "bra", false);
    let lines = logs_until_quiet(&host);
    assert_eq!(
        saw(&lines, "owner"),
        ["element_id kind slot surface value\tinput:change\tq\tsearch\tpanel\tbra"],
        "a change carries five keys: no request_id, and the text as value: {lines:?}"
    );
}

#[test]
fn a_panel_input_reaches_the_view_owner_alone_and_a_row_press_stays_on_the_bus() {
    let dir = TempDir::new("panel-input-owner");
    field_view(&dir, "owner", &saw_handler("owner"));
    script(
        &dir,
        "quiet.lua",
        &format!("{}\n{}", PORT, saw_handler("quiet")),
    );
    let host = field_host(&dir);

    host.panel_input("search", "q", "bra", false);
    host.panel_input("search", "q", "bra", true);
    let lines = logs_until_quiet(&host);
    assert_eq!(
        saw(&lines, "owner"),
        [
            "element_id kind slot surface value\tinput:change\tq\tsearch\tpanel\tbra",
            "element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tbra",
        ],
        "the owner hears the change and the submit"
    );
    assert!(
        saw(&lines, "quiet").is_empty(),
        "the neighbor hears neither: {lines:?}"
    );

    // A row press of the same view is bus-wide: the shell's emit,
    // and both plugins' handlers run.
    host.send(HostCommand::Emit {
        event: slots::SLOT_EVENT.to_owned(),
        payload: serde_json::json!({
            "surface": "panel", "slot": "search", "element_id": "1", "kind": "press",
        }),
    });
    let lines = logs_until_quiet(&host);
    assert_eq!(
        saw(&lines, "owner"),
        ["element_id kind slot surface\tpress\t1\tsearch\tpanel\tnil"],
        "the owner hears the press"
    );
    assert_eq!(
        saw(&lines, "quiet"),
        ["element_id kind slot surface\tpress\t1\tsearch\tpanel\tnil"],
        "and so does the neighbor"
    );
}

#[test]
fn send_text_in_a_panel_input_handler_drops_with_its_line() {
    let dir = TempDir::new("panel-input-send-text");
    field_view(
        &dir,
        "owner",
        "d.on('slot-event', function(p)\n\
             if p.kind == 'input:change' or p.kind == 'input:submit' then d.send_text('typed by a plugin') end\n\
             end)",
    );
    let host = field_host(&dir);
    host.panel_input("search", "q", "ab", false);
    host.panel_input("search", "q", "ab", true);
    let events = events_until_quiet(&host);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, HostEvent::SendText { .. }))
            .count(),
        0,
        "nothing reaches a pane: {events:?}"
    );
    let drops = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(bare(line)),
            _ => None,
        })
        .filter(|line| *line == "send_text dropped: no ctx tab on this dispatch")
        .count();
    assert_eq!(
        drops, 2,
        "each field dispatch drops its send_text with the standing line: {events:?}"
    );
}

#[test]
fn two_panel_submits_are_two_events_each_with_its_own_text() {
    let dir = TempDir::new("panel-input-submits");
    field_view(&dir, "owner", &saw_handler("owner"));
    let host = field_host(&dir);
    host.panel_input("search", "q", "ab", true);
    host.panel_input("search", "q", "cd", true);
    let lines = logs_until_quiet(&host);
    assert_eq!(
        saw(&lines, "owner"),
        [
            "element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tab",
            "element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tcd",
        ],
        "two Enters are two submits, never coalesced, each with its own text"
    );
}

/// A handler held busy (a wall-clock sleep in a C call, well
/// under the hard cap) while five changes arrive: it sees the
/// first text once and the newest once, never the three between;
/// a submit sent meanwhile carries its own text.
#[test]
fn a_burst_of_changes_behind_a_busy_handler_delivers_the_newest_once() {
    let dir = TempDir::new("panel-input-burst");
    field_view(
        &dir,
        "owner",
        "local changes = 0\n\
             d.on('slot-event', function(p)\n\
             if p.kind == 'input:submit' then print('submit ' .. p.value) return end\n\
             if p.kind ~= 'input:change' then return end\n\
             changes = changes + 1\n\
             print('change ' .. p.value)\n\
             if changes == 1 then io.popen('sleep 0.3'):close() end\n\
             end)",
    );
    let host = field_host(&dir);
    host.panel_input("search", "q", "one", false);
    let mut lines = logs_until(&host, |line| bare(line) == "change one", LONG_WAIT);
    assert!(
        lines.iter().any(|line| bare(line) == "change one"),
        "the first change's handler began: {lines:?}"
    );
    for text in ["two", "three", "four"] {
        host.panel_input("search", "q", text, false);
    }
    host.panel_input("search", "q", "submitted", true);
    host.panel_input("search", "q", "five", false);
    // The quiet window (200 ms) is shorter than the handler's
    // sleep, so the drain waits for the burst's last delivery
    // first: the submit queued behind the pending change.
    lines.extend(logs_until(
        &host,
        |line| bare(line) == "submit submitted",
        LONG_WAIT,
    ));
    lines.extend(logs_until_quiet(&host));
    let delivered: Vec<&str> = lines
        .iter()
        .filter_map(|line| bare(line).strip_prefix("change "))
        .collect();
    assert_eq!(
        delivered,
        ["one", "five"],
        "the first once and the newest once, never the three between: {lines:?}"
    );
    let submits: Vec<&str> = lines
        .iter()
        .filter_map(|line| bare(line).strip_prefix("submit "))
        .collect();
    assert_eq!(
        submits,
        ["submitted"],
        "the submit carries its own text, not the change queued around it"
    );
    assert!(
        !lines
            .iter()
            .any(|line| bare(line).contains("had no change queued")),
        "one wake per field stood queued, so no wake found the slot empty: {lines:?}"
    );
}

#[test]
fn a_panel_input_on_a_gone_view_costs_one_line() {
    let dir = TempDir::new("panel-input-gone");
    field_view(&dir, "owner", &saw_handler("owner"));
    let host = field_host(&dir);
    host.panel_input("gone", "q", "x", true);
    host.panel_input("gone", "q", "y", false);
    let lines = logs_until_quiet(&host);
    assert_eq!(
            lines,
            [
                "dropterm: plugins: panel input on view 'gone' reached nobody: the view is not registered".to_owned(),
                "dropterm: plugins: panel input on view 'gone' reached nobody: the view is not registered".to_owned(),
            ],
            "one line each, and no handler runs"
        );
}

#[test]
fn a_panel_input_in_a_reload_burst_is_served_on_the_reloaded_generation() {
    let dir = TempDir::new("panel-input-reload");
    field_view(
        &dir,
        "owner",
        "d.on('slot-event', function() print('generation one') end)",
    );
    let host = field_host(&dir);
    field_view(
        &dir,
        "owner",
        "d.on('slot-event', function() print('generation two') end)",
    );
    host.send(HostCommand::Reload);
    host.panel_input("search", "q", "x", true);
    let mut lines = logs_until(&host, |line| bare(line) == "generation two", LONG_WAIT);
    lines.extend(logs_until_quiet(&host));
    let generations: Vec<&str> = lines
        .iter()
        .filter_map(|line| bare(line).strip_prefix("generation "))
        .collect();
    assert_eq!(
        generations,
        ["two"],
        "held across the reload, served once on the reloaded generation: {lines:?}"
    );
}

#[test]
fn a_panel_input_as_the_first_command_spawns_the_host() {
    let dir = TempDir::new("panel-input-first");
    field_view(&dir, "owner", &saw_handler("owner"));
    let host = LuaHost::new(&dir.0);
    assert!(!host.spawned(), "nothing spawned before a command");
    host.panel_input("search", "q", "x", true);
    assert!(host.spawned(), "the first command materialized the host");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        saw(&lines, "owner"),
        ["element_id kind slot surface value\tinput:submit\tq\tsearch\tpanel\tx"],
        "the lazy load ran, and the submit reached the owner"
    );
}
// --- the panel-controls walk fixture (the chunk's Checkpoint CTL-C) ---

/// The walk fixture's manifest, as its two files are handed to
/// the owner.
const WALK_MANIFEST: &str =
    "{\n  \"name\": \"Fields walk\",\n  \"activation\": [\"on_startup\"]\n}\n";

/// The walk fixture's script, as it is handed to the owner.
const WALK_SCRIPT: &str = r"local d = require('dropterm')

local items = { 'alpha', 'bravo', 'charlie', 'delta' }
local query, set = '', 0

d.panel_view('search', { container = 'right-rail', title = 'Search' },
  function()
    local rows = {
      { field = 'q', placeholder = 'Filter…', value = query, set = set },
      { field = 'go', placeholder = 'Jump to a number' },
    }
    for i, item in ipairs(items) do
      if item:sub(1, #query) == query then
        rows[#rows + 1] = { text = item, id = i }
      end
    end
    return { rows = rows }
  end)

d.on('slot-event', function(p)
  if p.slot ~= 'search' then return end
  if p.kind == 'input:change' and p.element_id == 'q' then
    query = p.value
    print('change', p.value)
    d.emit('status-refresh')
  elseif p.kind == 'input:submit' then
    print('submit', p.element_id, p.value)
  elseif p.kind == 'press' then
    print('pick', items[tonumber(p.element_id)])
  end
end)
";

/// What the walk fixture's view answered to ask `token`, one
/// line per entry: `field <id> value=<v> set=<s>` or
/// `row <text> id=<n>`.
fn walk_rows(host: &LuaHost, token: u64) -> Vec<String> {
    use crate::core::slots::{PanelContent, PanelItem};
    let answer = events_until(
        host,
        |event| matches!(event, HostEvent::PanelAnswer { token: asked, .. } if *asked == token),
        LONG_WAIT,
    );
    let Some(HostEvent::PanelAnswer { values, .. }) = answer.last() else {
        panic!("ask {token} answers: {answer:?}");
    };
    let Some(content) = &values[0].content else {
        panic!("the view answers: {values:?}");
    };
    let PanelContent::Rows { rows } = content else {
        panic!("a rows answer: {content:?}");
    };
    rows.iter()
        .map(|item| match item {
            PanelItem::Field(field) => format!(
                "field {} value={:?} set={:?}",
                field.field, field.value, field.set
            ),
            PanelItem::Row(row) => format!("row {} id={:?}", row.spans[0].text, row.id),
            PanelItem::Chip(chip) => format!("chip {}", chip.chip),
        })
        .collect()
}

/// What the fixture printed, in order: the lines starting with
/// `prefix`, the host's prefix stripped.
fn walk_prints<'a>(lines: impl IntoIterator<Item = &'a str>, prefix: &str) -> Vec<&'a str> {
    lines
        .into_iter()
        .filter(|line| line.starts_with(prefix))
        .collect()
}

/// Log lines without the host's prefix.
fn bare_lines<'a>(lines: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
    lines.into_iter().map(|line| bare(line)).collect()
}

/// Write the walk fixture under `fields-walk`, `script` being the
/// script or its CTL-w3 edit.
fn write_walk_fixture(dir: &TempDir, script: &str) {
    let plugin = dir.join("fields-walk");
    fs::create_dir_all(&plugin).expect("the plugin dir");
    fs::write(plugin.join("plugin.json"), WALK_MANIFEST).expect("the manifest writes");
    fs::write(plugin.join("plugin.lua"), script).expect("the script writes");
}

/// The walk fixture, driven as the shell drives it: what
/// docs/docs/testing.md's rows CTL-w1 and CTL-w3 expect of the script
/// side, and the row press that must stay bus-wide.
#[test]
fn the_walk_fixture_filters_submits_and_still_presses() {
    let dir = TempDir::new("fields-walk");
    write_walk_fixture(&dir, WALK_SCRIPT);
    // A neighbor on the bus: the row press must reach it too.
    script(
        &dir,
        "quiet.lua",
        &format!("{PORT}\n{}", saw_handler("quiet")),
    );
    let host = field_host(&dir);
    let ask = |host: &LuaHost, token: u64| {
        host.send(HostCommand::PanelAsk {
            token,
            views: vec!["search".to_owned()],
            mirror: serde_json::Value::Null,
        });
    };

    // CTL-w1: the first ask answers two field rows and the four
    // item rows.
    ask(&host, 1);
    assert_eq!(
        walk_rows(&host, 1),
        [
            "field q value=Some(\"\") set=Some(0)".to_owned(),
            "field go value=None set=None".to_owned(),
            "row alpha id=Some(1)".to_owned(),
            "row bravo id=Some(2)".to_owned(),
            "row charlie id=Some(3)".to_owned(),
            "row delta id=Some(4)".to_owned(),
        ],
    );

    // CTL-w1: a change reaches the owner once and pulls a refresh;
    // the next ask answers bravo alone, with its id.
    host.panel_input("search", "q", "br", false);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::SegmentsDirty),
        LONG_WAIT,
    );
    assert_eq!(
        walk_prints(bare_lines(log_lines(&events)), "change\t"),
        ["change\tbr"],
        "once, and the refresh follows: {events:?}"
    );
    ask(&host, 2);
    assert_eq!(
        walk_rows(&host, 2),
        [
            "field q value=Some(\"br\") set=Some(0)".to_owned(),
            "field go value=None set=None".to_owned(),
            "row bravo id=Some(2)".to_owned(),
        ],
    );

    // CTL-w1: a submit carries the field's text; the second field
    // submits on its own.
    host.panel_input("search", "q", "bra", true);
    host.panel_input("search", "go", "7", true);
    let lines = logs_until_quiet(&host);
    assert_eq!(
        walk_prints(bare_lines(&lines), "submit\t"),
        ["submit\tq\tbra", "submit\tgo\t7"],
        "{lines:?}"
    );

    // Rows stay the buttons: a row press still crosses the bus to
    // every plugin.
    host.send(HostCommand::Emit {
        event: slots::SLOT_EVENT.to_owned(),
        payload: serde_json::json!({
            "surface": "panel", "slot": "search", "element_id": "2", "kind": "press",
        }),
    });
    let lines = logs_until_quiet(&host);
    assert_eq!(
        walk_prints(bare_lines(&lines), "pick\t"),
        ["pick\tbravo"],
        "{lines:?}"
    );
    assert_eq!(
        saw(&lines, "quiet"),
        ["element_id kind slot surface\tpress\t2\tsearch\tpanel\tnil"],
        "the neighbor hears the press too"
    );

    // CTL-w3: the edit its row names, `local query, set = 'cha',
    // 1`, saved: the reloaded script answers the set text under a
    // changed set, and charlie alone.
    let edited = WALK_SCRIPT.replacen("local query, set = '', 0", "local query, set = 'cha', 1", 1);
    assert_ne!(edited, WALK_SCRIPT, "the row's edit lands in the fixture");
    write_walk_fixture(&dir, &edited);
    host.send(HostCommand::Reload);
    let _ = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelViewsSync { .. }),
        LONG_WAIT,
    );
    ask(&host, 3);
    assert_eq!(
        walk_rows(&host, 3),
        [
            "field q value=Some(\"cha\") set=Some(1)".to_owned(),
            "field go value=None set=None".to_owned(),
            "row charlie id=Some(3)".to_owned(),
        ],
    );

    // CTL-w3: typing `r` reaches the owner, which keeps `char` as
    // the query: charlie still lists, under the same set.
    host.panel_input("search", "q", "char", false);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::SegmentsDirty),
        LONG_WAIT,
    );
    assert_eq!(
        walk_prints(bare_lines(log_lines(&events)), "change\t"),
        ["change\tchar"],
        "{events:?}"
    );
    ask(&host, 4);
    assert_eq!(
        walk_rows(&host, 4),
        [
            "field q value=Some(\"char\") set=Some(1)".to_owned(),
            "field go value=None set=None".to_owned(),
            "row charlie id=Some(3)".to_owned(),
        ],
        "the handler keeps the typed text as the query, and the set stands"
    );
}

// --- output channels (output-channels spec, OC1) ---

/// The channel opens the events carry, in arrival order: the
/// (plugin, name) pair off every `OutputOpen`.
fn output_opens(events: &[HostEvent]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputOpen { plugin, name, .. } => Some((plugin.clone(), name.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_load_time_output_opens_one_channel_under_the_loading_plugin() {
    let dir = TempDir::new("output-load");
    script(
        &dir,
        "toolkit.lua",
        &format!("{PORT}\nassert(d.output('build') ~= nil, 'a handle comes back')"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens(&events),
        vec![("toolkit".to_owned(), "build".to_owned())],
        "one call, one open, under the script's own plugin id: {events:?}"
    );
}

#[test]
fn an_output_inside_a_command_handler_opens_under_that_plugin() {
    let dir = TempDir::new("output-command");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('deploy', 'Deploy', function() d.output('deploy-log') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "deploy".to_owned(),
        tab: 1,
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens(&events),
        vec![("toolkit".to_owned(), "deploy-log".to_owned())],
        "the command's handler opens under the plugin that registered it: {events:?}"
    );
}

#[test]
fn an_output_inside_an_event_handler_opens_under_that_plugin() {
    let dir = TempDir::new("output-event");
    script(
        &dir,
        "toolkit.lua",
        &format!("{PORT}\nd.on('ping', function() d.output('event-log') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "ping");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens(&events),
        vec![("toolkit".to_owned(), "event-log".to_owned())],
        "the event's handler opens under the plugin that registered it: {events:?}"
    );
}

#[test]
fn an_output_inside_the_tab_title_provider_opens_under_that_plugin() {
    let dir = TempDir::new("output-titles");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.tab_title(function()\n\
                   d.output('title-log')\n\
                   return 'a title'\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::QueryTabTitles {
        token: 1,
        tabs: vec![TabTitleAsk {
            tab: 1,
            title: String::new(),
            cwd: None,
            profile: None,
        }],
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::TabTitles { token: 1, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        output_opens(&events),
        vec![("toolkit".to_owned(), "title-log".to_owned())],
        "the provider opens under the plugin that took the seat: {events:?}"
    );
}

#[test]
fn an_output_inside_a_panel_view_opens_under_that_plugin() {
    let dir = TempDir::new("output-view");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks' }}, function()\n\
                   d.output('view-log')\n\
                   return {{ rows = {{}} }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::PanelAsk {
        token: 1,
        views: vec!["tasks".to_owned()],
        mirror: serde_json::Value::Null,
    });
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::PanelAnswer { token: 1, .. }),
        LONG_WAIT,
    );
    assert_eq!(
        output_opens(&events),
        vec![("toolkit".to_owned(), "view-log".to_owned())],
        "the view's handler opens under the plugin that registered it: {events:?}"
    );
}

/// The nested-emit pin (output-channels spec): the owner follows
/// the handler, never the dispatch. `a`'s command handler emits to
/// `b`; `b` opens its channel, then `a` opens its own — each
/// under its own plugin id, in call order.
#[test]
fn a_nested_emit_leaves_the_enclosing_plugins_owner_on_the_frame() {
    let dir = TempDir::new("output-nested");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.output('a-log')\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.on('cross', function() d.output('b-log') end)"),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "go".to_owned(),
        tab: 1,
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens(&events),
        vec![
            ("b".to_owned(), "b-log".to_owned()),
            ("a".to_owned(), "a-log".to_owned())
        ],
        "b's handler opens under b, and a's later call finds a again: {events:?}"
    );
}

/// The restore holds on the raising path too: a nested handler
/// that raises must not leave its owner on the frame.
#[test]
fn a_raising_nested_handler_still_restores_the_enclosing_owner() {
    let dir = TempDir::new("output-nested-raise");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.output('a-log')\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.on('cross', function() error('boom') end)"),
    );
    let host = LuaHost::new(&dir.0);
    host.send(HostCommand::RunCommand {
        name: "go".to_owned(),
        tab: 1,
    });
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens(&events),
        vec![("a".to_owned(), "a-log".to_owned())],
        "the raise path restores too — a's call still opens under a: {events:?}"
    );
}

#[test]
fn bad_channel_names_cost_one_line_each_and_open_nothing() {
    let dir = TempDir::new("output-bad-name");
    let overlong = "x".repeat(MAX_COMMAND_NAME_LEN + 1);
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 assert(d.output('Build') == nil, 'an uppercase name is not a slug')\n\
                 assert(d.output('') == nil, 'the empty name is not a slug')\n\
                 assert(d.output({{}}) == nil, 'a table is not a name')\n\
                 assert(d.output('\\xff') == nil, 'a byte string is not text')\n\
                 assert(d.output('{overlong}') == nil, 'an overlong name is not a slug')\n\
                 d.output('good')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_opens(&events),
        vec![("toolkit".to_owned(), "good".to_owned())],
        "only the slug opens: {events:?}"
    );
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    for shape in [
        "output channel 'Build' rejected".to_owned(),
        "output channel '' rejected".to_owned(),
        "output channel rejected: the name is a table".to_owned(),
        "output channel rejected: the name is not UTF-8 text".to_owned(),
        format!("output channel '{overlong}' rejected"),
    ] {
        assert_eq!(
            lines.iter().filter(|line| line.contains(&shape)).count(),
            1,
            "'{shape}' costs exactly one line: {lines:?}"
        );
    }
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("output channel"))
            .count(),
        5,
        "five bad names, five lines, nothing else: {lines:?}"
    );
}

/// A call with no plugin on the frame — a handler whose entry no
/// scan stamped — costs one line and opens nothing.
#[test]
fn an_output_with_no_owner_on_the_frame_drops_with_one_line() {
    let (events_tx, events_rx) = mpsc::channel();
    let frame = Rc::new(TimeoutFrame::new());
    let current_plugin = Rc::new(std::cell::RefCell::new(None));
    let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
    let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
    let state: SharedState = Rc::new(std::cell::RefCell::new(ResidentState::default()));
    let tabs: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
    let panels: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
    let Some(generation) = Generation::build(
        &events_tx,
        &frame,
        &current_plugin,
        &settings,
        &manifests,
        &state,
        &tabs,
        &panels,
        &tab_scopes,
    ) else {
        panic!("the port installs");
    };
    frame.begin(true, format_args!("a bare unit"));
    generation
        .lua
        .load("local d = require('dropterm')\nassert(d.output('build') == nil)")
        .set_name("bare")
        .exec()
        .expect("the ownerless call returns nil instead of raising");
    drop(generation);
    drop(events_tx);
    let events: Vec<HostEvent> = events_rx.try_iter().collect();
    assert!(
        output_opens(&events).is_empty(),
        "no owner on the frame, no open: {events:?}"
    );
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("output channel 'build' dropped: no plugin owns"))
            .count(),
        1,
        "the ownerless call costs exactly one line: {lines:?}"
    );
}

// --- the channel handle: line and clear (output-channels spec, OC2) ---

/// The channel traffic the events carry, in arrival order: one
/// `line <name>: <text>` or `clear <name>` per event.
fn output_trace(events: &[HostEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputLine { name, text, .. } => Some(format!("line {name}: {text}")),
            HostEvent::OutputClear { name, .. } => Some(format!("clear {name}")),
            _ => None,
        })
        .collect()
}

/// The (plugin, name) identity of every line and clear event, in
/// arrival order.
fn output_identities(events: &[HostEvent]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputLine { plugin, name, .. }
            | HostEvent::OutputClear { plugin, name } => Some((plugin.clone(), name.clone())),
            _ => None,
        })
        .collect()
}

/// The log lines the events carry.
fn log_lines(events: &[HostEvent]) -> Vec<&String> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect()
}

#[test]
fn line_takes_a_string_verbatim_and_a_number_as_tostring_does() {
    let dir = TempDir::new("output-line");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line('x')\n\
                 build:line(42)\n\
                 build:line(12.0)\n\
                 build:line(1 / 3)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_trace(&events),
        vec![
            "line build: x".to_owned(),
            "line build: 42".to_owned(),
            "line build: 12.0".to_owned(),
            "line build: 0.33333333333333".to_owned(),
        ],
        "a string verbatim, a number as Lua's own tostring renders it, in call order: {events:?}"
    );
}

/// The byte cap: a line is cut at [`MAX_LINE_BYTES`] on its
/// character boundary, and each cut costs one line naming the
/// channel. A line at the cap passes whole and costs nothing.
#[test]
fn a_line_past_the_byte_cap_is_cut_on_its_character_boundary_with_one_line() {
    let dir = TempDir::new("output-line-cap");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line(string.rep('a', 5000))\n\
                 build:line(string.rep('b', 4096))\n\
                 build:line(string.rep('c', 4095) .. 'é' .. 'd')\n\
                 build:line(string.rep('e', 4094) .. 'é' .. 'f')\n\
                 build:line(string.rep('g', 4093) .. '\\u{{1F600}}')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let trace = output_trace(&events);
    assert_eq!(
        trace,
        vec![
            format!("line build: {}", "a".repeat(MAX_LINE_BYTES)),
            format!("line build: {}", "b".repeat(MAX_LINE_BYTES)),
            format!("line build: {}", "c".repeat(MAX_LINE_BYTES - 1)),
            format!("line build: {}é", "e".repeat(MAX_LINE_BYTES - 2)),
            format!("line build: {}", "g".repeat(MAX_LINE_BYTES - 3)),
        ],
        "cut at the cap, never inside a character: a straddling character leaves whole: {events:?}"
    );
    let lines = log_lines(&events);
    let cuts: Vec<&&String> = lines
        .iter()
        .filter(|line| line.contains("was cut"))
        .collect();
    assert_eq!(
        cuts.len(),
        4,
        "each cut costs exactly one line; the line exactly at the cap costs none: {lines:?}"
    );
    assert!(
        cuts.iter()
            .all(|line| line.contains("output channel 'build'")),
        "every cut line names the channel: {lines:?}"
    );
}

#[test]
fn a_line_that_is_neither_a_string_nor_a_number_costs_one_line_and_no_event() {
    let dir = TempDir::new("output-line-bad");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line({{}})\n\
                 build:line(nil)\n\
                 build:line(true)\n\
                 build:line(function() end)\n\
                 build:line('\\xff')\n\
                 build:line('after')"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_trace(&events),
        vec!["line build: after".to_owned()],
        "only the string lands, and the handler runs on past every drop: {events:?}"
    );
    let lines = log_lines(&events);
    for shape in [
        "the line is a table",
        "the line is a nil",
        "the line is a boolean",
        "the line is a function",
        "the line is not UTF-8 text",
    ] {
        assert_eq!(
            lines.iter().filter(|line| line.contains(shape)).count(),
            1,
            "'{shape}' costs exactly one line: {lines:?}"
        );
    }
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("output channel 'build'"))
            .count(),
        5,
        "five dropped lines, five lines in the log, nothing else: {lines:?}"
    );
}

#[test]
fn clear_yields_one_clear_event_and_the_channel_takes_lines_after_it() {
    let dir = TempDir::new("output-clear");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line('one')\n\
                 build:clear()\n\
                 build:line('two')\n\
                 local deploy = d.output('deploy')\n\
                 deploy:line('three')\n\
                 deploy:clear()"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_trace(&events),
        vec![
            "line build: one".to_owned(),
            "clear build".to_owned(),
            "line build: two".to_owned(),
            "line deploy: three".to_owned(),
            "clear deploy".to_owned(),
        ],
        "one clear per call, for its own channel only, in call order: {events:?}"
    );
}

/// The handle's identity is fixed at the open: a second handle to
/// the same channel sends to the same (plugin, name), and another
/// plugin's same-named channel is another identity.
#[test]
fn two_handles_to_one_channel_and_two_plugins_to_one_name_keep_their_identities() {
    let dir = TempDir::new("output-handles");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 local build = d.output('build')\n\
                 build:line('first')\n\
                 d.output('build'):line('second')\n\
                 d.output('build'):clear()"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.output('build'):line('b wrote this')"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    assert_eq!(
        output_identities(&events),
        vec![
            ("a".to_owned(), "build".to_owned()),
            ("a".to_owned(), "build".to_owned()),
            ("a".to_owned(), "build".to_owned()),
            ("b".to_owned(), "build".to_owned()),
        ],
        "every handle the factory returns speaks for the channel it was opened for: {events:?}"
    );
}

// --- state: the resident store and `get` (plugin-storage spec, STO2) ---

/// A scratch root's `plugins/` as the host's plugins dir, so the
/// state file the host derives — the plugins dir's parent's
/// `plugins-state.json` — lands inside the scratch and goes with
/// it. The flat fixtures elsewhere put the plugins dir at the
/// scratch root, whose parent is the shared temp dir; they never
/// call `set`, so nothing ever lands there.
fn state_plugins(root: &TempDir) -> PathBuf {
    let plugins = root.join("plugins");
    fs::create_dir_all(&plugins).expect("create the plugins dir");
    plugins
}

/// The state file a host over [`state_plugins`] reads and writes.
fn state_file(root: &TempDir) -> PathBuf {
    root.join(plugins_manifest::STATE_FILE_NAME)
}

/// Write one fixture script into a plugins dir the caller built
/// ([`state_plugins`]), the dir-per-plugin layout.
fn script_in(plugins: &Path, name: &str, text: &str) {
    let id = name.strip_suffix(".lua").unwrap_or(name);
    let plugin_dir = plugins.join(id);
    fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    fs::write(plugin_dir.join(SCRIPT_FILE_NAME), text).expect("write fixture script");
}

/// What the scripts printed, in order: the log lines carrying a
/// tab (`print` joins its arguments with tabs; the host's own
/// lines never carry one), without the `dropterm: plugins:` prefix.
fn prints(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.contains('\t'))
        .map(|line| {
            line.strip_prefix("dropterm: plugins: ")
                .unwrap_or(line)
                .to_owned()
        })
        .collect()
}

/// Run one registered script command.
fn run(host: &LuaHost, name: &str) {
    host.send(HostCommand::RunCommand {
        name: name.to_owned(),
        tab: 1,
    });
}

/// Seed a fixture's state file with one plugin's keys.
fn seed_state(root: &TempDir, plugin: &str, rows: &[(&str, serde_json::Value)]) {
    plugins_manifest::write_state(&state_file(root), &state_of(plugin, rows))
        .expect("seed the state file");
}

#[test]
fn state_get_hands_back_what_the_file_holds_at_launch() {
    let root = TempDir::new("state-get");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "counter.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show the stored values', function()\n\
                   local s = d.state\n\
                   print('runs', s.get('runs'))\n\
                   print('ratio', s.get('ratio'))\n\
                   print('whole', s.get('whole'))\n\
                   print('ok', s.get('ok'))\n\
                   print('name', s.get('name'))\n\
                   local tags = s.get('tags')\n\
                   print('tags', #tags, tags[1], tags[2])\n\
                   local last = s.get('last-run')\n\
                   print('last-run', last.at, last.ok)\n\
                   print('nothing', next(s.get('nothing')))\n\
                   print('empty list', #s.get('empty-list'))\n\
                   print('never set', s.get('never-set'))\n\
                 end)"
        ),
    );
    seed_state(
        &root,
        "counter",
        &[
            ("runs", serde_json::json!(4)),
            ("ratio", serde_json::json!(2.5)),
            ("whole", serde_json::json!(3.0)),
            ("ok", serde_json::json!(true)),
            ("name", serde_json::json!("x")),
            ("tags", serde_json::json!(["a", 1])),
            (
                "last-run",
                serde_json::json!({ "at": 1_735_000_000_i64, "ok": true }),
            ),
            ("nothing", serde_json::json!({})),
            ("empty-list", serde_json::json!([])),
        ],
    );

    let host = LuaHost::new(&plugins);
    run(&host, "show");
    let lines = prints(&logs_until_quiet(&host));
    assert_eq!(
        lines,
        [
            "runs\t4",
            "ratio\t2.5",
            "whole\t3.0",
            "ok\ttrue",
            "name\tx",
            "tags\t2\ta\t1",
            "last-run\t1735000000\ttrue",
            "nothing\tnil",
            "empty list\t0",
            "never set\tnil",
        ]
        .map(str::to_owned),
        "every storable type comes back as itself; an integer stays an integer and a whole float stays a float: {lines:?}"
    );
}

#[test]
fn a_malformed_state_file_costs_its_lines_once_per_host_thread() {
    let root = TempDir::new("state-malformed");
    let plugins = state_plugins(&root);
    script_in(&plugins, "quiet.lua", &format!("{PORT}\nprint('loaded')"));
    fs::write(state_file(&root), "{").expect("a malformed state file");

    let host = LuaHost::new(&plugins);
    emit(&host, "wake");
    // A reload rebuilds the interpreter; the resident store is
    // loaded once, before the first generation.
    host.send(HostCommand::Reload);
    let lines = logs_until_quiet(&host);
    let state_lines: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("plugins-state.json"))
        .collect();
    assert_eq!(
        state_lines.len(),
        1,
        "the load's line is sent out once, not once per generation: {lines:?}"
    );
    assert!(
        state_lines[0].starts_with("dropterm: plugins: plugins-state.json is not valid JSON: "),
        "the line names the file: {state_lines:?}"
    );
}

#[test]
fn a_table_handed_back_by_state_get_is_a_copy() {
    let root = TempDir::new("state-copy");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show the tags', function()\n\
                   local s = d.state\n\
                   local first = s.get('tags')\n\
                   first[1] = 'changed'\n\
                   print('after the change', s.get('tags')[1])\n\
                   print('a fresh table each call', first ~= s.get('tags'))\n\
                 end)"
        ),
    );
    seed_state(&root, "toolkit", &[("tags", serde_json::json!(["a", 1]))]);

    let host = LuaHost::new(&plugins);
    run(&host, "show");
    let lines = prints(&logs_until_quiet(&host));
    assert_eq!(
        lines,
        ["after the change\ta", "a fresh table each call\ttrue"].map(str::to_owned),
        "a got table is the plugin's own copy: the store only moves through set: {lines:?}"
    );
}

/// A call with no plugin on the frame — a handler whose entry no
/// scan stamped — costs one line and reads nil.
#[test]
fn state_calls_with_no_owner_on_the_frame_drop_with_one_line() {
    let (events_tx, events_rx) = mpsc::channel();
    let frame = Rc::new(TimeoutFrame::new());
    let current_plugin = Rc::new(std::cell::RefCell::new(None));
    let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
    let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
    let state: SharedState = Rc::new(std::cell::RefCell::new(ResidentState::default()));
    let tabs: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
    let panels: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
    let Some(generation) = Generation::build(
        &events_tx,
        &frame,
        &current_plugin,
        &settings,
        &manifests,
        &state,
        &tabs,
        &panels,
        &tab_scopes,
    ) else {
        panic!("the port installs");
    };
    frame.begin(true, format_args!("a bare unit"));
    generation
        .lua
        .load(
            "local d = require('dropterm')\n\
                 assert(d.state.get('k') == nil)\n\
                 d.state.set('k', 1)\n\
                 d.state.set('k', nil)",
        )
        .set_name("bare")
        .exec()
        .expect("the ownerless calls return instead of raising");
    drop(generation);
    drop(events_tx);
    let events: Vec<HostEvent> = events_rx.try_iter().collect();
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("state get dropped: no plugin owns this call"))
            .count(),
        1,
        "the ownerless read costs exactly one line: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("state set dropped: no plugin owns this call"))
            .count(),
        2,
        "each ownerless write costs exactly one line: {lines:?}"
    );
    assert!(
        state.borrow().values.is_empty(),
        "no owner on the frame, nothing written"
    );
}

// --- the serde bridge's own rules (plugin-storage spec, STO2) ---

/// What the serde bridge makes of a Lua chunk's return value —
/// the list the state docs are written from: the JSON when it
/// converts, the error's text when it refuses.
fn bridge_json(chunk: &str) -> Result<serde_json::Value, String> {
    let lua = Lua::new();
    let value: Value = lua.load(chunk).eval().expect("the chunk returns a value");
    lua.from_value::<serde_json::Value>(value)
        .map_err(|err| err.to_string())
}

#[test]
fn the_bridge_converts_the_storable_shapes() {
    for (chunk, expected) in [
        ("return true", serde_json::json!(true)),
        ("return false", serde_json::json!(false)),
        ("return 7", serde_json::json!(7)),
        ("return math.maxinteger", serde_json::json!(i64::MAX)),
        ("return math.mininteger", serde_json::json!(i64::MIN)),
        ("return 2.5", serde_json::json!(2.5)),
        ("return 3.0", serde_json::json!(3.0)),
        ("return 'text'", serde_json::json!("text")),
        ("return {}", serde_json::json!({})),
        ("return {1, 2, 'x'}", serde_json::json!([1, 2, "x"])),
        (
            "return {a = 1, b = 'x'}",
            serde_json::json!({ "a": 1, "b": "x" }),
        ),
        (
            "return {list = {1, {deep = true}}, empty = {}, nothing = false}",
            serde_json::json!({ "list": [1, { "deep": true }], "empty": {}, "nothing": false }),
        ),
        (
            "local shared = {1}; return {shared, shared}",
            serde_json::json!([[1], [1]]),
        ),
        (
            "return '\\u{1F600}\\n\"q\"'",
            serde_json::json!("\u{1F600}\n\"q\""),
        ),
    ] {
        assert_eq!(bridge_json(chunk), Ok(expected), "{chunk}");
    }
}

#[test]
fn the_bridge_mangles_the_two_shapes_the_port_refuses_itself() {
    // A table with a border encodes as an array of that length,
    // and its keyed part leaves without a word.
    assert_eq!(bridge_json("return {1, x = 2}"), Ok(serde_json::json!([1])));
    assert_eq!(
        bridge_json("return {[0] = 'z', [1] = 'a'}"),
        Ok(serde_json::json!(["a"]))
    );
    // A number that is not finite reaches serde_json's visitor,
    // which reads it as null.
    assert_eq!(bridge_json("return 0/0"), Ok(serde_json::Value::Null));
    assert_eq!(bridge_json("return 1/0"), Ok(serde_json::Value::Null));
    assert_eq!(bridge_json("return -1/0"), Ok(serde_json::Value::Null));
    assert_eq!(
        bridge_json("return {ratio = 0/0}"),
        Ok(serde_json::json!({ "ratio": null }))
    );
    // A nil at the top of the value reads the same way: why `set`
    // deletes on nil before any conversion.
    assert_eq!(bridge_json("return nil"), Ok(serde_json::Value::Null));
}

#[test]
fn the_bridge_refuses_what_json_cannot_carry() {
    for (chunk, words) in [
        ("return function() end", "unsupported value type `function`"),
        (
            "return {fn = function() end}",
            "unsupported value type `function`",
        ),
        (
            "return coroutine.create(function() end)",
            "unsupported value type `thread`",
        ),
        (
            "local cyclic = {}; cyclic.self = cyclic; return cyclic",
            "recursive table detected",
        ),
        ("return '\\xff'", "byte array"),
        ("return {['\\xff'] = 1}", "byte array"),
        ("return {[3] = 'c'}", "integer `3`"),
        ("return {[true] = 1}", "boolean `true`"),
    ] {
        let refused = bridge_json(chunk).expect_err("the bridge refuses it");
        assert!(refused.contains(words), "{chunk}: {refused}");
    }
}

#[test]
fn the_bridge_caps_nesting_at_128_tables() {
    let nested =
        |depth: usize| format!("local t = 0; for i = 1, {depth} do t = {{t}} end; return t");
    let deepest = bridge_json(&nested(128)).expect("128 tables deep converts");
    let mut depth = 0;
    let mut value = &deepest;
    while let Some(inner) = value.as_array().and_then(|items| items.first()) {
        depth += 1;
        value = inner;
    }
    assert_eq!(
        depth, 128,
        "whole, down to the integer at the bottom: {deepest}"
    );
    assert!(value.is_i64(), "the bottom is the integer: {deepest}");
    let refused = bridge_json(&nested(129)).expect_err("129 tables is past the limit");
    assert!(refused.contains("recursion limit exceeded"), "{refused}");
}

// --- `set`, the vocabulary, and the caps (plugin-storage spec, STO2) ---

/// The log lines the state verbs refused, without the
/// `dropterm: plugins:` prefix.
fn state_refusals(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.contains("state "))
        .map(|line| {
            line.strip_prefix("dropterm: plugins: ")
                .unwrap_or(line)
                .to_owned()
        })
        .collect()
}

#[test]
fn state_set_then_get_in_one_dispatch_and_across_two() {
    let root = TempDir::new("state-set");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "counter.lua",
        &format!(
            "{PORT}\n\
                 d.command('bump', 'Count a run', function()\n\
                   local runs = d.state.get('runs') or 0\n\
                   d.state.set('runs', runs + 1)\n\
                   print('after the set', d.state.get('runs'))\n\
                 end)\n\
                 d.command('read', 'Read the count', function()\n\
                   print('a later dispatch', d.state.get('runs'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "bump");
    run(&host, "bump");
    run(&host, "read");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        [
            "after the set\t1",
            "after the set\t2",
            "a later dispatch\t2",
        ]
        .map(str::to_owned),
        "the spec's own example: set then get in one dispatch, still there in the next, counting in integers: {lines:?}"
    );
}

#[test]
fn state_set_with_a_nil_or_an_absent_value_deletes_the_key() {
    let root = TempDir::new("state-delete");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a list', function()\n\
                   d.state.set('k', {{1, 2}})\n\
                   print('put', #d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-nil', 'Delete with nil', function()\n\
                   d.state.set('k', nil)\n\
                   print('after nil', d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-absent', 'Delete with no value', function()\n\
                   d.state.set('k', 2)\n\
                   d.state.set('k')\n\
                   print('after absent', d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-missing', 'Delete a key never set', function()\n\
                   d.state.set('never-set', nil)\n\
                   print('after a missing key', d.state.get('never-set'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    for command in ["put", "drop-nil", "drop-absent", "drop-missing"] {
        run(&host, command);
    }
    // Four commands queued at once: wait for the last publish's
    // line rather than the quiet window, which a host thread
    // starved by the suite's parallel load can reach between
    // dispatches (the runaway tests' own wait, above).
    let mut lines = logs_until(
        &host,
        |line| line.contains("after a missing key"),
        LONG_WAIT,
    );
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        [
            "put\t2",
            "after nil\tnil",
            "after absent\tnil",
            "after a missing key\tnil",
        ]
        .map(str::to_owned),
        "nil and an absent value both delete: {lines:?}"
    );
    assert!(
        state_refusals(&lines).is_empty(),
        "a delete, even of a key never set, costs nothing: {lines:?}"
    );
}

#[test]
fn a_table_round_trips_through_state() {
    let root = TempDir::new("state-table");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a table', function()\n\
                   d.state.set('last-run', {{ at = 1735000000, ok = true, tags = {{'a', 1}} }})\n\
                   local got = d.state.get('last-run')\n\
                   print('the table', got.at, got.ok, #got.tags, got.tags[1], got.tags[2])\n\
                   d.state.set('empty', {{}})\n\
                   local empty = d.state.get('empty')\n\
                   print('an empty table', next(empty), type(empty))\n\
                   d.state.set('nested', {{ {{x = 1}}, {{y = 2}} }})\n\
                   print('nested', d.state.get('nested')[2].y)\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        [
            "the table\t1735000000\ttrue\t2\ta\t1",
            "an empty table\tnil\ttable",
            "nested\t2",
        ]
        .map(str::to_owned),
        "a table comes back with its shape and its types: {lines:?}"
    );
}

/// The isolation pin (plugin-storage spec): each plugin's `runs`
/// is its own, even when one plugin's handler calls the other's.
#[test]
fn two_plugins_are_isolated_by_their_key_including_through_a_nested_emit() {
    let root = TempDir::new("state-isolated");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.state.set('runs', (d.state.get('runs') or 0) + 1)\n\
                   print('a', d.state.get('runs'))\n\
                 end)"
        ),
    );
    script_in(
        &plugins,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('cross', function()\n\
                   d.state.set('runs', (d.state.get('runs') or 0) + 1)\n\
                   print('b', d.state.get('runs'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "go");
    run(&host, "go");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["b\t1", "a\t1", "b\t2", "a\t2"].map(str::to_owned),
        "one key name, two counts: the nested handler writes b's, the enclosing handler finds a's again: {lines:?}"
    );
}

#[test]
fn a_set_at_load_time_belongs_to_the_loading_plugin() {
    let root = TempDir::new("state-load-time");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.state.set('loaded-at', 7)\n\
                 d.command('show', 'Show it', function()\n\
                   print('from the load', d.state.get('loaded-at'))\n\
                 end)"
        ),
    );
    script_in(
        &plugins,
        "other.lua",
        &format!(
            "{PORT}\n\
                 d.command('peek', 'Peek', function()\n\
                   print('the other plugin', d.state.get('loaded-at'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "show");
    run(&host, "peek");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["from the load\t7", "the other plugin\tnil"].map(str::to_owned),
        "a load-time set is the loading plugin's own: {lines:?}"
    );
}

#[test]
fn every_unstorable_value_costs_one_line_and_writes_nothing() {
    let root = TempDir::new("state-unstorable");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local s = d.state\n\
                 d.command('try', 'Try every bad shape', function()\n\
                   s.set('k', print)\n\
                   print('after the function', s.get('k'))\n\
                   local cyclic = {{}}\n\
                   cyclic.self = cyclic\n\
                   s.set('k', cyclic)\n\
                   print('after the cyclic table', s.get('k'))\n\
                   s.set('k', {{1, x = 2}})\n\
                   print('after the mixed table', s.get('k'))\n\
                   s.set('k', 0 / 0)\n\
                   print('after the nan', s.get('k'))\n\
                   s.set('k', 1 / 0)\n\
                   print('after the infinity', s.get('k'))\n\
                   s.set('k', {{ok = true, bad = print}})\n\
                   print('after the nested function', s.get('k'))\n\
                   s.set('k', {{[0] = 'z'}})\n\
                   print('after the zero key', s.get('k'))\n\
                   s.set('k', {{[true] = 1}})\n\
                   print('after the boolean key', s.get('k'))\n\
                   s.set('k', '\\xff')\n\
                   print('after the byte string', s.get('k'))\n\
                   s.set('k', coroutine.create(function() end))\n\
                   print('after the thread', s.get('k'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "try");
    let lines = logs_until_quiet(&host);
    let refused = "state set rejected for 'toolkit' ('k'): ";
    assert_eq!(
        state_refusals(&lines),
        [
            format!("{refused}a value of type function cannot be stored"),
            format!("{refused}a table that contains itself cannot be stored"),
            format!(
                "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
            ),
            format!("{refused}a number must be finite"),
            format!("{refused}a number must be finite"),
            format!("{refused}a value of type function cannot be stored"),
            format!(
                "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
            ),
            format!(
                "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
            ),
            format!("{refused}a string must be UTF-8 text"),
            format!("{refused}a value of type thread cannot be stored"),
        ],
        "one line per refused shape, each naming the plugin, the key, and the reason: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            "after the function\tnil",
            "after the cyclic table\tnil",
            "after the mixed table\tnil",
            "after the nan\tnil",
            "after the infinity\tnil",
            "after the nested function\tnil",
            "after the zero key\tnil",
            "after the boolean key\tnil",
            "after the byte string\tnil",
            "after the thread\tnil",
        ]
        .map(str::to_owned),
        "the handler runs on past every refusal, and nothing landed: {lines:?}"
    );
}

#[test]
fn a_wrong_shaped_state_key_costs_one_line_on_both_verbs() {
    let root = TempDir::new("state-bad-key");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local s = d.state\n\
                 d.command('try', 'Try bad keys', function()\n\
                   print('a number key reads', s.get(42))\n\
                   s.set(42, 'v')\n\
                   print('after the number key', s.get('42'))\n\
                   print('a missing key reads', s.get())\n\
                   s.set()\n\
                   print('after the missing key', s.get('v'))\n\
                   print('a byte string key reads', s.get('\\xff'))\n\
                   s.set('\\xff', 'v')\n\
                   print('after the byte string key', s.get('v'))\n\
                   print('a table key reads', s.get({{}}))\n\
                   print('the store', s.get('42'), s.get('v'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "try");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        state_refusals(&lines),
        [
            "state key rejected: the key is of type integer, not string",
            "state key rejected: the key is of type integer, not string",
            "state key rejected: the key is of type nil, not string",
            "state key rejected: the key is of type nil, not string",
            "state key rejected: the key is not UTF-8 text",
            "state key rejected: the key is not UTF-8 text",
            "state key rejected: the key is of type table, not string",
        ]
        .map(str::to_owned),
        "one line per bad key on either verb, and a number is never coerced into a key: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            "a number key reads\tnil",
            "after the number key\tnil",
            "a missing key reads\tnil",
            "after the missing key\tnil",
            "a byte string key reads\tnil",
            "after the byte string key\tnil",
            "a table key reads\tnil",
            "the store\tnil\tnil",
        ]
        .map(str::to_owned),
        "the handler runs on, and nothing landed: {lines:?}"
    );
}

#[test]
fn the_state_caps_refuse_one_line_each_and_pass_at_their_boundary() {
    let root = TempDir::new("state-caps");
    let plugins = state_plugins(&root);
    let key_cap = plugins_manifest::MAX_STATE_KEY_BYTES;
    let value_cap = plugins_manifest::MAX_STATE_VALUE_BYTES;
    // The plugin holds two keys when the loop starts (`fits` and
    // `blob`), so k1..k254 fill the count to its cap exactly.
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local s = d.state\n\
                 local fits = string.rep('k', {key_cap})\n\
                 local overlong = string.rep('k', {})\n\
                 d.command('try', 'Ride the caps', function()\n\
                   s.set(fits, 'fits')\n\
                   print('the 128-byte key', s.get(fits))\n\
                   s.set(overlong, 'v')\n\
                   print('after the 129-byte key', s.get(overlong))\n\
                   s.set('blob', string.rep('x', {}))\n\
                   print('the value at the cap', #s.get('blob'))\n\
                   s.set('blob', string.rep('x', {}))\n\
                   print('after the value past the cap', #s.get('blob'))\n\
                   for i = 1, 254 do s.set('k' .. i, i) end\n\
                   s.set('k1', 'again')\n\
                   print('the overwrite at the count cap', s.get('k1'))\n\
                   s.set('one-too-many', 1)\n\
                   print('after the 257th key', s.get('one-too-many'))\n\
                 end)",
            key_cap + 1,
            value_cap - 2,
            value_cap - 1,
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "try");
    let lines = logs_until_quiet(&host);
    let refused = "state set rejected for 'toolkit' (";
    assert_eq!(
        state_refusals(&lines),
        [
            format!(
                "{refused}'{}'): a key is at most 128 bytes",
                "k".repeat(key_cap + 1)
            ),
            format!("{refused}'blob'): a value is at most 65536 bytes of JSON"),
            format!("{refused}'one-too-many'): a plugin keeps at most 256 keys"),
        ],
        "three refusals for the three rides past a cap: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            "the 128-byte key\tfits",
            "after the 129-byte key\tnil",
            "the value at the cap\t65534",
            "after the value past the cap\t65534",
            "the overwrite at the count cap\tagain",
            "after the 257th key\tnil",
        ]
        .map(str::to_owned),
        "each cap passes on one side and refuses on the other; a refused write leaves what stood: {lines:?}"
    );
}

// --- durability: the dirty mark and its flush (plugin-storage spec, STO3) ---

/// One plugin's keys as the state file should hold them.
fn state_of(plugin: &str, rows: &[(&str, serde_json::Value)]) -> StateValues {
    StateValues::from([(
        plugin.to_owned(),
        rows.iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )])
}

/// Wait for a fixture's state file to appear (a flush may still be
/// under way) and read it back through the tolerant reader.
fn state_on_disk(root: &TempDir) -> StateValues {
    let deadline = Instant::now() + LONG_WAIT;
    loop {
        if state_file(root).is_file() {
            let (values, logs) = plugins_manifest::read_state(&state_file(root));
            assert!(logs.is_empty(), "{logs:?}");
            return values;
        }
        assert!(
            Instant::now() < deadline,
            "the state file never appeared: {}",
            state_file(root).display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One unit, five writes, one flush — and none of it before the
/// unit ends. The handler blocks inside a C call (reading a pipe
/// from a shell that waits for a file the test creates), so the
/// test can look at the disk while the unit is still open.
#[test]
fn a_units_writes_land_once_and_only_once_the_unit_ends() {
    let root = TempDir::new("state-one-write");
    let plugins = state_plugins(&root);
    let gate = root.join("gate");
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('burst', 'Five writes', function()\n\
                   for i = 1, 5 do d.state.set('k' .. i, i) end\n\
                   print('half', 5)\n\
                   local release = io.popen('while [ ! -e \"{gate}\" ]; do sleep 0.01; done')\n\
                   release:read('a')\n\
                   release:close()\n\
                   print('done', 5)\n\
                 end)",
            gate = gate.display(),
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "burst");
    let lines = logs_until(&host, |line| line.contains("half\t5"), LONG_WAIT);
    // The unit is open: the handler is back in Lua or inside its
    // C call, and cannot return until the gate file exists.
    let on_disk = fs::read(state_file(&root)).ok();
    fs::write(&gate, "").expect("open the gate");
    assert_eq!(
        on_disk, None,
        "nothing reaches the disk while the unit is open: {lines:?}"
    );
    logs_until(&host, |line| line.contains("done\t5"), LONG_WAIT);
    assert_eq!(
        state_on_disk(&root),
        state_of(
            "toolkit",
            &[
                ("k1", serde_json::json!(1)),
                ("k2", serde_json::json!(2)),
                ("k3", serde_json::json!(3)),
                ("k4", serde_json::json!(4)),
                ("k5", serde_json::json!(5)),
            ]
        ),
        "the unit's five writes land together once it ends"
    );
}

#[test]
fn a_value_survives_a_reload_and_reads_in_the_next_dispatch() {
    let root = TempDir::new("state-reload");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('k', 'v') end)\n\
                 d.command('take', 'Take it', function() print('take', d.state.get('k')) end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let mut lines = logs_until_quiet(&host);
    host.send(HostCommand::Reload);
    lines.extend(logs_until_quiet(&host));
    run(&host, "take");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded toolkit"))
            .count(),
        2,
        "the reload re-ran the script on a fresh interpreter: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["take\tv"].map(str::to_owned),
        "the rebuilt interpreter's handler reads what the old one wrote: {lines:?}"
    );
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))])
    );
}

/// The hard-cap path: a handler that writes and then spins is
/// aborted and its interpreter torn down — the write is on disk
/// all the same, and the rebuilt generation reads it.
#[test]
fn a_write_before_a_runaway_handler_survives_the_hard_cap_on_disk() {
    let root = TempDir::new("state-hard-cap");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('spin', 'Write, then spin', function()\n\
                   d.state.set('k', 'kept')\n\
                   while true do end\n\
                 end)\n\
                 d.command('take', 'Take it', function() print('take', d.state.get('k')) end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "spin");
    let mut lines = logs_until(
        &host,
        |line| line.contains("ran past the hard cap"),
        LONG_WAIT,
    );
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("kept"))]),
        "the write is on disk though its handler never returned: {lines:?}"
    );
    run(&host, "take");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["take\tkept"].map(str::to_owned),
        "and the rebuilt generation still reads it: {lines:?}"
    );
}

#[test]
fn dropping_the_host_handle_flushes_a_pending_set() {
    let root = TempDir::new("state-drop");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function()\n\
                   d.state.set('k', 'v')\n\
                   print('put', 'v')\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    logs_until(&host, |line| line.contains("put\tv"), LONG_WAIT);
    drop(host);
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))]),
        "the thread's exit leaves no write behind"
    );
}

#[test]
fn a_failed_flush_costs_one_line_and_the_next_unit_retries() {
    let root = TempDir::new("state-failed-flush");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function()\n\
                   d.state.set('k', 'v')\n\
                   print('put', 'v')\n\
                 end)\n\
                 d.command('noop', 'Write nothing', function() print('noop') end)"
        ),
    );
    // The temp path occupied by a directory: no write can start.
    let temp = root
        .0
        .join(format!("{}.tmp", plugins_manifest::STATE_FILE_NAME));
    fs::create_dir_all(&temp).expect("the temp path as a directory");

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let mut lines = logs_until(
        &host,
        |line| line.contains("plugins-state.json would not write"),
        LONG_WAIT,
    );
    assert!(
        !state_file(&root).exists(),
        "a failed write lands nothing: {lines:?}"
    );
    fs::remove_dir(&temp).expect("clear the temp path");
    run(&host, "noop");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("would not write"))
            .count(),
        1,
        "one line for the failed unit, and none once the retry lands: {lines:?}"
    );
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))]),
        "the next unit retries the write it still owes, though it wrote nothing itself: {lines:?}"
    );
}

#[test]
fn a_unit_without_a_write_writes_nothing() {
    let root = TempDir::new("state-clean");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('k', 'v') end)\n\
                 d.command('noop', 'Write nothing', function() print('noop') end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    logs_until_quiet(&host);
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))])
    );
    fs::remove_file(state_file(&root)).expect("take the file away");
    run(&host, "noop");
    let lines = logs_until_quiet(&host);
    assert!(
        !state_file(&root).exists(),
        "a unit that wrote nothing costs no write: {lines:?}"
    );
}

/// The orphan rule (plugin-storage spec): nothing deletes stored
/// data because a directory went missing — a block whose plugin is
/// gone stays through another plugin's write — while a plugin that
/// deletes its own last key takes its own block with it.
#[test]
fn a_removed_plugins_block_stays_and_an_emptied_block_leaves() {
    let root = TempDir::new("state-orphans");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('x', 1) end)\n\
                 d.command('drop', 'Delete it', function() d.state.set('x', nil) end)"
        ),
    );
    seed_state(&root, "gone", &[("k", serde_json::json!(1))]);

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    logs_until_quiet(&host);
    let mut expected = state_of("gone", &[("k", serde_json::json!(1))]);
    expected.extend(state_of("toolkit", &[("x", serde_json::json!(1))]));
    assert_eq!(
        state_on_disk(&root),
        expected,
        "a missing directory costs a plugin nothing, through another plugin's write"
    );
    run(&host, "drop");
    logs_until_quiet(&host);
    assert_eq!(
        state_on_disk(&root),
        state_of("gone", &[("k", serde_json::json!(1))]),
        "the emptied block leaves the file; the removed plugin's stays"
    );
}

// --- the owner's walk fixture, run headlessly (plugin-storage spec, STO4) ---

/// The docs' State example, lifted from docs/docs/plugin-state.md: the
/// first fenced Lua block of its State section, so the walk fixture
/// runs what the docs teach and not a copy that could drift.
fn docs_state_example() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## State\n")
        .expect("the docs carry the State section");
    let (_, block) = rest
        .split_once("```lua\n")
        .expect("the section opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

/// One walk fixture plugin, the files the chunk's handoff shows: a
/// manifest declaring one command, and a script whose handler runs
/// the docs' State example — the example's first line is the
/// script's header — and prints the count it just stored.
fn walk_plugin(plugins: &Path, id: &str, name: &str, command: &str) {
    let (header, example) = docs_state_example()
        .split_once('\n')
        .expect("the example is several lines");
    let dir = plugins.join(id);
    fs::create_dir_all(&dir).expect("create the plugin dir");
    fs::write(
            dir.join(plugins_manifest::MANIFEST_FILE_NAME),
            format!(
                "{{\n  \"name\": \"{name}\",\n  \"commands\": [\n    {{ \"id\": \"{command}\", \"description\": \"{name}: {command}\" }}\n  ]\n}}\n"
            ),
        )
        .expect("write the manifest");
    fs::write(
        dir.join(SCRIPT_FILE_NAME),
        format!(
            "{header}\n\n\
                 dropterm.command('{command}', '{name}: {command}', function()\n\
                 {example}\n\
                 print('runs', dropterm.state.get('runs'))\n\
                 end)\n"
        ),
    )
    .expect("write the script");
}

/// The walk of Checkpoint STO-C, headlessly: three presses, a
/// quit, a relaunch, a fourth press — 1, 2, 3, then 4 — and a
/// second plugin with the same handler and the same key starting
/// from its own 1; the file holds both plugins' blocks.
#[test]
fn the_walk_fixture_counts_per_plugin_and_across_a_relaunch() {
    let root = TempDir::new("state-walk-fixture");
    let plugins = state_plugins(&root);
    walk_plugin(&plugins, "state-walk", "State walk", "run");
    walk_plugin(&plugins, "state-walk-two", "State walk two", "run-too");

    let host = LuaHost::new(&plugins);
    for _ in 0..3 {
        run(&host, "run");
    }
    // Three presses queued at once: wait for the third publish's
    // line rather than the quiet window, which a starved host
    // thread can reach between dispatches (the delete pin above
    // waits the same way).
    let mut lines = logs_until(&host, |line| line.contains("runs\t3"), LONG_WAIT);
    lines.extend(logs_until_quiet(&host));
    // Quit, and relaunch over the same plugins dir. The handle's
    // drop disconnects the channel; the thread notices, exits, and
    // its exit flush lands some time after — a whole-file write of
    // this host's own store. The relaunch reads and writes the
    // same file, so the wait below holds the relaunch until the
    // exit flush's signature (runs back to 3 on disk) has landed:
    // past it the first host never writes again, and the second
    // host's blocks cannot be clobbered by a stale whole-file
    // write arriving late.
    drop(host);
    let exit_flush = Instant::now() + LONG_WAIT;
    loop {
        let landed = state_file(&root).is_file().then(|| {
            let (values, logs) = plugins_manifest::read_state(&state_file(&root));
            assert!(logs.is_empty(), "{logs:?}");
            values["state-walk"]["runs"] == serde_json::json!(3)
        });
        if landed == Some(true) {
            break;
        }
        assert!(
            Instant::now() < exit_flush,
            "the first host's exit flush never landed: {lines:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let host = LuaHost::new(&plugins);
    run(&host, "run");
    run(&host, "run-too");
    // The second plugin's first publish is the last line this
    // launch writes: wait for it, then drain the rest.
    lines.extend(logs_until(
        &host,
        |line| line.contains("runs\t1"),
        LONG_WAIT,
    ));
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["runs\t1", "runs\t2", "runs\t3", "runs\t4", "runs\t1",].map(str::to_owned),
        "three presses, a relaunch, a fourth; then the second plugin's own first: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("state-walk: activating for command 'run'"))
            .count(),
        2,
        "each launch's first press pays the load, on the lazy activation path the owner's press takes: {lines:?}"
    );
    let on_disk = state_on_disk(&root);
    assert_eq!(
        on_disk.keys().collect::<Vec<_>>(),
        ["state-walk", "state-walk-two"]
    );
    assert_eq!(
        on_disk["state-walk"]["runs"],
        serde_json::json!(4),
        "an integer in the file: {on_disk:?}"
    );
    assert_eq!(on_disk["state-walk-two"]["runs"], serde_json::json!(1));
    let last_run = on_disk["state-walk"]["last-run"]
        .as_object()
        .expect("the example stores a table");
    assert_eq!(
        last_run.len(),
        2,
        "the example's last-run shape, in whatever order the script's table yielded it: {last_run:?}"
    );
    assert!(
        last_run["at"].is_i64(),
        "os.time() stays an integer: {last_run:?}"
    );
    assert_eq!(last_run["ok"], serde_json::json!(true));
}

/// Walk row 3, headlessly: a handler whose whole body is one bad
/// `set` costs exactly one line per press, and the press leaves the
/// file as it found it.
#[test]
fn the_walks_wrong_shape_row_costs_one_line_and_leaves_the_file_as_it_was() {
    let root = TempDir::new("state-walk-bad-shape");
    let plugins = state_plugins(&root);
    walk_plugin(&plugins, "state-walk", "State walk", "run");
    let host = LuaHost::new(&plugins);
    // One good press first, so the file holds something to keep.
    run(&host, "run");
    logs_until_quiet(&host);
    let before = fs::read(state_file(&root)).expect("the file holds the first press");

    // The handoff's edit, and the reload a save triggers in the app.
    fs::write(
        plugins.join("state-walk").join(SCRIPT_FILE_NAME),
        format!(
            "{PORT}\n\
                 d.command('run', 'State walk: run', function() d.state.set('x', print) end)\n"
        ),
    )
    .expect("the edited handler");
    host.send(HostCommand::Reload);
    logs_until_quiet(&host);

    run(&host, "run");
    let lines = logs_until_quiet(&host);
    assert_eq!(
            lines,
            ["dropterm: plugins: state set rejected for 'state-walk' ('x'): a value of type function cannot be stored"]
                .map(str::to_owned),
            "one press, one dropterm: line, and it is the refusal itself: {lines:?}"
        );
    let after = fs::read(state_file(&root)).expect("the file still stands");
    assert_eq!(
        after, before,
        "the refused press leaves the file as it found it"
    );
}

/// The nesting cap is what the file can hold: a value at the cap
/// round-trips through the disk and a relaunch, and one table
/// deeper is refused before it can make the file unreadable.
#[test]
fn a_value_at_the_nesting_cap_round_trips_through_the_file_and_one_deeper_is_refused() {
    let root = TempDir::new("state-depth");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local function nested(depth)\n\
                   local t = 'bottom'\n\
                   for _ = 1, depth do t = {{t}} end\n\
                   return t\n\
                 end\n\
                 d.command('put', 'Put nested values', function()\n\
                   d.state.set('at-cap', nested({cap}))\n\
                   d.state.set('one-deeper', nested({deeper}))\n\
                 end)\n\
                 d.command('take', 'Read it back', function()\n\
                   local value = d.state.get('at-cap')\n\
                   local depth = 0\n\
                   while type(value) == 'table' do depth = depth + 1; value = value[1] end\n\
                   print('the depth', depth, value)\n\
                   print('one deeper', d.state.get('one-deeper'))\n\
                 end)",
            cap = MAX_STATE_DEPTH,
            deeper = MAX_STATE_DEPTH + 1,
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let mut lines = logs_until_quiet(&host);
    // Quit, and relaunch over the same plugins dir: the file must
    // read back whole, the deep value inside it.
    drop(host);
    let host = LuaHost::new(&plugins);
    run(&host, "take");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        state_refusals(&lines),
        [format!(
            "state set rejected for 'toolkit' ('one-deeper'): a value may nest at most {MAX_STATE_DEPTH} tables deep"
        )],
        "one table deeper than the cap is refused, at its one line: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            format!("the depth\t{MAX_STATE_DEPTH}\tbottom"),
            "one deeper\tnil".to_owned(),
        ],
        "the value at the cap comes back from the file as deep as it went in: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("is not valid JSON")),
        "a value the port admits must never make the file unreadable: {lines:?}"
    );
}

// --- the progress seat: the port and the birth (progress-slot
// spec, PG3) ---

/// The items the events carry, in arrival order: one per
/// `Progress` report, `None` for an emptied seat.
fn progress_items(events: &[HostEvent]) -> Vec<Option<ProgressItem>> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Progress { item } => Some(item.clone()),
            _ => None,
        })
        .collect()
}

/// The lines the events carry that speak of the progress seat.
fn progress_lines(events: &[HostEvent]) -> Vec<String> {
    log_lines(events)
        .into_iter()
        .filter(|line| line.contains(": progress "))
        .cloned()
        .collect()
}

/// `deploy` as the spec's example opens it.
fn deploy_item() -> ProgressItem {
    ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 0,
        cancellable: true,
    }
}

/// Drain the spawn's own events first, the first birth's empty
/// seat report among them, so a test reads its handler's alone.
fn settle_birth(host: &LuaHost) {
    emit(host, "wake");
    let _ = events_until_quiet(host);
}

#[test]
fn the_progress_port_reports_the_whole_item_on_each_verb() {
    let dir = TempDir::new("progress");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('deploy', function()\n\
                   d.progress.open('deploy', {{ title = 'Deploying', total = 10, cancellable = true }})\n\
                   d.progress.advance('deploy', 3)\n\
                   d.progress.advance('deploy')\n\
                   d.progress.advance('deploy', 50)\n\
                   d.progress.finish('deploy')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    settle_birth(&host);
    emit(&host, "deploy");
    let events = events_until_quiet(&host);
    let item = |done: u32| {
        Some(ProgressItem {
            done,
            ..deploy_item()
        })
    };
    assert_eq!(
        progress_items(&events),
        [item(0), item(3), item(4), item(10), None],
        "each change reports the whole item, an advance by default 1, the \
             one past the total clamps, finish empties the seat: {events:?}"
    );
    // A good open is the one line the calls cost; advance and
    // finish log nothing.
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'deploy' opened".to_owned()],
        "{events:?}"
    );
}

#[test]
fn each_bad_progress_shape_costs_one_line_and_no_event() {
    let dir = TempDir::new("progress-bad");
    script(
        &dir,
        "progress-bad.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   d.progress.open(7)\n\
                   d.progress.open({{}})\n\
                   d.progress.open('\\xff')\n\
                   d.progress.open('Deploy')\n\
                   d.progress.open('opts', 'Deploying')\n\
                   d.progress.open('key', {{ colour = 'red' }})\n\
                   d.progress.open('numkey', {{ [1] = 'x' }})\n\
                   d.progress.open('title', {{ title = '' }})\n\
                   d.progress.open('title-type', {{ title = 3 }})\n\
                   d.progress.open('zero', {{ total = 0 }})\n\
                   d.progress.open('fraction', {{ total = 2.5 }})\n\
                   d.progress.open('negative', {{ total = -5 }})\n\
                   d.progress.open('count', {{ total = 'ten' }})\n\
                   d.progress.open('flag', {{ cancellable = 'yes' }})\n\
                   d.progress.advance('ghost', 1)\n\
                   d.progress.advance('ghost')\n\
                   d.progress.finish('ghost')\n\
                   d.progress.advance(9, 1)\n\
                   d.progress.advance(nil, 0)\n\
                   d.progress.advance(nil, 1.5)\n\
                   d.progress.open('deploy', {{ total = 4.0 }})\n\
                   d.progress.open('deploy', {{ total = 9 }})\n\
                   d.progress.advance('deploy', 0)\n\
                   d.progress.finish(nil)\n\
                   d.progress.open('build')\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    settle_birth(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    // Every bad call is one line, in call order, and nothing else
    // speaks: a float with no fraction passes as a total.
    let line = |text: &str| format!("dropterm: plugins: progress {text}");
    let slug = format!(
        "rejected: ids are lowercase slugs (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters",
    );
    let total = "rejected: total must be a positive whole number";
    let unknown = "dropped: no item of that id is open";
    let no_id = "rejected: the id is of type";
    assert_eq!(
        progress_lines(&events),
        [
            line(&format!("open {no_id} integer, not string")),
            line(&format!("open {no_id} table, not string")),
            line("open rejected: the id is not UTF-8 text"),
            line(&format!("open 'Deploy' {slug}")),
            line("open 'opts' rejected: the options are a string, not a table"),
            line("open 'key' rejected: unknown option 'colour' (title, total, cancellable)"),
            line("open 'numkey' rejected: an option key is of type integer, not string"),
            line("open 'title' rejected: the title is empty"),
            line("open 'title-type' rejected: the title is of type integer, not string"),
            line(&format!("open 'zero' {total}")),
            line(&format!("open 'fraction' {total}")),
            line(&format!("open 'negative' {total}")),
            line(&format!("open 'count' {total}")),
            line("open 'flag' rejected: cancellable is of type string, not boolean"),
            line(&format!("advance 'ghost' {unknown}")),
            line(&format!("advance 'ghost' {unknown}")),
            line(&format!("finish 'ghost' {unknown}")),
            line(&format!("advance {no_id} integer, not string")),
            line(&format!("advance {no_id} nil, not string")),
            line(&format!("advance {no_id} nil, not string")),
            line("'deploy' opened"),
            line("'deploy' dropped: that item is already open"),
            line("advance 'deploy' rejected: by must be a positive whole number"),
            line(&format!("finish {no_id} nil, not string")),
            line("'build' replaced 'deploy' (one live item)"),
        ],
        "{events:?}"
    );
    // An untitled, uncancelled item reads its id.
    let plain = |id: &str, total: Option<u32>| {
        Some(ProgressItem {
            id: id.to_owned(),
            title: id.to_owned(),
            total,
            done: 0,
            cancellable: false,
        })
    };
    assert_eq!(
        progress_items(&events),
        [plain("deploy", Some(4)), plain("build", None)],
        "only the two good opens move the seat: {events:?}"
    );
}

#[test]
fn advancing_an_indeterminate_item_costs_no_line_and_no_event() {
    let dir = TempDir::new("progress-indeterminate");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function()\n\
                   d.progress.open('deploy')\n\
                   d.progress.advance('deploy')\n\
                   d.progress.advance('deploy', 5)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    settle_birth(&host);
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        progress_items(&events),
        [Some(ProgressItem {
            title: "deploy".to_owned(),
            total: None,
            cancellable: false,
            ..deploy_item()
        })],
        "the open reports; the two advances against no total report nothing: {events:?}"
    );
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'deploy' opened".to_owned()],
        "{events:?}"
    );
}

#[test]
fn every_generation_birth_reports_the_empty_seat_and_names_a_standing_item_once() {
    let dir = TempDir::new("progress-birth");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('go', function() d.progress.open('deploy', {{ total = 10 }}) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // The first birth: the empty seat rides beside the interpreter's
    // marker, before any script loads, and nothing stood to name.
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let birth = events
        .iter()
        .position(|event| matches!(event, HostEvent::StylesReset))
        .expect("the first birth's marker");
    assert!(
        matches!(&events[birth + 1], HostEvent::Progress { item: None }),
        "the empty seat rides the first birth: {events:?}"
    );
    assert!(
        progress_lines(&events).is_empty(),
        "nothing stood at the first birth: {events:?}"
    );

    // An item stands across a dispatch boundary.
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(
        progress_items(&events),
        [Some(ProgressItem {
            title: "deploy".to_owned(),
            cancellable: false,
            ..deploy_item()
        })]
    );

    // The reload: the next birth's marker leads, the empty seat
    // rides beside it, and one line names the item that died with
    // the old interpreter.
    host.send(HostCommand::Reload);
    let events = events_until_quiet(&host);
    let birth = events
        .iter()
        .position(|event| matches!(event, HostEvent::StylesReset))
        .expect("the reload's birth marker");
    assert_eq!(
        birth, 0,
        "the reload's own events lead with the marker: {events:?}"
    );
    assert!(
        matches!(&events[birth + 1], HostEvent::Progress { item: None }),
        "the empty seat rides the reload's birth: {events:?}"
    );
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'deploy' cleared: the interpreter was reloaded".to_owned()],
        "{events:?}"
    );

    // The reloaded script's handler opens onto a fresh seat.
    emit(&host, "go");
    let events = events_until_quiet(&host);
    assert_eq!(progress_items(&events).len(), 1, "{events:?}");
}

#[test]
fn a_hard_cap_teardown_clears_the_seat_the_same_way() {
    let dir = TempDir::new("progress-hard-cap");
    script(
        &dir,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.on('runaway', function()\n\
                   d.progress.open('deploy', {{ total = 10 }})\n\
                   while true do end\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "runaway");
    // The phase's last line ends the wait: the quiet-window drain
    // cannot bridge the silence between the two bounds.
    let first = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("ran past the hard cap")),
        LONG_WAIT,
    );
    assert!(
        first
            .iter()
            .any(|event| matches!(event, HostEvent::Progress { item: Some(_) })),
        "the item stood in the dying generation: {first:?}"
    );
    let rest = events_until_quiet(&host);
    assert!(
        matches!(rest.first(), Some(HostEvent::StylesReset)),
        "the teardown's birth marker leads: {rest:?}"
    );
    assert!(
        matches!(rest.get(1), Some(HostEvent::Progress { item: None })),
        "the empty seat rides the teardown's birth: {rest:?}"
    );
    let mut events = first;
    events.extend(rest);
    assert_eq!(
        progress_lines(&events),
        [
            "dropterm: plugins: progress 'deploy' opened".to_owned(),
            "dropterm: plugins: progress 'deploy' cleared: the interpreter was reloaded".to_owned()
        ],
        "{events:?}"
    );
}

// --- the owner's walk fixture, run headlessly (progress-slot spec, PG5) ---

/// The walk plugin of Checkpoint PG-C, the files the chunk's
/// handoff shows: a manifest declaring two commands, and a script
/// whose `deploy` handler runs the docs' `open` and three
/// `advance` calls (three of ten), whose `sync` handler opens an
/// item with no title and no total, and whose `slot-event` handler
/// prints its cancel line and finishes the item, the docs'
/// example's own shape.
const PROGRESS_WALK_MANIFEST: &str = r#"{
  "name": "Progress walk",
  "commands": [
    { "id": "deploy", "description": "Open a cancellable job at 30%" },
    { "id": "sync", "description": "Open an untitled, unmeasured job" }
  ]
}
"#;

const PROGRESS_WALK_SCRIPT: &str = r"local dropterm = require('dropterm')

dropterm.command('deploy', 'Open a cancellable job at 30%', function()
  dropterm.progress.open('deploy', { title = 'Deploying', total = 10, cancellable = true })
  dropterm.progress.advance('deploy')
  dropterm.progress.advance('deploy')
  dropterm.progress.advance('deploy')
  print('deploy opened at 30%')
end)

dropterm.command('sync', 'Open an untitled, unmeasured job', function()
  dropterm.progress.open('sync')
  print('sync opened')
end)

dropterm.on('slot-event', function(p)
  if p.kind == 'cancel' and p.element_id == 'deploy' then
    -- the user clicked the chip: stop the work, then finish it
    print('cancel', p.element_id)
    dropterm.progress.finish('deploy')
  end
end)
";

/// Write the walk plugin under `plugins/`, the dir-per-plugin
/// layout.
fn progress_walk_plugin(plugins: &Path) {
    let dir = plugins.join("progress-walk");
    fs::create_dir_all(&dir).expect("create the plugin dir");
    fs::write(
        dir.join(plugins_manifest::MANIFEST_FILE_NAME),
        PROGRESS_WALK_MANIFEST,
    )
    .expect("write the manifest");
    fs::write(dir.join(SCRIPT_FILE_NAME), PROGRESS_WALK_SCRIPT).expect("write the script");
}

/// The walk of Checkpoint PG-C, headlessly. The `deploy` press
/// stands the chip at 30% (`Deploying 30%`), the click's cancel
/// reaches the handler once and the chip leaves; the `sync` press
/// stands `sync …`, and a reload clears it with one line naming
/// it. The key's own row (key off, no chip, the open line still
/// logged) is the shell's drain pin's.
#[test]
fn the_walk_fixture_shows_30_percent_cancels_once_and_clears_on_reload() {
    let scratch = TempDir::new("progress-walk-fixture");
    let plugins = scratch.join("plugins");
    progress_walk_plugin(&plugins);
    let at = |done: u32| {
        Some(ProgressItem {
            done,
            ..deploy_item()
        })
    };

    let host = LuaHost::new(&plugins);
    run(&host, "deploy");
    let events = events_until_quiet(&host);
    // The lazy activation's load pays a birth first: its empty
    // report leads the handler's.
    let items: Vec<_> = progress_items(&events)
        .into_iter()
        .skip_while(Option::is_none)
        .collect();
    assert_eq!(
        items,
        [at(0), at(1), at(2), at(3)],
        "the docs' open and three advances of one: {events:?}"
    );
    assert_eq!(
        items
            .last()
            .and_then(|item| item.as_ref())
            .map(ProgressItem::display),
        Some("Deploying 30%".to_owned()),
        "the chip the first row reads"
    );
    assert!(
        log_lines(&events)
            .iter()
            .any(|line| line.contains("deploy opened at 30%")),
        "{events:?}"
    );

    // The click: the band's own four-key cancel rides the bus.
    host.send(HostCommand::Emit {
        event: crate::core::slots::SLOT_EVENT.to_owned(),
        payload: serde_json::json!({
            "surface": "band",
            "slot": "progress",
            "element_id": "deploy",
            "kind": "cancel",
        }),
    });
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["cancel\tdeploy".to_owned()],
        "the handler prints its cancel line once: {events:?}"
    );
    assert_eq!(progress_items(&events), [None], "and the chip leaves");

    // The second command: an item with no title and no total,
    // then the reload that clears it.
    run(&host, "sync");
    let events = events_until_quiet(&host);
    assert_eq!(
        progress_items(&events),
        [Some(ProgressItem {
            id: "sync".to_owned(),
            title: "sync".to_owned(),
            total: None,
            cancellable: false,
            ..deploy_item()
        })],
        "no title, no total: the chip reads `sync …`"
    );
    host.send(HostCommand::Reload);
    let events = events_until_quiet(&host);
    assert_eq!(progress_items(&events), [None]);
    assert_eq!(
        progress_lines(&events),
        ["dropterm: plugins: progress 'sync' cleared: the interpreter was reloaded".to_owned()],
        "{events:?}"
    );
}

// --- the clipboard verbs: `read` and `write` over the transport
// seam (clipboard-verb spec, CB1 and CB2) ---

/// The clipboard transport's test double: every write it
/// received, as the text and the `primary` flag, every read, as
/// the flag it asked for, and the one answer each kind gives. The
/// shell that runs the suite can sit in a live compositor
/// session, where the real transport would replace or read the
/// owner's clipboard, so an admitted shape runs over nothing but
/// this.
struct ClipboardRecorder {
    calls: RefCell<Vec<(String, bool)>>,
    answer: Result<(), ClipboardRefusal>,
    reads: RefCell<Vec<bool>>,
    read_answer: Result<Option<String>, ClipboardRefusal>,
}

impl ClipboardRecorder {
    /// A recorder that answers every write with `answer`.
    fn answering(answer: Result<(), ClipboardRefusal>) -> Self {
        Self {
            calls: RefCell::default(),
            answer,
            reads: RefCell::default(),
            read_answer: Ok(None),
        }
    }

    /// A recorder that answers every read with `answer`.
    fn reading(read_answer: Result<Option<String>, ClipboardRefusal>) -> Self {
        Self {
            calls: RefCell::default(),
            answer: Ok(()),
            reads: RefCell::default(),
            read_answer,
        }
    }
}

impl ClipboardTransport for ClipboardRecorder {
    fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal> {
        self.calls.borrow_mut().push((text.to_owned(), primary));
        self.answer.clone()
    }

    fn read(&self, primary: bool) -> Result<Option<String>, ClipboardRefusal> {
        self.reads.borrow_mut().push(primary);
        self.read_answer.clone()
    }
}

/// A bare interpreter whose `require('dropterm')` carries the
/// clipboard table alone, over `recorder`, with `print` reaching
/// the returned channel as the host's does. No host thread stands
/// behind it: a call and its line land before the chunk returns.
fn clipboard_lua(recorder: Rc<dyn ClipboardTransport>) -> (Lua, Receiver<HostEvent>) {
    let lua = Lua::new();
    let (tx, rx) = mpsc::channel();
    let module = lua.create_table().expect("create the module table");
    let clipboard = install_clipboard(&lua, &tx, recorder).expect("install the clipboard table");
    module
        .set("clipboard", clipboard)
        .expect("set the clipboard table");
    let loaded: Table = lua
        .load("return package.loaded")
        .eval()
        .expect("package.loaded is a table");
    loaded.set("dropterm", module).expect("preload the module");
    install_print(&lua, &tx).expect("install print");
    (lua, rx)
}

/// Run `chunk` over `transport`: every line the chunk made the
/// port log or print, in order and without the host's prefix. A
/// raise ends the chunk and fails here, so a line the chunk
/// prints after a call shows it ran on past that call.
fn clipboard_lines(transport: Rc<dyn ClipboardTransport>, chunk: &str) -> Vec<String> {
    let (lua, lines) = clipboard_lua(transport);
    lua.load(chunk).exec().expect("the chunk runs to its end");
    lines
        .try_iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(bare(&line).to_owned()),
            _ => None,
        })
        .collect()
}

/// Run `chunk` over a recorder that answers `answer` to every
/// write: the lines, then the recorder's calls.
fn clipboard_chunk(
    answer: Result<(), ClipboardRefusal>,
    chunk: &str,
) -> (Vec<String>, Vec<(String, bool)>) {
    let recorder = Rc::new(ClipboardRecorder::answering(answer));
    let transport: Rc<dyn ClipboardTransport> = recorder.clone();
    (
        clipboard_lines(transport, chunk),
        recorder.calls.borrow().clone(),
    )
}

/// Run `chunk` over a recorder that answers `answer` to every
/// read: the lines, then the `primary` flag each read asked for.
fn clipboard_read_chunk(
    answer: Result<Option<String>, ClipboardRefusal>,
    chunk: &str,
) -> (Vec<String>, Vec<bool>) {
    let recorder = Rc::new(ClipboardRecorder::reading(answer));
    let transport: Rc<dyn ClipboardTransport> = recorder.clone();
    (
        clipboard_lines(transport, chunk),
        recorder.reads.borrow().clone(),
    )
}

#[test]
fn clipboard_write_hands_the_transport_its_text_and_flag_and_answers_true() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 print('regular', d.clipboard.write('abc'))\n\
                 print('primary', d.clipboard.write('x', {{ primary = true }}))\n\
                 print('explicit off', d.clipboard.write('y', {{ primary = false }}))"
        ),
    );
    assert_eq!(
        calls,
        [
            ("abc".to_owned(), false),
            ("x".to_owned(), true),
            ("y".to_owned(), false),
        ],
        "each write hands the transport its text and the flag its options pick"
    );
    assert_eq!(
        lines,
        ["regular\ttrue", "primary\ttrue", "explicit off\ttrue"],
        "a landed write answers true and logs nothing: {lines:?}"
    );
}

#[test]
fn the_empty_clipboard_write_is_a_write_of_the_empty_string() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!("{PORT}\nprint('empty', d.clipboard.write(''))"),
    );
    assert_eq!(calls, [(String::new(), false)]);
    assert_eq!(lines, ["empty\ttrue"], "{lines:?}");
}

#[test]
fn a_wrong_clipboard_write_text_costs_one_line_false_and_no_transport_call() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 print('none', d.clipboard.write())\n\
                 print('nil', d.clipboard.write(nil))\n\
                 print('integer', d.clipboard.write(7))\n\
                 print('table', d.clipboard.write({{}}))\n\
                 print('boolean', d.clipboard.write(true))\n\
                 print('function', d.clipboard.write(print))\n\
                 print('bytes', d.clipboard.write('\\xff'))\n\
                 print('after', 'ran on')"
        ),
    );
    let rejected = "clipboard write rejected: the text";
    assert_eq!(
        lines,
        [
            format!("{rejected} is of type nil, not string"),
            "none\tfalse".to_owned(),
            format!("{rejected} is of type nil, not string"),
            "nil\tfalse".to_owned(),
            format!("{rejected} is of type integer, not string"),
            "integer\tfalse".to_owned(),
            format!("{rejected} is of type table, not string"),
            "table\tfalse".to_owned(),
            format!("{rejected} is of type boolean, not string"),
            "boolean\tfalse".to_owned(),
            format!("{rejected} is of type function, not string"),
            "function\tfalse".to_owned(),
            format!("{rejected} is not UTF-8 text"),
            "bytes\tfalse".to_owned(),
            "after\tran on".to_owned(),
        ],
        "one line per wrong shape, then the chunk's own next line: {lines:?}"
    );
    assert!(
        calls.is_empty(),
        "no wrong shape reaches the transport: {calls:?}"
    );
}

#[test]
fn a_wrong_clipboard_write_options_table_costs_one_line_false_and_no_transport_call() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 print('string options', d.clipboard.write('x', 'regular'))\n\
                 print('boolean options', d.clipboard.write('x', true))\n\
                 print('integer key', d.clipboard.write('x', {{ [1] = 'y' }}))\n\
                 print('unknown option', d.clipboard.write('x', {{ regular = true }}))\n\
                 print('string primary', d.clipboard.write('x', {{ primary = 'yes' }}))\n\
                 print('integer primary', d.clipboard.write('x', {{ primary = 1 }}))\n\
                 print('table primary', d.clipboard.write('x', {{ primary = {{}} }}))\n\
                 print('after', 'ran on')"
        ),
    );
    let rejected = "clipboard write rejected: ";
    assert_eq!(
        lines,
        [
            format!("{rejected}the options are a string, not a table"),
            "string options\tfalse".to_owned(),
            format!("{rejected}the options are a boolean, not a table"),
            "boolean options\tfalse".to_owned(),
            format!("{rejected}an option key is of type integer, not string"),
            "integer key\tfalse".to_owned(),
            format!("{rejected}unknown option 'regular' (primary)"),
            "unknown option\tfalse".to_owned(),
            format!("{rejected}primary is of type string, not boolean"),
            "string primary\tfalse".to_owned(),
            format!("{rejected}primary is of type integer, not boolean"),
            "integer primary\tfalse".to_owned(),
            format!("{rejected}primary is of type table, not boolean"),
            "table primary\tfalse".to_owned(),
            "after\tran on".to_owned(),
        ],
        "one line per bad options table, then the chunk's own next line: {lines:?}"
    );
    assert!(
        calls.is_empty(),
        "no bad options table reaches the transport: {calls:?}"
    );
}

#[test]
fn a_clipboard_write_at_the_cap_reaches_the_transport_and_one_byte_more_is_refused() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 local at = string.rep('a', {CLIPBOARD_CAP})\n\
                 print('at', d.clipboard.write(at))\n\
                 print('over', d.clipboard.write(at .. 'a'))"
        ),
    );
    assert_eq!(
        calls,
        [("a".repeat(CLIPBOARD_CAP), false)],
        "the write at the cap reaches the transport whole; the one past it never does"
    );
    assert_eq!(
        lines,
        [
            "at\ttrue",
            "clipboard write refused: 1048577 bytes is over the 1048576-byte clipboard cap",
            "over\tfalse",
        ],
        "{lines:?}"
    );
}

#[test]
fn a_clipboard_write_the_transport_refuses_answers_false_at_one_failed_line() {
    let (lines, calls) = clipboard_chunk(
        Err(ClipboardRefusal::Unavailable(
            "The compositor does not support primary selection".to_owned(),
        )),
        &format!(
            "{PORT}\n\
                 print('after', d.clipboard.write('x', {{ primary = true }}))"
        ),
    );
    assert_eq!(calls, [("x".to_owned(), true)]);
    assert_eq!(
        lines,
        [
            "clipboard write failed: The compositor does not support primary selection",
            "after\tfalse",
        ],
        "{lines:?}"
    );
}

#[test]
fn clipboard_read_asks_the_transport_for_its_clipboard_and_returns_its_text() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(Some("hello".to_owned())),
        &format!(
            "{PORT}\n\
                 local text = d.clipboard.read()\n\
                 print('bare', text, type(text), #text)\n\
                 print('empty options', d.clipboard.read({{}}))\n\
                 print('nil options', d.clipboard.read(nil))\n\
                 print('primary', d.clipboard.read({{ primary = true }}))"
        ),
    );
    assert_eq!(
        reads,
        [false, false, false, true],
        "each read asks for the clipboard its options pick"
    );
    assert_eq!(
        lines,
        [
            "bare\thello\tstring\t5",
            "empty options\thello",
            "nil options\thello",
            "primary\thello",
        ],
        "the text comes back as a Lua string, and a good read logs nothing: {lines:?}"
    );
}

#[test]
fn a_clipboard_read_of_no_text_answers_nil() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(None),
        &format!(
            "{PORT}\n\
                 print('none', d.clipboard.read(), type(d.clipboard.read()))"
        ),
    );
    assert_eq!(reads, [false, false]);
    assert_eq!(lines, ["none\tnil\tnil"], "{lines:?}");
}

#[test]
fn an_empty_clipboard_offer_reads_as_the_empty_string_not_nil() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(Some(String::new())),
        &format!(
            "{PORT}\n\
                 local text = d.clipboard.read()\n\
                 print('empty', text, type(text), #text)"
        ),
    );
    assert_eq!(reads, [false]);
    assert_eq!(lines, ["empty\t\tstring\t0"], "{lines:?}");
}

#[test]
fn a_wrong_clipboard_read_options_table_costs_one_line_nil_and_no_transport_call() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(Some("hello".to_owned())),
        &format!(
            "{PORT}\n\
                 print('string', d.clipboard.read('regular'))\n\
                 print('boolean', d.clipboard.read(true))\n\
                 print('integer', d.clipboard.read(7))\n\
                 print('integer key', d.clipboard.read({{ [1] = 'y' }}))\n\
                 print('unknown option', d.clipboard.read({{ regular = true }}))\n\
                 print('string primary', d.clipboard.read({{ primary = 'yes' }}))\n\
                 print('integer primary', d.clipboard.read({{ primary = 1 }}))\n\
                 print('table primary', d.clipboard.read({{ primary = {{}} }}))\n\
                 print('after', 'ran on')"
        ),
    );
    let rejected = "clipboard read rejected: ";
    assert_eq!(
        lines,
        [
            format!("{rejected}the options are a string, not a table"),
            "string\tnil".to_owned(),
            format!("{rejected}the options are a boolean, not a table"),
            "boolean\tnil".to_owned(),
            format!("{rejected}the options are a integer, not a table"),
            "integer\tnil".to_owned(),
            format!("{rejected}an option key is of type integer, not string"),
            "integer key\tnil".to_owned(),
            format!("{rejected}unknown option 'regular' (primary)"),
            "unknown option\tnil".to_owned(),
            format!("{rejected}primary is of type string, not boolean"),
            "string primary\tnil".to_owned(),
            format!("{rejected}primary is of type integer, not boolean"),
            "integer primary\tnil".to_owned(),
            format!("{rejected}primary is of type table, not boolean"),
            "table primary\tnil".to_owned(),
            "after\tran on".to_owned(),
        ],
        "one line per bad options table, then the chunk's own next line: {lines:?}"
    );
    assert!(
        reads.is_empty(),
        "no bad options table reaches the transport: {reads:?}"
    );
}

#[test]
fn a_clipboard_read_the_transport_refuses_answers_nil_at_its_one_line() {
    for (answer, line) in [
        (
            Err(ClipboardRefusal::OfferOverCap),
            "clipboard read refused: the offer is over the 1048576-byte clipboard cap",
        ),
        (
            Err(ClipboardRefusal::NotUtf8),
            "clipboard read failed: the offer is not UTF-8 text",
        ),
        (
            Err(ClipboardRefusal::Unavailable(
                "The compositor does not support primary selection".to_owned(),
            )),
            "clipboard read failed: The compositor does not support primary selection",
        ),
    ] {
        let (lines, reads) = clipboard_read_chunk(
            answer,
            &format!(
                "{PORT}\n\
                     print('after', d.clipboard.read({{ primary = true }}))"
            ),
        );
        assert_eq!(reads, [true], "{line}");
        assert_eq!(lines, [line.to_owned(), "after\tnil".to_owned()], "{line}");
    }
}

/// The docs' Clipboard example, lifted from docs/docs/plugin-state.md: the
/// first fenced Lua block of its Clipboard section, so the pin runs
/// what the docs teach and not a copy that could drift.
fn docs_clipboard_example() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## Clipboard\n")
        .expect("the docs carry the Clipboard section");
    let (_, block) = rest
        .split_once("```lua\n")
        .expect("the section opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

/// A `command` stand-in for a bare interpreter: it runs the
/// handler at once, where the host's registers it for a later run.
const COMMAND_STUB: &str = "local dropterm = require('dropterm')\ndropterm.command = function(_, _, handler) handler() end";

#[test]
fn the_docs_clipboard_example_runs_as_written() {
    let recorder = Rc::new(ClipboardRecorder::reading(Ok(Some("hello".to_owned()))));
    let transport: Rc<dyn ClipboardTransport> = recorder.clone();
    let lines = clipboard_lines(
        transport,
        &format!("{COMMAND_STUB}\n{}", docs_clipboard_example()),
    );
    assert_eq!(
        *recorder.reads.borrow(),
        [false, true],
        "the example reads the clipboard, then the primary selection"
    );
    assert_eq!(
        *recorder.calls.borrow(),
        [("HELLO".to_owned(), false), ("chosen".to_owned(), true)],
        "the example writes the upper-cased text, then its choice to the primary selection"
    );
    assert!(
        lines.is_empty(),
        "the example's good calls log nothing: {lines:?}"
    );
}

/// Through the real host the port's table carries `clipboard`,
/// and the table its two verbs. The pin calls no verb: the live
/// transport stands behind it, in a session that may be the
/// owner's own.
#[test]
fn the_port_carries_the_clipboard_table_and_its_two_verbs() {
    let dir = TempDir::new("clipboard-port");
    script(
        &dir,
        "keys.lua",
        &format!(
            "{PORT}\n\
                 local keys = {{}}\n\
                 for key in pairs(d) do keys[#keys + 1] = key end\n\
                 table.sort(keys)\n\
                 print('port', table.concat(keys, ' '))\n\
                 local verbs = {{}}\n\
                 for key in pairs(d.clipboard) do verbs[#verbs + 1] = key end\n\
                 table.sort(verbs)\n\
                 print('clipboard', table.concat(verbs, ' '))"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
            prints(&lines),
            [
                "port\tclipboard command dialog emit hide on open_url output panel_view panels progress run send_text state status_segment styles tab_chips tab_rows tab_title tabs".to_owned(),
                "clipboard\tread write".to_owned(),
            ],
            "every shipped entry and `clipboard`, and no other; the table's two verbs: {events:?}"
        );
}

// --- the clipboard change: the permitted audience
// (clipboard-signal, CS2) ---

/// A permitted plugin's manifest (clipboard-signal spec): it
/// declares `clipboard-watch` and loads at host start, since an
/// event never activates a lazy plugin.
const WATCHER_MANIFEST: &str =
    r#"{ "permissions": ["clipboard-watch"], "activation": ["on_startup"] }"#;

/// The two plugins of the audience pins: `clip` asks, with
/// `clip_handler` as its `clipboard-change` handler, and `quiet`
/// does not; both load at start and both answer `ping`.
fn watcher_and_quiet(dir: &TempDir, clip_handler: &str) {
    manifest(dir, "clip", WATCHER_MANIFEST);
    script(
        dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('ping', function() print('ping', 'clip') end)\n\
                 {clip_handler}"
        ),
    );
    manifest(dir, "quiet", r#"{ "activation": ["on_startup"] }"#);
    script(
        dir,
        "quiet.lua",
        &format!(
            "{PORT}\n\
                 d.on('clipboard-change', function(p) print('quiet saw', #p.text) end)\n\
                 d.on('ping', function() print('ping', 'quiet') end)"
        ),
    );
}

/// Send one clipboard change, as the watch will (clipboard-signal
/// spec): the event's text riding the command.
fn change(host: &LuaHost, text: &str) {
    host.send(HostCommand::ClipboardChange {
        text: text.to_owned(),
    });
}

#[test]
fn clipboard_change_reaches_the_permitted_plugin() {
    let dir = TempDir::new("clipboard-change");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "hello");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert!(
        lines.iter().any(|line| line.contains("loaded clip")),
        "the permitted plugin is loaded: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded quiet")),
        "the plain plugin is loaded too: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the permitted plugin's handler alone prints, once: {lines:?}"
    );
    // The neighbor proof: both plugins answer a bus event, so the
    // plain one's silence above is the audience's doing.
    emit(&host, "ping");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["ping\tclip".to_owned(), "ping\tquiet".to_owned()],
        "both answer the bus: {lines:?}"
    );
}

#[test]
fn the_clipboard_change_payload_is_exactly_the_text_key() {
    let dir = TempDir::new("clipboard-change-payload");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p, ctx)\n\
             local keys = {}\n\
             for key in pairs(p) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             print('payload', table.concat(keys, ' '), #p.text, p.text == 'line\\n', type(ctx), \
             ctx.settings ~= nil, ctx.tab)\n\
             end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "line\n");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["payload\ttext\t5\ttrue\ttable\ttrue\tnil".to_owned()],
        "one key; the text verbatim, its newline included; the settings ctx second, with no tab: {lines:?}"
    );
}

#[test]
fn a_raising_clipboard_change_handler_costs_one_line_and_its_sibling_runs() {
    let dir = TempDir::new("clipboard-change-raise");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function() error('kaboom') end)\n\
             d.on('clipboard-change', function(p) print('sibling saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "hello");
    let events = events_until_quiet(&host);
    let raises: Vec<String> = log_lines(&events)
        .into_iter()
        .filter(|line| line.contains("raised:"))
        .cloned()
        .collect();
    assert_eq!(raises.len(), 1, "exactly one raise line: {events:?}");
    assert!(
        raises[0].starts_with("dropterm: plugins: a handler for 'clipboard-change' raised: "),
        "the frame names the event: {}",
        raises[0]
    );
    assert!(raises[0].contains("kaboom"), "{}", raises[0]);
    // The raise line carries the traceback's tabs, so the sibling's
    // print is counted by its whole text rather than through
    // `prints`.
    let siblings = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(bare(line)),
            _ => None,
        })
        .filter(|line| *line == "sibling saw\t5")
        .count();
    assert_eq!(
        siblings, 1,
        "the sibling handler in the same plugin runs: {events:?}"
    );
}

#[test]
fn send_text_in_a_clipboard_change_handler_drops() {
    let dir = TempDir::new("clipboard-change-send-text");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) d.send_text(p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    change(&host, "typed by a plugin");
    let events = events_until_quiet(&host);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::SendText { .. })),
        "an event nobody typed cannot type into a pane: {events:?}"
    );
    let drops = log_lines(&events)
        .into_iter()
        .filter(|line| *line == "dropterm: plugins: send_text dropped: no ctx tab on this dispatch")
        .count();
    assert_eq!(drops, 1, "the standing line, once: {events:?}");
}

#[test]
fn an_ownerless_handler_never_hears_a_clipboard_change() {
    let dir = TempDir::new("clipboard-change-ownerless");
    manifest(&dir, "clip", WATCHER_MANIFEST);
    script(
        &dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('arm', function()\n\
                 d.on('clipboard-change', function() print('ownerless', 'saw') end)\n\
                 end)\n\
                 d.on('clipboard-change', function(p) print('clip saw', #p.text) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // A handler registered from inside a handler carries no owner.
    emit(&host, "arm");
    let _ = logs_until_quiet(&host);
    change(&host, "hello");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the load-time handler hears it; the ownerless one is in no plugin list: {lines:?}"
    );
    // The ownerless handler stands, and hears the bus: a scripted
    // emit of the name is an ordinary bus emit.
    host.send(HostCommand::Emit {
        event: "clipboard-change".to_owned(),
        payload: serde_json::json!({ "text": "bus" }),
    });
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["clip saw\t3".to_owned(), "ownerless\tsaw".to_owned()],
        "on the bus both run, in registration order: {lines:?}"
    );
}

#[test]
fn a_clipboard_change_in_a_reload_burst_is_served_after_the_reload() {
    let dir = TempDir::new("clipboard-change-reload");
    manifest(&dir, "clip", WATCHER_MANIFEST);
    script(
        &dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('clipboard-change', function() print('generation one') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    script(
        &dir,
        "clip.lua",
        &format!(
            "{PORT}\n\
                 d.on('clipboard-change', function() print('generation two') end)"
        ),
    );
    // The change lands right behind a reload: held through it, and
    // served once on the generation it builds.
    host.send(HostCommand::Reload);
    change(&host, "hello");
    let mut lines = logs_until(&host, |line| bare(line) == "generation two", LONG_WAIT);
    lines.extend(logs_until_quiet(&host));
    let generations: Vec<&str> = lines
        .iter()
        .filter_map(|line| bare(line).strip_prefix("generation "))
        .collect();
    assert_eq!(
        generations,
        ["two"],
        "held across the reload, served once on the reloaded generation: {lines:?}"
    );
}

#[test]
fn a_clipboard_change_as_the_first_command_spawns_the_host() {
    let dir = TempDir::new("clipboard-change-first");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    assert!(!host.spawned(), "nothing spawned before a command");
    change(&host, "hello");
    assert!(host.spawned(), "the first command materialized the host");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the lazy load ran, and the change reached the permitted plugin: {lines:?}"
    );
}

// --- the clipboard watch, end to end over a fake (clipboard-signal, CS3) ---

#[test]
fn a_clipboard_change_over_a_fake_watch_reaches_the_permitted_plugin() {
    let dir = TempDir::new("clipboard-watch-change");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let fake = FakeWatch::new();
    let mut host = LuaHost::new(&dir.0);
    host.watch_clipboard(fake.sessions());
    assert!(!host.spawned(), "arming spawns nothing");
    host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
    // The change is the channel's first command.
    fake.feed(FakeStep::Text(b"hello".to_vec()));
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("clip saw")),
        LONG_WAIT,
    );
    assert!(
        host.spawned(),
        "the change as the first command spawned the host"
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert!(
        lines.iter().any(|line| line.contains("loaded clip")),
        "the permitted plugin is loaded: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("loaded quiet")),
        "the plain plugin is loaded too: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["clip saw\t5".to_owned()],
        "the step's text reaches the permitted plugin's handler, once: {lines:?}"
    );
}

#[test]
fn an_unarmed_host_ignores_the_clipboard_permitted_set() {
    let dir = TempDir::new("clipboard-watch-unarmed");
    watcher_and_quiet(
        &dir,
        "d.on('clipboard-change', function(p) print('clip saw', #p.text) end)",
    );
    let host = LuaHost::new(&dir.0);
    host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
    host.clipboard_watch_permitted(&BTreeSet::new());
    assert!(!host.spawned(), "nothing starts and nothing spawns");
    assert!(
        matches!(
            host.events.recv_timeout(Duration::from_millis(50)),
            Err(RecvTimeoutError::Timeout)
        ),
        "and no event lands"
    );
}

// --- the docs pins of the clipboard change (clipboard-signal, CS5) ---

/// The spec's example handler, verbatim (the Objective's; from CS5
/// on docs/docs/plugin-state.md's "Clipboard change" carries the same text).
const CLIPBOARD_CHANGE_EXAMPLE: &str = "local dropterm = require('dropterm')

dropterm.on('clipboard-change', function(p)
  print('copied', #p.text) -- { text }: what the clipboard holds now
end)";

/// The docs' Clipboard change example, lifted from
/// docs/docs/plugin-state.md: the first fenced Lua block of its section.
fn docs_clipboard_change_example() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## Clipboard change\n")
        .expect("the docs carry the Clipboard change section");
    let (_, block) = rest
        .split_once("```lua\n")
        .expect("the section opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

/// The docs' Permissions example manifest, lifted from
/// docs/docs/plugin-manifest.md: the first fenced JSON block of its
/// subsection.
fn docs_permissions_manifest() -> &'static str {
    let docs = include_str!("../../../../docs/docs/plugin-manifest.md");
    let (_, rest) = docs
        .split_once("\n### Permissions\n")
        .expect("the docs carry the Permissions subsection");
    let (_, block) = rest
        .split_once("```json\n")
        .expect("the subsection opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

#[test]
fn the_docs_carry_the_clipboard_change_example_verbatim() {
    assert_eq!(
        docs_clipboard_change_example(),
        CLIPBOARD_CHANGE_EXAMPLE,
        "docs/docs/plugin-state.md's Clipboard change example must carry the spec's Lua verbatim"
    );
}

/// The docs' example as a plugin author copies it: the Permissions
/// example's manifest with the Clipboard change example's script,
/// and one copy over a fake watch.
#[test]
fn the_docs_clipboard_change_example_runs_as_written() {
    let dir = TempDir::new("docs-clipboard-change");
    manifest(&dir, "clip", docs_permissions_manifest());
    script(&dir, "clip.lua", docs_clipboard_change_example());
    let fake = FakeWatch::new();
    let mut host = LuaHost::new(&dir.0);
    host.watch_clipboard(fake.sessions());
    host.clipboard_watch_permitted(&BTreeSet::from(["clip".to_owned()]));
    fake.feed(FakeStep::Text(b"hello".to_vec()));
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("copied")),
        LONG_WAIT,
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["copied\t5".to_owned()],
        "a fake step of hello prints copied with 5: {lines:?}"
    );
}
// --- the link-open chain (link-hooks Task 3) ---

/// Send one link ask under `token`: a tagged link for `url`,
/// clicked on `tab`. The shape every chain test asks with.
fn ask_link(host: &LuaHost, token: u64, tab: u32, url: &str) {
    host.send(HostCommand::LinkOpen {
        token,
        tab,
        link: LinkAsk {
            hit: LinkHit {
                kind: LinkKind::Tagged,
                url: url.to_owned(),
                text: url.to_owned(),
                path: None,
                line: None,
                col: None,
            },
            via: LinkVia::Click,
        },
    });
}

/// The whole round an ask draws out of the host: wait for the one
/// reply the token names (a slow trip sleeps wall-clock time, so
/// the reply is waited on, never assumed), then drain to the
/// silence, and hand the log lines back for the handler-behavior
/// asserts. One stream per round: the lines and the reply read
/// from the same collected events.
fn link_round(host: &LuaHost, token: u64) -> (LinkAnswer, bool, Vec<String>) {
    let mut events = events_until(
        host,
        |event| matches!(event, HostEvent::LinkAnswer { token: t, .. } if *t == token),
        LONG_WAIT,
    );
    events.extend(events_until_quiet(host));
    let (answer, stale) = events
        .iter()
        .find_map(|event| match event {
            HostEvent::LinkAnswer {
                token: t,
                answer,
                stale,
            } if *t == token => Some((answer.clone(), *stale)),
            _ => None,
        })
        .expect("the chain replies exactly once");
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    (answer, stale, lines)
}

#[test]
fn the_first_claimed_answer_stops_the_chain() {
    // Three handlers, each printing its own word: only the first's
    // word prints, and the reply is its claim. The handlers behind
    // a decision never run.
    let dir = TempDir::new("link-chain-claim");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a saw', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b saw', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "c.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) print('c saw', p.url) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 1, 4, "https://example.org");
    let (answer, stale, lines) = link_round(&host, 1);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert!(!stale, "a swift chain replies fresh");
    assert_eq!(
        prints(&lines),
        ["a saw\thttps://example.org".to_owned()],
        "the first handler ran, and nobody behind it: {lines:?}"
    );
}

#[test]
fn a_warn_wins_over_a_later_claimed() {
    // The first handler refuses with the text, the second would
    // claim: the reply is the warn, and the claimer never ran.
    let dir = TempDir::new("link-chain-warn");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a refuses', p.url)\n\
                   return {{ warn = 'no' }}\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b claims', p.url)\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 2, 4, "dropterm://dropterm.quit");
    let (answer, _stale, lines) = link_round(&host, 2);
    assert_eq!(answer, LinkAnswer::Warn("no".to_owned()));
    assert_eq!(
        prints(&lines),
        ["a refuses\tdropterm://dropterm.quit".to_owned()],
        "the warner ran alone: {lines:?}"
    );
}

#[test]
fn every_handler_passing_replies_pass_once() {
    // Two handlers that return nothing: both run, the reply is
    // Pass, and exactly one reply is sent for the one ask.
    let dir = TempDir::new("link-chain-pass");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) print('a passed', p.url) end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) return nil end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 3, 4, "mailto:a@b.c");
    let (answer, stale, lines) = link_round(&host, 3);
    assert_eq!(answer, LinkAnswer::Pass);
    assert!(!stale, "a pass costs no wait");
    assert_eq!(
        prints(&lines),
        ["a passed\tmailto:a@b.c".to_owned()],
        "every passing handler ran: {lines:?}"
    );
    // No second reply follows the quiet.
    assert!(
        !events_until_quiet(&host)
            .iter()
            .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
        "the chain replies once"
    );
}

#[test]
fn a_bad_answer_shape_costs_one_line_and_passes() {
    // A string answer, and a table carrying a key the chain does
    // not know: each costs one line, and each ask still replies
    // Pass once.
    let dir = TempDir::new("link-chain-bad");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) return 'yes' end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 4, 4, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 4);
    assert_eq!(answer, LinkAnswer::Pass);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("answered a shape"))
            .count(),
        1,
        "a non-table answer costs exactly one line: {lines:?}"
    );
    // The unknown-key table: another one-liner, another pass. The
    // decided shapes stay legal on the same handler.
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   if p.url == 'second' then return {{ nope = 1 }} end\n\
                   return {{ handled = false }}\n\
                 end)"
        ),
    );
    ask_link(&host, 5, 4, "second");
    let (answer, _stale, lines) = link_round(&host, 5);
    assert_eq!(answer, LinkAnswer::Pass);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("answered a shape"))
            .count(),
        1,
        "an unknown key costs exactly one line: {lines:?}"
    );
}

#[test]
fn a_raising_handler_passes_and_costs_one_line() {
    // The raise is `dispatch`'s rule: one line, the chain passes
    // over it, and the next handler's claim still wins.
    let dir = TempDir::new("link-chain-raise");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) error('kaboom') end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) return {{ handled = true }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 6, 4, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 6);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("raised:") && line.contains("kaboom"))
            .count(),
        1,
        "the raise costs exactly one line: {lines:?}"
    );
}

#[test]
fn a_scoped_tab_asks_only_its_allowed_plugins() {
    // Tab 7 is scoped to `a`: its claim wins and `b` never runs.
    // Tab 8 stays on the bus: `b`'s warn wins there. The ask's own
    // tab is the scope key, the rule every per-tab dispatch
    // follows.
    let dir = TempDir::new("link-chain-scope");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('a on', p.tab)\n\
                   if p.tab == 7 then return {{ handled = true }} end\n\
                 end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('b on', p.tab)\n\
                   return {{ warn = 'b only' }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    ask_link(&host, 7, 7, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 7);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert_eq!(
        prints(&lines),
        ["a on\t7".to_owned()],
        "the scoped tab asks a alone: {lines:?}"
    );
    ask_link(&host, 8, 8, "https://example.org");
    let (answer, _stale, lines) = link_round(&host, 8);
    assert_eq!(answer, LinkAnswer::Warn("b only".to_owned()));
    assert_eq!(
        prints(&lines),
        ["a on\t8".to_owned(), "b on\t8".to_owned()],
        "the unscoped tab asks both, in registration order: {lines:?}"
    );
}

#[test]
fn a_chain_nobody_claims_replies_pass_at_once() {
    // Three handlers that all pass on a tagged link, one claiming
    // only on a path: the tagged ask runs them all and replies
    // Pass — no decided answer, no wait. The reply is fresh.
    let dir = TempDir::new("link-chain-nobody");
    for name in ["a.lua", "b.lua", "c.lua"] {
        script(
            &dir,
            name,
            &format!(
                "{PORT}\n\
                     d.on('link-open', function(p)\n\
                       if p.kind == 'path' then return {{ handled = true }} end\n\
                     end)"
            ),
        );
    }
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 9, 4, "https://example.org");
    let (answer, stale, _lines) = link_round(&host, 9);
    assert_eq!(answer, LinkAnswer::Pass);
    assert!(!stale, "a chain nobody claims waits out no bound");
}

#[test]
fn a_link_ask_wakes_a_dormant_host() {
    // An empty plugins dir, a host that has never run: the ask is
    // the first command, and its reply still lands. Criterion 10's
    // wake half; the embedded half is Task 8's.
    let dir = TempDir::new("link-chain-wake");
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 10, 4, "https://example.org");
    let (answer, _stale, _lines) = link_round(&host, 10);
    assert_eq!(answer, LinkAnswer::Pass);
}

#[test]
fn an_answer_past_the_soft_bound_is_marked_stale() {
    // One handler spinning past the soft bound and then claiming:
    // the reply still lands once, marked stale.
    let dir = TempDir::new("link-chain-stale");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   io.popen('sleep 0.2'):close()\n\
                   local i = 0\n\
                   while i < 200000 do i = i + 1 end\n\
                   return {{ handled = true }}\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    ask_link(&host, 11, 4, "https://example.org");
    let (answer, stale, lines) = link_round(&host, 11);
    assert_eq!(answer, LinkAnswer::Claimed);
    assert!(stale, "a trip past the soft bound replies stale");
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("going stale"))
            .count(),
        1,
        "the stale line fires once: {lines:?}"
    );
}

#[test]
fn a_scripted_emit_of_link_open_stays_an_ordinary_bus_emit() {
    // The chain's name is not a reserved emit word: a script
    // emitting it dispatches over the bus and never draws a
    // LinkAnswer.
    let dir = TempDir::new("link-chain-emit");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p) print('bus', p.where) end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.emit('link-open', {{ where = 'here' }})"
        ),
    );
    let host = LuaHost::new(&dir.0);
    // One unrelated emit wakes the host, whose first load runs
    // both scripts in dir order: a registers, b emits.
    emit(&host, "unrelated");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["bus\there".to_owned()],
        "the scripted emit dispatches over the bus: {lines:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
        "a scripted emit of the chain's name answers nothing"
    );
}

// --- the embedded core-links plugin (link-hooks Task 8) ---

/// One embedded round: wait for the token's reply, drain to the
/// silence, hand back the events for the emits the handler made.
/// [`link_round`]'s events-and-answer shape: the round reads from
/// one collected stream.
fn embedded_round(host: &LuaHost, token: u64) -> (Vec<HostEvent>, LinkAnswer, bool) {
    let mut events = events_until(
        host,
        |event| matches!(event, HostEvent::LinkAnswer { token: t, .. } if *t == token),
        LONG_WAIT,
    );
    events.extend(events_until_quiet(host));
    let (answer, stale) = events
        .iter()
        .find_map(|event| match event {
            HostEvent::LinkAnswer {
                token: t,
                answer,
                stale,
            } if *t == token => Some((answer.clone(), *stale)),
            _ => None,
        })
        .expect("the chain replies exactly once");
    (events, answer, stale)
}

#[test]
fn the_embedded_plugin_answers_after_every_user_plugin() {
    // A user handler that passes everything: the chain's user
    // pass decides nothing, and the embedded `core-links` answers
    // from the last seat — the open leaves, the chain claims.
    // The user handler's word prints first, the two-pass order's
    // own trace.
    let dir = TempDir::new("core-links-last");
    script(
        &dir,
        "mine.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-open', function(p)\n\
                   print('mine passed', p.url)\n\
                 end)"
        ),
    );
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/last-seat");
    let (events, answer, stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Claimed,
        "the embedded plugin took the link the user passed over"
    );
    assert!(!stale, "the embedded answer rides inside the bound");
    assert_eq!(
        open_urls(&events),
        [("https://example.org/last-seat".to_owned(), true)],
        "the embedded floor's open, hide set"
    );
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["mine passed\thttps://example.org/last-seat".to_owned()],
        "the user handler ran before the embedded answer: the two-pass order"
    );
}

#[test]
fn a_web_link_yields_open_url_then_a_claim() {
    let dir = TempDir::new("core-links-web");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/page");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Claimed,
        "the floor claims what it opens"
    );
    assert_eq!(
        open_urls(&events),
        [("https://example.org/page".to_owned(), true)],
        "one open, hide set"
    );
    let open_pos = events
        .iter()
        .position(|event| matches!(event, HostEvent::OpenUrl { .. }))
        .expect("the open");
    let reply_pos = events
        .iter()
        .position(|event| matches!(event, HostEvent::LinkAnswer { token: 1, .. }))
        .expect("the reply");
    assert!(
        open_pos < reply_pos,
        "the open leaves before the chain's claim: {events:?}"
    );
}

#[test]
fn a_foreign_file_link_yields_the_warn() {
    let dir = TempDir::new("core-links-file");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "file://bigbox/share/report.pdf");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Warn("That file is on another machine".to_owned()),
        "the foreign host's file is refused with the spec's text"
    );
    assert!(
        open_urls(&events).is_empty(),
        "nothing opens for a foreign file: {events:?}"
    );
}

#[test]
fn a_foreign_namespace_yields_a_pass() {
    let dir = TempDir::new("core-links-foreign");
    let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
    // A web ask first proves the embedded plugin is loaded and
    // answering: the pass below is its `another namespace` branch,
    // never an empty registry's.
    ask_link(&host, 1, 2, "https://example.org/proof");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(answer, LinkAnswer::Claimed, "the floor stands loaded");
    assert_eq!(open_urls(&events).len(), 1, "and it opens");
    ask_link(&host, 2, 2, "dropterm://other.greet");
    let (events, answer, _stale) = embedded_round(&host, 2);
    assert_eq!(
        answer,
        LinkAnswer::Pass,
        "another namespace's owner answers: the floor passes"
    );
    assert!(
        open_urls(&events).is_empty() && row_runs(&events).is_empty(),
        "the pass emits nothing: {events:?}"
    );
}

#[test]
fn a_link_ask_loads_the_embedded_plugin_in_a_session_with_no_plugins_dir() {
    // The plugins dir does not exist at all: the ask loads the
    // embedded plugin and gets its answer anyway (criterion 10's
    // embedded half).
    let missing = std::env::temp_dir().join(format!(
        "dropterm-no-plugins-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock stands")
            .as_nanos()
    ));
    let host = LuaHost::with_embedded(missing, plugins_manifest::core_plugins());
    ask_link(&host, 1, 2, "https://example.org/boot");
    let (events, answer, _stale) = embedded_round(&host, 1);
    assert_eq!(
        answer,
        LinkAnswer::Claimed,
        "the embedded plugin loaded and claimed"
    );
    assert_eq!(
        open_urls(&events),
        [("https://example.org/boot".to_owned(), true)],
        "its open left with the ask's address"
    );
}

// --- the link-hover forward (link-hooks Task 4) ---

/// A link-watch declarer's manifest: the permission plus the
/// startup load, since an event never activates a lazy plugin.
const LINK_WATCHER_MANIFEST: &str =
    r#"{ "permissions": ["link-watch"], "activation": ["on_startup"] }"#;

/// Send one hover: the tagged hit for `url` on `tab`, or the
/// leave when `url` is none.
fn hover(host: &LuaHost, tab: u32, url: Option<&str>) {
    host.send(HostCommand::LinkHover {
        tab,
        link: url.map(|url| LinkHit {
            kind: LinkKind::Tagged,
            url: url.to_owned(),
            text: url.to_owned(),
            path: None,
            line: None,
            col: None,
        }),
    });
}

#[test]
fn a_hover_reaches_a_link_watch_declarer_alone() {
    // The watcher declares and hears; the quiet plugin registers
    // for the same name and never does. The payload is the shared
    // shape with no via: hover has one origin.
    let dir = TempDir::new("link-hover-audience");
    manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
    script(
        &dir,
        "watcher.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p, ctx)\n\
                   print('hover saw', p.tab, p.url, p.kind, p.via == nil, type(ctx))\n\
                 end)"
        ),
    );
    manifest(&dir, "quiet", r#"{ "activation": ["on_startup"] }"#);
    script(
        &dir,
        "quiet.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p) print('quiet saw', p.url) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    hover(&host, 5, Some("https://example.org"));
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("hover saw")),
        LONG_WAIT,
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["hover saw\t5\thttps://example.org\ttagged\ttrue\ttable".to_owned()],
        "the declarer's handler alone, the shared shape minus via: {lines:?}"
    );
}

#[test]
fn a_hover_leave_is_the_tab_alone() {
    // The leave's payload is one key: the tab.
    let dir = TempDir::new("link-hover-leave");
    manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
    script(
        &dir,
        "watcher.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p)\n\
                   local keys = {{}}\n\
                   for key in pairs(p) do keys[#keys + 1] = key end\n\
                   table.sort(keys)\n\
                   print('leave', table.concat(keys, ' '), p.tab)\n\
                 end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    hover(&host, 7, None);
    let events = events_until(
        &host,
        |event| matches!(event, HostEvent::Log(line) if line.contains("leave")),
        LONG_WAIT,
    );
    let mut lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["leave\ttab\t7".to_owned()],
        "the leave carries the tab alone: {lines:?}"
    );
}

#[test]
fn a_hover_handlers_return_is_dropped() {
    // Watch-only: whatever the handler answers, nothing comes
    // back — no LinkAnswer ever leaves the host for a hover.
    let dir = TempDir::new("link-hover-dropped");
    manifest(&dir, "watcher", LINK_WATCHER_MANIFEST);
    script(
        &dir,
        "watcher.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p) return {{ handled = true }} end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    hover(&host, 5, Some("https://example.org"));
    let events = events_until_quiet(&host);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, HostEvent::LinkAnswer { .. })),
        "a hover's returns are dropped: {events:?}"
    );
}

#[test]
fn a_scripted_emit_of_link_hover_stays_an_ordinary_bus_emit() {
    // The hover's name is not a reserved emit word either: a
    // script emitting it dispatches over the bus.
    let dir = TempDir::new("link-hover-emit");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.on('link-hover', function(p) print('bus', p.where) end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.emit('link-hover', {{ where = 'here' }})"),
    );
    let host = LuaHost::new(&dir.0);
    // One unrelated emit wakes the host, whose first load runs
    // both scripts in dir order: a registers, b emits.
    emit(&host, "unrelated");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["bus\there".to_owned()],
        "the scripted emit dispatches over the bus: {lines:?}"
    );
}

// --- the core rules and their proof (link-open Task 3) ---

/// The parity pin, alone in a module so the chunk's `just test
/// default_rule` reaches it beside the rule's own pins in `links`.
mod default_rule {
    use super::*;
    use crate::core::links::{DefaultAction, default_rule};

    /// What the embedded plugin did with one link, read in the
    /// rule's own vocabulary: a claim over its open or its row
    /// run, the warn's text — and a pass, which is the plugin
    /// leaving the link to the Rust floor, so the floor's answer
    /// stands in for it.
    fn plugin_answer(events: &[HostEvent], answer: &LinkAnswer, hit: &LinkHit) -> DefaultAction {
        match answer {
            LinkAnswer::Claimed => {
                let opens = open_urls(events);
                let runs = row_runs(events);
                assert!(
                    opens.is_empty() || runs.is_empty(),
                    "one claim, one act: {events:?}"
                );
                if let [(url, true)] = opens.as_slice() {
                    DefaultAction::Open(url.clone())
                } else if let [(_, name, args)] = runs.as_slice() {
                    DefaultAction::RunRow {
                        name: name.clone(),
                        args: args.clone(),
                    }
                } else {
                    panic!("a claim with no act: {events:?}");
                }
            }
            LinkAnswer::Warn(text) => DefaultAction::Verdict(text.clone()),
            LinkAnswer::Pass => {
                assert!(
                    open_urls(events).is_empty() && row_runs(events).is_empty(),
                    "the pass emits nothing: {events:?}"
                );
                default_rule(hit)
            }
        }
    }

    #[test]
    fn the_core_plugin_and_the_default_rule_agree_on_every_branch() {
        // The embedded `core-links` plugin and the Rust floor
        // answer the same five links the same way, so the two
        // cannot drift: a later module that adds an address shape
        // extends both, and this pin keeps them equal.
        let dir = TempDir::new("core-links-parity");
        let host = LuaHost::with_embedded(dir.0.clone(), plugins_manifest::core_plugins());
        let links = [
            ("https://example.org/page", "a web link"),
            ("dropterm://dropterm.quit", "a dropterm. action"),
            ("dropterm://other.greet", "a foreign namespace"),
            ("dropterm://", "a malformed dropterm:// address"),
            (
                "file://bigbox/share/report.pdf",
                "a foreign file:// address",
            ),
        ];
        for (token, (url, what)) in (1..).zip(links) {
            let hit = LinkHit {
                kind: LinkKind::Tagged,
                url: url.to_owned(),
                text: url.to_owned(),
                path: None,
                line: None,
                col: None,
            };
            ask_link(&host, token, 2, url);
            let (events, answer, stale) = embedded_round(&host, token);
            assert!(!stale, "{what}: the answer rides inside the bound");
            assert_eq!(
                plugin_answer(&events, &answer, &hit),
                default_rule(&hit),
                "{what}: {url}"
            );
        }
    }
}
