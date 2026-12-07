use super::*;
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
            link_args: false,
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
            link_args: false,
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
