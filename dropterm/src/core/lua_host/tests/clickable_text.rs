use super::*;
// --- the three calls (clickable-text spec, link-hooks Task 5) ---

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
