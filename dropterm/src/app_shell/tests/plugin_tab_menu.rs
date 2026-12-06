use super::*;
// --- plugin rows on a tab's own menu (plugin-tab-menu, PTM-3) ---

/// A plugins dir with one plugin, `ops`, loaded at startup: it
/// declares the command `pin-this`, puts it on a tab's menu, and the
/// handler writes the ctx it ran with to a channel: its keys sorted,
/// then the tab.
fn tab_menu_plugins(tag: &str) -> std::path::PathBuf {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let ops = root.join("ops");
    std::fs::create_dir_all(&ops).expect("the plugin dir");
    std::fs::write(
        ops.join("plugin.json"),
        r#"{ "activation": ["on_startup"], "commands": [
                { "id": "pin-this", "description": "Pin or unpin" }
            ], "tab-menu": [
                { "label": "Pin or unpin", "command": "pin-this" }
            ] }"#,
    )
    .expect("the manifest");
    std::fs::write(
        ops.join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.command('pin-this', 'Pin or unpin', function(p)\n\
             local names = {}\n\
             for key in pairs(p) do names[#names + 1] = key end\n\
             table.sort(names)\n\
             d.output('ctx'):line(table.concat(names, ',') .. '|' .. tostring(p.tab))\n\
             end)\n\
             d.output('zz-sentinel')",
    )
    .expect("the script");
    keep_scratch(dir);
    root
}

/// A pick on a plugin's tab-menu row (plugin-tab-menu spec) runs
/// the command on the tab the menu opened on, the inactive one, and
/// activates nothing: the handler's ctx is `settings` and `tab`, the
/// clicked tab's id, and the active tab stands.
#[gpui::test]
fn a_tab_menu_pick_runs_its_command_on_the_clicked_tab_and_activates_it_not(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let root = tab_menu_plugins("tab-menu-pick");
    let shell = shell_over_plugins(root, cx);
    let cx = cx.add_empty_window();
    // Two tab records: the menu opens on the first, and the second
    // is the active tab, since a spawn activates the tab it adds.
    let (clicked, active) = cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            (shell.tabs.spawn(false), shell.tabs.spawn(false))
        })
    });
    cx.update(|_window, cx| wake_host(cx, &shell));
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the host is up and the plugin loaded"
    );
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.tab_menu_pick(
                clicked,
                tab_bar::TabMenuPick::Command("pin-this".to_owned()),
                window,
                cx,
            );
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
            Some(vec![format!("settings,tab|{}", clicked.0)]),
            "the handler ran on the clicked tab with a chord run's ctx"
        );
        assert_eq!(
            shell.tabs.active_id(),
            Some(active),
            "the pick activates nothing"
        );
    });
}

/// Each tab's plugin rows are its own: the shell composes them under
/// that tab's plugin scope, so a tab whose profile leaves the
/// declaring plugin out has none (plugin-tab-menu spec).
#[gpui::test]
fn each_tab_s_plugin_rows_compose_under_that_tab_s_own_scope(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tab-menu-rows");
    let ops = dir.0.join("plugins").join("ops");
    std::fs::create_dir_all(&ops).expect("the plugin dir");
    std::fs::write(
        ops.join("plugin.json"),
        r#"{ "commands": [
                { "id": "pin-this", "description": "Pin" }
            ], "tab-menu": [
                { "label": "Pin or unpin", "command": "pin-this" }
            ] }"#,
    )
    .expect("the manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    // Three tabs: the first under a profile that lets only `ops`
    // reach its tabs, the second plain, the third under one that
    // lets only `nvim`.
    let ids = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![
                plugin_profile("ssh", "ssh web-prod", &["ops"]),
                plugin_profile("web", "htop", &["nvim"]),
            ];
            [Some("ssh"), None, Some("web")].map(|profile| {
                let id = shell.tabs.spawn(false);
                shell
                    .tabs
                    .note_spawn_facts(id, profile.map(str::to_owned), false);
                id
            })
        })
    });
    let rows = cx.update(|cx| shell.read(cx).tab_plugin_rows());
    let row = || {
        vec![dropterm::core::context_menu::PluginTabMenuRow {
            plugin: "ops".to_owned(),
            row: dropterm::core::plugins_manifest::DeclaredTabMenuRow {
                label: "Pin or unpin".to_owned(),
                command: "pin-this".to_owned(),
            },
        }]
    };
    assert_eq!(
        rows.get(&ids[0]),
        Some(&row()),
        "the `ssh` profile lists `ops`"
    );
    assert_eq!(
        rows.get(&ids[1]),
        Some(&row()),
        "a plain tab reaches every plugin"
    );
    assert_eq!(
        rows.get(&ids[2]),
        None,
        "the `web` profile leaves `ops` out, so its tab shows no row"
    );
}

