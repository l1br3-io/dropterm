use super::*;
// --- the sources list's arrival rules (tab-chips-compose; SC 8) ---

/// A second `dropterm.tab_chips` source beside the fixture's, the
/// plugin `extra`: it sets one key, the badge, on every tab, and
/// keeps the fixture's counters. Later in registration order, its
/// badge stands over the fixture's on a tab both decorate.
const EXTRA_SOURCE: &str = "local d = require('dropterm')\n\
     d.output('loads'):line('loaded')\n\
     d.tab_chips(function(tabs)\n\
       d.output('asks'):line('extra ' .. #tabs)\n\
       local out = {}\n\
       for _, tab in ipairs(tabs) do\n\
         out[tab.id] = { badge = 'extra' }\n\
       end\n\
       return out\n\
     end)";

/// A script that registers nothing and says it loaded: the shape a
/// plugin takes once it left the seat.
const NO_SOURCE: &str = "local d = require('dropterm')\nd.output('loads'):line('no source')";

/// Write one plugin's script under a plugins dir, its directory
/// made where it is new.
fn write_plugin(plugins: &std::path::Path, plugin: &str, script: &str) {
    let dir = plugins.join(plugin);
    std::fs::create_dir_all(&dir).expect("plugin dir");
    std::fs::write(dir.join("plugin.lua"), script).expect("fixture script");
}

/// Ask the host for a reload: the generation is rebuilt from disk.
fn reload_plugins(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
        });
    });
}

/// One plugin channel's lines as the store holds them, none when no
/// such channel stands.
fn channel_lines(shell: &Shell, plugin: &str, name: &str) -> Vec<String> {
    output_lines(shell, plugin, name).unwrap_or_default()
}

/// The chips fixture's decoration: what its source sets on a `ssh `
/// tab.
fn remote_decoration() -> dropterm::core::tabs::TabDecoration {
    dropterm::core::tabs::TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    }
}

/// A few drain-and-sync cycles past a settle: an ask the report
/// armed is answered and its `asks` line lands, and a stray ask
/// would land too.
fn let_asks_land(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
    for _ in 0..10 {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A reload that registers the same source again is no arrival
/// (tab-chips-compose): the report names the same list, nobody is
/// asked, and the standing decorations stay.
#[gpui::test]
fn a_reload_into_the_same_tab_chips_sources_is_no_arrival(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let asks = |shell: &Shell| channel_lines(shell, "chips", "asks");
    let loads = |shell: &Shell| channel_lines(shell, "chips", "loads").len();
    assert_eq!(
        cx.update(|cx| asks(shell.read(cx))),
        ["chips 3"],
        "the arrival asked the whole list once"
    );
    // The same script again: the generation is rebuilt and the
    // source registered afresh, under the same name.
    reload_plugins(cx, &shell);
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| loads(shell.read(cx)) >= 2),
        "the reload loads the script again",
    );
    let_asks_land(cx, &shell);
    assert_eq!(
        cx.update(|cx| asks(shell.read(cx))),
        ["chips 3"],
        "an identical list asks nobody: the arrival is spent"
    );
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(remote_decoration()))),
            "the standing decoration stays across the reload"
        );
    }
}

