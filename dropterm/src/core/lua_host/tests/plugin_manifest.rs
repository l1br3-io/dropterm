use super::*;
// --- the activation machine (plugin-manifest PM2) ---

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
