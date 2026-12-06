use super::*;
// --- script commands (script-commands spec, task SC1) ---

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
