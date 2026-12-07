use super::*;
// --- plugin rows in the terminal's menu (context-menu-rows, CM4) ---

use dropterm::core::context_menu::{Item, MenuEntry, MenuSite, Row};

/// A plugins dir with one plugin, `ops`, loaded at startup: it
/// declares the commands `upper` and `lower`, puts `upper` on the
/// menu always and `lower` on it with a selection, and each
/// handler writes the ctx it saw to a channel.
fn menu_plugins(tag: &str) -> std::path::PathBuf {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let ops = root.join("ops");
    std::fs::create_dir_all(&ops).expect("the plugin dir");
    std::fs::write(
        ops.join("plugin.json"),
        r#"{ "activation": ["on_startup"], "commands": [
                { "id": "upper", "description": "Upper case" },
                { "id": "lower", "description": "Lower case" }
            ], "menu": [
                { "label": "Upper case", "command": "upper" },
                { "label": "Lower case", "command": "lower", "when": "selection" }
            ] }"#,
    )
    .expect("the manifest");
    std::fs::write(
            ops.join("plugin.lua"),
            "local d = require('dropterm')\n\
             local function show(p)\n\
             d.output('ctx'):line(tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
             end\n\
             d.command('upper', 'Upper case', show)\n\
             d.command('lower', 'Lower case', show)\n\
             d.output('zz-sentinel')",
        )
        .expect("the script");
    keep_scratch(dir);
    root
}

/// The `(plugin, label)` of every plugin row in a composed menu.
fn menu_plugin_rows(menu: &[MenuEntry]) -> Vec<(String, String)> {
    menu.iter()
        .filter_map(|entry| match entry {
            MenuEntry::Plugin(row) => Some((row.plugin.clone(), row.row.label.clone())),
            MenuEntry::Host(_) => None,
        })
        .collect()
}

/// A site with a selection and nothing else.
fn selected_site() -> MenuSite {
    MenuSite {
        selection: Some("git status".to_owned()),
        ..MenuSite::default()
    }
}

/// A menu row's pick of `ops/upper` over a site with all three
/// values set.
fn upper_pick() -> crate::context_menu::Pick {
    crate::context_menu::Pick::Command(crate::context_menu::CommandPick {
        plugin: "ops".to_owned(),
        command: "upper".to_owned(),
        site: MenuSite {
            selection: Some("git status".to_owned()),
            word: Some("status".to_owned()),
            cwd: Some("/tmp/menu".to_owned()),
            link: None,
        },
    })
}

#[gpui::test]
fn the_menu_composes_from_the_live_scan_and_the_configured_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let root = menu_plugins("menu-compose");
    let shell = shell_over_plugins(root.clone(), cx);
    // The shell's own scan fills the live list the menu composes
    // from.
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    let compose = |cx: &mut gpui::TestAppContext, site: &MenuSite| {
        cx.update(|cx| shell.read(cx).menu_entries(site, None))
    };
    // Unset: every row whose `when` holds, around the host rows.
    let (menu, undeclared) = compose(cx, &MenuSite::default());
    assert!(undeclared.is_empty(), "{undeclared:?}");
    assert_eq!(
        menu_plugin_rows(&menu),
        [("ops".to_owned(), "Upper case".to_owned())]
    );
    assert!(
        matches!(menu.first(), Some(MenuEntry::Host(Row::Item(Item::NewTab)))),
        "the host rows lead: {menu:?}"
    );
    assert!(
        matches!(menu.last(), Some(MenuEntry::Host(Row::Item(Item::Quit)))),
        "Quit stays last: {menu:?}"
    );
    let settings = menu.len() - 2;
    assert!(
        matches!(menu[settings], MenuEntry::Host(Row::Item(Item::Settings))),
        "Settings stays just above Quit: {menu:?}"
    );
    let (menu, undeclared) = compose(cx, &selected_site());
    assert!(undeclared.is_empty(), "{undeclared:?}");
    assert_eq!(
        menu_plugin_rows(&menu),
        [
            ("ops".to_owned(), "Upper case".to_owned()),
            ("ops".to_owned(), "Lower case".to_owned())
        ]
    );
    // Set: the list's order, exactly.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.context_menu_rows = Some(vec![
                "ops/lower".to_owned(),
                "ops/upper".to_owned(),
                "ghost/x".to_owned(),
            ]);
        });
    });
    let (menu, undeclared) = compose(cx, &selected_site());
    assert_eq!(
        menu_plugin_rows(&menu),
        [
            ("ops".to_owned(), "Lower case".to_owned()),
            ("ops".to_owned(), "Upper case".to_owned())
        ]
    );
    assert_eq!(undeclared, ["ghost/x".to_owned()]);
    // A listed row whose `when` does not hold is absent, and its
    // address is not one "nothing declares".
    let (menu, undeclared) = compose(cx, &MenuSite::default());
    assert_eq!(
        menu_plugin_rows(&menu),
        [("ops".to_owned(), "Upper case".to_owned())]
    );
    assert_eq!(undeclared, ["ghost/x".to_owned()]);
    // A rescan over a manifest that stopped declaring a listed
    // address leaves the address in the second item.
    cx.update(|cx| {
        std::fs::write(
            root.join("ops").join("plugin.json"),
            r#"{ "activation": ["on_startup"], "commands": [
                    { "id": "upper", "description": "Upper case" }
                ], "menu": [ { "label": "Upper case", "command": "upper" } ] }"#,
        )
        .expect("the manifest without the lower row");
        shell.update(cx, Shell::rescan_manifests);
    });
    let (menu, undeclared) = compose(cx, &selected_site());
    assert_eq!(
        menu_plugin_rows(&menu),
        [("ops".to_owned(), "Upper case".to_owned())]
    );
    assert_eq!(undeclared, ["ops/lower".to_owned(), "ghost/x".to_owned()]);
}

#[gpui::test]
fn a_menu_row_pick_reaches_the_host_with_its_site(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let root = menu_plugins("menu-pick");
    let (shell, _signals, tab, cx) = shell_with_standing_panel(cx);
    // The one-tab shell over a live host, `shell_over_plugins`'
    // own: the dormant host the scaffold builds is swapped out.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(root);
        });
    });
    cx.update(|_window, cx| {
        wake_host(cx, &shell);
    });
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.context_menu_pick(upper_pick(), window, cx);
        });
    });
    let landed =
        |shell: &Shell| output_lines(shell, "ops", "ctx").is_some_and(|lines| lines.len() == 1);
    assert!(
        drain_until(cx, &shell, landed),
        "the pick's run lands one line on the live host"
    );
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_lines(shell, "ops", "ctx"),
            Some(vec![format!("{}|git status|status|/tmp/menu", tab.0)]),
            "the handler saw the pick's site beside the active tab"
        );
    });
}

#[gpui::test]
fn a_menu_row_pick_with_no_tab_is_dropped(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let root = menu_plugins("menu-pick-no-tab");
    let shell = shell_over_plugins(root, cx);
    let cx = cx.add_empty_window();
    cx.update(|_window, cx| {
        wake_host(cx, &shell);
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the host is up and the plugin loaded"
    );
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.context_menu_pick(upper_pick(), window, cx);
        });
    });
    // A bounded quiet window: nothing lands.
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        cx.update(|_window, cx| shell.update(cx, Shell::drain_lua_host));
        std::thread::sleep(Duration::from_millis(20));
    }
    cx.update(|_window, cx| {
        assert_eq!(
            output_lines(shell.read(cx), "ops", "ctx"),
            None,
            "a paneless session hands the pick to nobody"
        );
    });
}
