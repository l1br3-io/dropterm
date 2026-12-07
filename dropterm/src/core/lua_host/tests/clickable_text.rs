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

// --- run's options table and the link-run dispatch (dropterm-scheme
// spec, criterion 6) ---
//
// The module is named for the chunk's filter (`just test
// run_link_command`), so the filter resolves through its name.

/// The `run` port's options table, and the `RunLinkCommand` dispatch
/// a `dropterm://` link makes.
mod run_link_command {
    use super::*;

    /// A plugin whose one command runs `call` from inside its handler,
    /// so the call has a dispatch to read its ctx tab from. Pressed as
    /// a chord on tab 7.
    fn run_from_handler(dir: &TempDir, call: &str) -> LuaHost {
        script(
            dir,
            "runner.lua",
            &format!(
                "{PORT}\n\
                 d.command('runner', 'Run it', function()\n\
                   {call}\n\
                   print('after the call')\n\
                 end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        host.send(HostCommand::RunCommand {
            name: "runner".to_owned(),
            tab: 7,
        });
        host
    }

    /// A plugin whose one command prints its ctx: the sorted key names,
    /// then the tab, the settings' type, two arguments' values, and the
    /// label. Registered with `link_args`, as a link's row is.
    fn ctx_host(dir: &TempDir) -> LuaHost {
        script(
            dir,
            "ctx.lua",
            &format!(
                "{PORT}\n\
                 local function show(p)\n\
                   local names = {{}}\n\
                   for key in pairs(p) do names[#names + 1] = key end\n\
                   table.sort(names)\n\
                   print('ctx ' .. table.concat(names, ','))\n\
                   print('tab ' .. tostring(p.tab) .. '|' .. type(p.settings) .. '|' .. tostring(p.args.env) .. '|' .. tostring(p.args.zone))\n\
                   print('label ' .. tostring(p.label and p.label.text) .. '|' .. tostring(p.label and p.label.color))\n\
                 end\n\
                 d.command('show', 'Show the ctx', show, {{ link_args = true }})"
            ),
        );
        LuaHost::new(&dir.0)
    }

    /// Send a link run of `name` on `tab` with `args`.
    fn link_run(host: &LuaHost, name: &str, tab: u32, args: &[(&str, &str)]) {
        host.send(HostCommand::RunLinkCommand {
            name: name.to_owned(),
            tab,
            args: args
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        });
    }

    #[test]
    fn run_takes_an_options_table_and_emits_run_row_carrying_the_args() {
        let dir = TempDir::new("run-args");
        let host = run_from_handler(&dir, "d.run('deploy', { args = { env = 'prod' } })");
        let mut events = events_until(
            &host,
            |event| matches!(event, HostEvent::RunRow { .. }),
            LONG_WAIT,
        );
        events.extend(events_until_quiet(&host));
        assert_eq!(
            row_runs(&events),
            [(
                7,
                "deploy".to_owned(),
                vec![("env".to_owned(), "prod".to_owned())]
            )],
            "the options table's args ride the row run, once and on the ctx tab: {events:?}"
        );
    }

    #[test]
    fn a_run_with_a_non_string_value_costs_one_line_and_emits_nothing() {
        let dir = TempDir::new("run-args-bad-value");
        let host = run_from_handler(&dir, "d.run('deploy', { args = { env = true } })");
        let mut events = events_until(
            &host,
            |event| matches!(event, HostEvent::Log(line) if line.contains("after the call")),
            LONG_WAIT,
        );
        events.extend(events_until_quiet(&host));
        assert!(
            row_runs(&events).is_empty(),
            "a non-string value keeps the call off the channel: {events:?}"
        );
        let refused: Vec<&str> = log_lines(&events)
            .into_iter()
            .map(|line| bare(line))
            .filter(|line| line.starts_with("run "))
            .collect();
        assert_eq!(
            refused,
            ["run rejected: the value of args.env is of type boolean, not string"],
            "the bad value costs exactly one line, naming it: {events:?}"
        );
    }

    #[test]
    fn an_unknown_options_key_costs_one_line_and_the_call_proceeds() {
        let dir = TempDir::new("run-args-unknown-key");
        let host = run_from_handler(
            &dir,
            "d.run('deploy', { colour = 'red', args = { env = 'prod' } })",
        );
        let mut events = events_until(
            &host,
            |event| matches!(event, HostEvent::RunRow { .. }),
            LONG_WAIT,
        );
        events.extend(events_until_quiet(&host));
        assert_eq!(
            row_runs(&events),
            [(
                7,
                "deploy".to_owned(),
                vec![("env".to_owned(), "prod".to_owned())]
            )],
            "the call proceeds, its args still read: {events:?}"
        );
        // The port's own lines about the call: the plugin is `runner`,
        // whose load lines begin with the same letters.
        let said: Vec<&str> = log_lines(&events)
            .into_iter()
            .map(|line| bare(line))
            .filter(|line| line.starts_with("run ") || line.starts_with("run:"))
            .collect();
        assert_eq!(
            said,
            ["run: unknown option 'colour' (args)"],
            "the unknown key costs exactly one line, naming it: {events:?}"
        );
    }