#[gpui::test]
fn the_drain_gives_a_channel_one_seat_however_often_the_script_reaches_for_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.output('build')\n\
                 d.output('build')\n\
                 d.output('deploy')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the sentinel's open lands once the load ran"
    );
    cx.update(|cx| {
            let shell = shell.read(cx);
            assert_eq!(
                output_seats(shell),
                vec![
                    ("toolkit".to_owned(), "build".to_owned()),
                    ("toolkit".to_owned(), "deploy".to_owned()),
                    ("toolkit".to_owned(), OUTPUT_SENTINEL.to_owned())
                ],
                "one seat per channel the script reached for, in creation order"
            );
            assert!(
                !shell.config.panel_rail_enabled,
                "the rail's gate stands off by default: the seats are the host's whatever the rail shows"
            );
        });
}

/// The open's one log line rides the first creation only.
#[gpui::test]
fn an_open_costs_its_creation_line_only_on_the_first_creation(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("output-open-lines");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            // The gate stands on: the lines an open costs here are
            // the creation's alone — the gate-off notice has its
            // own pin.
            shell.config.panel_rail_enabled = true;
            assert_eq!(
                shell.open_output_channel("toolkit", "build", None),
                vec!["dropterm: plugins: output channel 'build' opened by 'toolkit'".to_owned()],
                "the first open says so"
            );
            assert!(
                shell
                    .open_output_channel("toolkit", "build", None)
                    .is_empty(),
                "a standing seat costs no second line"
            );
            assert_eq!(
                shell.open_output_channel("toolkit", "deploy", None).len(),
                1,
                "another channel is another creation"
            );
        });
    });
}

/// Lines and clears cross the drain into the store, under the
/// identities fixed at the open — the docs' first example, a
/// second handle, a number, and a cleared channel that writes on.
#[gpui::test]
fn lines_and_clears_reach_the_channel_store_through_the_drain(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "local build = d.output('build')\n\
                 build:line('compile started')\n\
                 build:line('compile done in 12.4s')\n\
                 d.output('build'):line('via a second handle')\n\
                 local deploy = d.output('deploy')\n\
                 deploy:line(42)\n\
                 deploy:clear()\n\
                 deploy:line('after the clear')\n\
                 local cleared = d.output('cleared')\n\
                 cleared:line('goes away')\n\
                 cleared:clear()\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the sentinel's open lands once the load ran"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_seats(shell),
            vec![
                ("toolkit".to_owned(), "build".to_owned()),
                ("toolkit".to_owned(), "deploy".to_owned()),
                ("toolkit".to_owned(), "cleared".to_owned()),
                ("toolkit".to_owned(), OUTPUT_SENTINEL.to_owned())
            ],
            "one seat per channel, however many handles reached for it"
        );
        assert_eq!(
            output_lines(shell, "toolkit", "build"),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned(),
                "via a second handle".to_owned()
            ]),
            "a second handle writes into the same channel"
        );
        assert_eq!(
            output_lines(shell, "toolkit", "deploy"),
            Some(vec!["after the clear".to_owned()]),
            "the clear emptied the channel — the 42 is gone — and the seat took a line again"
        );
        assert_eq!(
            output_lines(shell, "toolkit", "cleared"),
            Some(Vec::new()),
            "clear empties; the seat stands"
        );
        assert!(
            !shell.config.panel_rail_enabled,
            "the rail's gate stands off: the lines accumulate host-side anyway"
        );
    });
}