/// A source that joins arms one whole-list re-ask (tab-chips-compose):
/// the report names a different list, every source is asked once
/// over every tab, and the answers merge. The joiner is later in
/// registration order, so its badge stands over the fixture's on a
/// tab both decorate, and a tab only it decorates wears its key.
#[gpui::test]
fn a_joined_tab_chips_source_arms_one_whole_list_re_ask(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    write_plugin(&dir.0.join("plugins"), "extra", EXTRA_SOURCE);
    reload_plugins(cx, &shell);
    let extra_loads = |shell: &Shell| channel_lines(shell, "extra", "loads").len();
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| extra_loads(shell.read(cx)) >= 1),
        "the reload loads the joined source",
    );
    let_asks_land(cx, &shell);
    cx.update(|cx| {
        let store = shell.read(cx);
        assert_eq!(
            channel_lines(store, "chips", "asks"),
            ["chips 3", "chips 3"],
            "the standing source is asked once more, over the whole list"
        );
        assert_eq!(
            channel_lines(store, "extra", "asks"),
            ["extra 3"],
            "and the joined source once, over the whole list: no second round follows"
        );
    });
    let merged = dropterm::core::tabs::TabDecoration {
        badge: Some("extra".to_owned()),
        ..remote_decoration()
    };
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(merged.clone()))),
            "a tab both decorate wears the merged answer, the joiner's badge standing"
        );
    }
    assert_eq!(
        tab_state(cx, &shell, plain),
        Some((
            "Terminal 1".to_owned(),
            Some(dropterm::core::tabs::TabDecoration {
                badge: Some("extra".to_owned()),
                class: None,
                tip: None,
            }),
        )),
        "a tab only the joiner decorates wears its key alone"
    );
}

/// A source that left withdraws its keys (tab-chips-compose): the
/// report names a different list again, the whole list is asked once
/// more, and the round's reply replaces every tab's decoration. On a
/// tab both decorated the fixture's keys stand alone again, and a
/// tab only the departed source decorated clears.
#[gpui::test]
fn a_departed_tab_chips_source_withdraws_its_keys(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let plugins = dir.0.join("plugins");
    write_plugin(&plugins, "extra", EXTRA_SOURCE);
    reload_plugins(cx, &shell);
    let extra_loads = |shell: &Shell| channel_lines(shell, "extra", "loads").len();
    settle_tab_asks(
        cx,
        &shell,
        || {
            cx.update(|cx| extra_loads(shell.read(cx)) >= 1)
                && tab_state(cx, &shell, plain).is_some_and(|(_, decoration)| decoration.is_some())
        },
        "the joined source is asked, and its badge lands on the plain tab",
    );
    // The edit drops its registration whole.
    write_plugin(&plugins, "extra", NO_SOURCE);
    reload_plugins(cx, &shell);
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| extra_loads(shell.read(cx)) >= 2),
        "the reload loads the edited script",
    );
    settle_tab_asks(
        cx,
        &shell,
        || tab_state(cx, &shell, plain).is_some_and(|(_, decoration)| decoration.is_none()),
        "the round's reply clears the departed source's key",
    );
    let_asks_land(cx, &shell);
    cx.update(|cx| {
        let store = shell.read(cx);
        assert_eq!(
            channel_lines(store, "chips", "asks"),
            ["chips 3", "chips 3", "chips 3"],
            "each changed list asked the standing source once more, over the whole list"
        );
        assert_eq!(
            channel_lines(store, "extra", "asks"),
            ["extra 3"],
            "and the departed source never again"
        );
    });
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(remote_decoration()))),
            "a tab both decorated wears the fixture's keys alone again"
        );
    }
    assert_eq!(
        tab_state(cx, &shell, plain),
        Some(("Terminal 1".to_owned(), None)),
        "a tab only the departed source decorated clears"
    );
}

/// A list that shrinks to empty clears nothing (tab-chips-compose),
/// the rule that held for one source leaving: the report closes the
/// asking gate, and the standing decorations stay painted.
#[gpui::test]
fn a_tab_chips_list_shrinking_to_empty_clears_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, dir, [_plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    write_plugin(&dir.0.join("plugins"), "chips", NO_SOURCE);
    reload_plugins(cx, &shell);
    let loads = |shell: &Shell| channel_lines(shell, "chips", "loads").len();
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| loads(shell.read(cx)) >= 2),
        "the reload loads the edited script",
    );
    let_asks_land(cx, &shell);
    assert_eq!(
        cx.update(|cx| channel_lines(shell.read(cx), "chips", "asks")),
        ["chips 3"],
        "a closed gate asks nobody"
    );
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(remote_decoration()))),
            "the decoration stays painted after its source left"
        );
    }
}