    #[test]
    fn a_run_link_command_hands_the_handler_tab_settings_and_args() {
        let dir = TempDir::new("link-run-ctx");
        let host = ctx_host(&dir);
        link_run(&host, "show", 7, &[("zone", "eu"), ("env", "prod")]);
        let lines = logs_until(&host, |line| line.contains("label "), LONG_WAIT);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ctx args,settings,tab")),
            "exactly the three keys: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("tab 7|table|prod|eu")),
            "the tab, the settings carry, and each argument's string: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("label nil|nil")),
            "a tab with no label carries no label: {lines:?}"
        );
    }

    #[test]
    fn a_scope_excluded_run_link_command_runs_nothing() {
        let dir = TempDir::new("scope-link-run");
        script(
            &dir,
            "a.lua",
            &format!(
                "{PORT}\nd.command('a-run', 'A', function(p) print('a', tostring(p.args.env)) end, {{ link_args = true }})"
            ),
        );
        script(
            &dir,
            "b.lua",
            &format!(
                "{PORT}\nd.command('b-run', 'B', function(p) print('b', tostring(p.args.env)) end, {{ link_args = true }})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        scope(&host, 7, &["a"]);
        link_run(&host, "b-run", 7, &[("env", "prod")]);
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
            lines.iter().any(|line| {
                bare(line) == "command 'b-run' dropped: b is outside tab 7's plugin scope"
            }),
            "the scope line, `RunCommand`'s own: {lines:?}"
        );
        // The control: the admitted plugin's link run carries its args.
        link_run(&host, "a-run", 7, &[("env", "prod")]);
        assert_eq!(
            prints(&logs_until_quiet(&host)),
            ["a\tprod".to_owned()],
            "the allowed plugin's link run reaches its handler"
        );
    }

    #[test]
    fn a_lazy_plugin_s_first_run_link_command_activates_and_re_serves_with_its_args() {
        let dir = TempDir::new("lazy-link-run");
        manifest(
            &dir,
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go" } ] }"#,
        );
        script(
            &dir,
            "lazy.lua",
            &format!(
                "{PORT}\nd.command('go', 'Go', function(p) print('lazy', tostring(p.args.env)) end, {{ link_args = true }})"
            ),
        );
        let host = LuaHost::new(&dir.0);
        link_run(&host, "go", 1, &[("env", "prod")]);
        let lines = logs_until_quiet(&host);
        assert!(
            lines
                .iter()
                .any(|line| bare(line) == "lazy: activating for command 'go'"),
            "the first link run activates the lazy declarer: {lines:?}"
        );
        assert_eq!(
            prints(&lines),
            ["lazy\tprod".to_owned()],
            "the held run is served on the fresh generation, its args whole: {lines:?}"
        );
    }

    /// Criterion 6's last clause: the nobody line is `run_command`'s
    /// own, so the arm hands an unknown name on instead of dropping it
    /// in silence.
    #[test]
    fn an_unknown_name_logs_dispatched_to_nobody_once() {
        let dir = TempDir::new("link-run-nobody");
        script(
            &dir,
            "cmd.lua",
            &format!(
                "{PORT}\nd.command('real', 'The live one', function() print('real', 'ran') end)"
            ),
        );
        let host = LuaHost::new(&dir.0);
        link_run(&host, "ghost", 1, &[("env", "prod")]);
        let mut lines = logs_until(&host, |line| line.contains("ghost"), LONG_WAIT);
        lines.extend(logs_until_quiet(&host));
        assert!(
            prints(&lines).is_empty(),
            "nobody runs for an unknown name: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| bare(line) == "command 'ghost' dispatched to nobody (not registered)")
                .count(),
            1,
            "the nobody line, once: {lines:?}"
        );
    }

    /// A link run landing right behind a reload is held through it and
    /// served once on the generation it builds, its args intact (the
    /// menu run's own pin's rule).
    #[test]
    fn a_link_run_riding_a_reload_burst_is_served_on_the_reloaded_generation() {
        let dir = TempDir::new("link-run-reload");
        let host = ctx_host(&dir);
        emit(&host, "wake");
        let _ = events_until_quiet(&host);
        host.send(HostCommand::Reload);
        link_run(&host, "show", 3, &[("env", "prod"), ("zone", "eu")]);
        emit(&host, "wake");
        let lines = logs_until_quiet(&host);
        let served = lines
            .iter()
            .filter(|line| line.contains("tab 3|table|prod|eu"))
            .count();
        assert_eq!(served, 1, "served once, args intact: {lines:?}");
    }

    /// The label rides every run kind (`the_label_mirror_carries_a_
    /// context_label_on_every_run`), a link run among them: the spec's
    /// `{ tab, settings, args }` is the house shorthand, which writes
    /// the chord run's ctx as `{ tab, settings }` beside a label.
    #[test]
    fn a_link_run_carries_the_ctx_tab_s_label_as_every_run_kind_does() {
        let dir = TempDir::new("link-run-label");
        let host = ctx_host(&dir);
        host.send(HostCommand::TabLabelsSync {
            labels: vec![(
                7,
                TabLabel {
                    text: "prod".to_owned(),
                    color: "red".to_owned(),
                },
            )],
        });
        let _ = events_until_quiet(&host);
        link_run(&host, "show", 7, &[]);
        let lines = logs_until(&host, |line| line.contains("label "), LONG_WAIT);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ctx args,label,settings,tab")),
            "the label beside the three keys: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("label prod|red")),
            "the ctx tab's own label, text and color: {lines:?}"
        );
    }
}
