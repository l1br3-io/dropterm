use super::*;
// --- the per-tab plugin scope (plugin-audience) ---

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
