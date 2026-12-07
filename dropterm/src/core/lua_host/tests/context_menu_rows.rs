use super::*;
// --- the menu run's ctx (context-menu-rows, CM3) ---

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

// --- the site's link and the ctx (link-open Task 5) ---

/// The pin the chunk's `just test link_rows` reaches on the host's
/// side, alone in a module so the filter selects exactly it.
mod link_rows {
    use super::*;

    /// A site that carries a link adds nothing to a menu run's ctx:
    /// the site's three keys ride as before, and the link never does.
    #[test]
    fn a_menu_run_commands_ctx_still_has_exactly_its_three_keys() {
        let dir = TempDir::new("menu-run-ctx-link");
        script(&dir, "ctx.lua", &ctx_script());
        let host = LuaHost::new(&dir.0);
        let site = MenuSite {
            link: Some(crate::core::links::LinkHit {
                kind: crate::core::links::LinkKind::Tagged,
                url: "https://example.org/a".to_owned(),
                text: "https://example.org/a".to_owned(),
                path: None,
                line: None,
                col: None,
            }),
            ..full_site()
        };
        menu_press(&host, "show", 4, site);
        let lines = logs_until(&host, |line| line.contains("site 4|"), LONG_WAIT);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("ctx cwd,selection,settings,tab,word")),
            "the site's three keys ride and nothing of the link: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("site 4|git status|status|/home/jpt/src")),
            "each with the site's value: {lines:?}"
        );
    }
}
