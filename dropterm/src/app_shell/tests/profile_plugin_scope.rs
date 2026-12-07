use super::*;
// --- a profile scopes its plugins: the scope map (profile-plugin-scope P2) ---

/// `["git"]` as a plugin set.
fn git_only() -> std::collections::BTreeSet<String> {
    ["git".to_owned()].into_iter().collect()
}

/// A paneless Shell over two profiles, `ssh` letting only `git`
/// reach its tabs and `top` every plugin, with three tabs: the
/// first under `ssh`, the second plain, the third under `top`.
fn shell_with_a_scoped_tab(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![
                plugin_profile("ssh", "ssh web-prod", &["git"]),
                plugin_profile("top", "htop", &[]),
            ];
            for profile in [Some("ssh"), None, Some("top")] {
                let id = shell.tabs.spawn(false);
                shell
                    .tabs
                    .note_spawn_facts(id, profile.map(str::to_owned), false);
            }
        });
    });
    shell
}

/// The map the shell last pushed to the host.
fn pushed_scopes(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> TabScopes {
    cx.update(|cx| shell.read(cx).tab_scopes_pushed.clone())
}

/// Whether anything has crossed to the host so far: `send` spawns
/// a dormant host, so a host still dormant received nothing.
fn host_still_dormant(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> bool {
    !cx.update(|cx| shell.read(cx).lua_host.spawned())
}

/// The scope map holds a tab only under a scoped profile: the
/// `ssh` tab stands with its plugin alone, and the plain tab and
/// the `top` tab (every plugin) stay out of it.
#[gpui::test]
fn the_scope_map_holds_only_scoped_tabs(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-map");
    cx.update(|cx| {
        let shell = shell.read(cx);
        let [ssh, plain, top] = std::array::from_fn(|index| shell.tabs.records()[index].id);
        assert_eq!(shell.tab_scope(Some(ssh)), PluginScope::Only(git_only()));
        assert_eq!(shell.tab_scope(Some(plain)), PluginScope::Every);
        assert_eq!(shell.tab_scope(Some(top)), PluginScope::Every);
        assert_eq!(
            shell.tab_scopes(),
            TabScopes::from([(ssh.0, git_only())]),
            "the scoped tab alone stands in the map"
        );
    });
}

/// The push sends the map when it changes and nothing when it
/// does not: an unscoped fleet never spawns the host, a scoped
/// tab's map crosses whole, a tab leaving its scope (closed, or
/// respawned under another profile) empties what crosses next,
/// and a fleet already standing as the last map sent sends
/// nothing.
#[gpui::test]
fn sync_tab_scopes_sends_only_on_change(cx: &mut gpui::TestAppContext) {
    let unscoped = shell_with_tabs(cx, "scope-push-unscoped", 2);
    cx.update(|cx| unscoped.update(cx, |shell, _| shell.sync_tab_scopes()));
    assert!(
        host_still_dormant(&unscoped, cx),
        "an unscoped fleet pushes nothing: the host stays dormant"
    );

    let shell = shell_with_a_scoped_tab(cx, "scope-push");
    let ssh = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            shell.tabs.records()[0].id
        })
    });
    assert!(
        !host_still_dormant(&shell, cx),
        "the change crossed: the push is the host's first work item"
    );
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(ssh.0, git_only())]),
        "the whole map crossed"
    );

    // A respawn under the unscoped profile: the tab leaves the map.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .tabs
                .note_spawn_facts(ssh, Some("top".to_owned()), false);
            shell.sync_tab_scopes();
        });
    });
    assert!(
        pushed_scopes(&shell, cx).is_empty(),
        "a tab respawned under an unscoped profile left the map that crossed"
    );

    // A scoped tab closed: the map empties, and the push follows.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .tabs
                .note_spawn_facts(ssh, Some("ssh".to_owned()), false);
            shell.sync_tab_scopes();
            shell.tabs.close(ssh);
            shell.sync_tab_scopes();
        });
    });
    assert!(
        pushed_scopes(&shell, cx).is_empty(),
        "the closed tab left the map that crossed"
    );

    let unchanged = shell_with_a_scoped_tab(cx, "scope-push-unchanged");
    cx.update(|cx| {
        unchanged.update(cx, |shell, _| {
            shell.tab_scopes_pushed = shell.tab_scopes();
            shell.sync_tab_scopes();
        });
    });
    assert!(
        host_still_dormant(&unchanged, cx),
        "no change, no send: the host stays dormant"
    );
}

/// A profile edit's echo pushes the new map at once: the tab ran
/// every plugin, the edit scopes its profile, and the swap's own
/// follower sends the map with the tab in it, no tick required.
#[gpui::test]
fn a_profile_edit_echo_pushes_the_new_map(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-echo");
    let ssh = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles[0].plugins = None;
            shell.sync_tab_scopes();
            shell.tabs.records()[0].id
        })
    });
    assert!(
        host_still_dormant(&shell, cx),
        "before the edit the profile lets every plugin: nothing crosses"
    );
    let store = store_with_profiles(
        "scope-echo-store",
        vec![
            plugin_profile("ssh", "ssh web-prod", &["git"]),
            plugin_profile("top", "htop", &[]),
        ],
    );
    echo_the_store(&shell, &store, cx);
    keep_scratch(store);
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(ssh.0, git_only())]),
        "the echo pushed the edited profile's map"
    );
    assert!(!host_still_dormant(&shell, cx), "and it crossed");
}

/// A deleted profile returns its tabs to every plugin without a
/// respawn: the tab's id dangles after the echo, its scope is
/// `Every`, and the push that crosses drops it from the map.
#[gpui::test]
fn a_deleted_profile_returns_its_tabs_to_every_plugin(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-deleted");
    let ssh = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            shell.tabs.records()[0].id
        })
    });
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(ssh.0, git_only())])
    );
    // The Profiles page's delete: the list without `ssh`.
    let store = store_with_profiles(
        "scope-deleted-store",
        vec![plugin_profile("top", "htop", &[])],
    );
    echo_the_store(&shell, &store, cx);
    keep_scratch(store);
    assert_eq!(
        cx.update(|cx| shell.read(cx).tab_scope(Some(ssh))),
        PluginScope::Every,
        "a dangling profile id is every plugin"
    );
    assert!(
        pushed_scopes(&shell, cx).is_empty(),
        "the push that crossed dropped the tab from the map"
    );
}

/// The scope push rides the tick ahead of the startup mark and of
/// the host drain: the mark's loads are the host's first per-tab
/// dispatches, so a restored session's scoped tabs must already
/// stand in the map when it fires. The mark leaves `pump` through
/// `send_startup_mark`, so the pin reads the order of the calls.
#[test]
fn the_boot_push_precedes_the_startup_mark() {
    let pump = include_str!("../../app_shell/pump.rs")
        .split("    pub(super) fn pump(&mut self, cx: &mut Context<Self>) -> Pumped {")
        .nth(1)
        .expect("pump stands")
        .split("\n    }\n")
        .next()
        .expect("pump's body");
    let push = pump
        .find("self.sync_tab_scopes();")
        .expect("the tick's scope push");
    let mark = pump
        .find("self.send_startup_mark();")
        .expect("the startup mark's send");
    let drain = pump
        .find("self.drain_lua_host(cx);")
        .expect("the host drain");
    assert!(push < mark, "the push precedes the mark");
    assert!(mark < drain, "the mark precedes the drain");
    let send = include_str!("../../app_shell/plugins.rs")
        .split("    pub(super) fn send_startup_mark(&mut self) {")
        .nth(1)
        .expect("the mark's send stands")
        .split("\n    }\n")
        .next()
        .expect("the send's body");
    assert!(
        send.contains("HostCommand::StartupMark"),
        "the call the push precedes is the mark's own send"
    );
}

// --- a profile scopes its plugins: the scope change (profile-plugin-scope P3) ---

/// The decoration the pins land: one badge, nothing else.
fn badge_two() -> dropterm::core::tabs::TabDecoration {
    dropterm::core::tabs::TabDecoration {
        badge: Some("2".to_owned()),
        class: None,
        tip: None,
    }
}

/// One tab's decoration, script title, and display title: what a
/// change left on it.
fn landed(
    shell: &Entity<Shell>,
    id: TabId,
    cx: &mut gpui::TestAppContext,
) -> (
    Option<dropterm::core::tabs::TabDecoration>,
    Option<String>,
    String,
) {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| {
                (
                    tab.decoration.clone(),
                    tab.script_title.clone(),
                    tab.title.clone(),
                )
            })
            .expect("the tab stands")
    })
}

/// A landed answer on every tab, the drains' own writes: a shell
/// report, a decoration, and a script title. Both providers stand
/// and their arrival asks are spent, so the gates rest.
fn land_answers(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let ids: Vec<TabId> = shell.tabs.records().iter().map(|tab| tab.id).collect();
            for id in ids {
                shell.tabs.sync_title(id, Some("vim".to_owned()), None);
                shell.tabs.note_decoration(id, Some(badge_two()));
                shell
                    .tabs
                    .note_script_title(id, Some("git: main".to_owned()));
            }
            shell.tab_titles.note_provider(true);
            shell.tab_chips.note_provider(true);
            let rows = shell.tabs.ask_rows();
            let _ = shell.tab_titles.ask_due(&rows).expect("the arrival ask");
            let chips = shell.tabs.chips_ask_rows();
            let _ = shell.tab_chips.ask_due(&chips).expect("the arrival ask");
        });
    });
}

/// How many tabs each gate asks next, titles then chips: `(0, 0)`
/// when both rest.
fn next_ask_sizes(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> (usize, usize) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let rows = shell.tabs.ask_rows();
            let chips_rows = shell.tabs.chips_ask_rows();
            let titles = shell.tab_titles.ask_due(&rows).map_or(0, |(_, t)| t.len());
            let chips = shell
                .tab_chips
                .ask_due(&chips_rows)
                .map_or(0, |(_, t)| t.len());
            (titles, chips)
        })
    })
}

/// A scope change clears exactly the changed tabs and arms one
/// re-ask: the tab whose profile's list moved loses its decoration
/// and its script title, the tabs whose scope stood keep theirs,
/// and both gates ask the whole list once, then rest.
#[gpui::test]
fn a_scope_change_clears_the_changed_tabs_and_arms_one_reask(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-change");
    let [ssh, plain, top] = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            std::array::from_fn(|index| shell.tabs.records()[index].id)
        })
    });
    land_answers(&shell, cx);
    assert_eq!(next_ask_sizes(&shell, cx), (0, 0), "the gates rest");

    // The edit: `ssh` lets one more plugin in.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles[0].plugins =
                Some(vec!["git".to_owned(), "core-chips".to_owned()]);
            shell.sync_tab_scopes();
        });
    });
    assert_eq!(
        landed(&shell, ssh, cx),
        (None, None, "Terminal 1".to_owned()),
        "the changed tab is cleared back to the default"
    );
    let kept = (
        Some(badge_two()),
        Some("git: main".to_owned()),
        "git: main".to_owned(),
    );
    assert_eq!(
        landed(&shell, plain, cx),
        kept,
        "a plain tab is not touched"
    );
    assert_eq!(
        landed(&shell, top, cx),
        kept,
        "an unscoped profile's tab is not touched"
    );
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(
            ssh.0,
            ["core-chips".to_owned(), "git".to_owned()]
                .into_iter()
                .collect(),
        )]),
        "the widened list crossed"
    );
    assert_eq!(
        next_ask_sizes(&shell, cx),
        (3, 3),
        "both gates ask the whole list"
    );
    assert_eq!(
        next_ask_sizes(&shell, cx),
        (0, 0),
        "and rest after the one re-ask"
    );
}

/// A withdrawn provider title keeps a rename and otherwise shows
/// the default. The strip's title ladder has no report arm
/// (panel-bands ruling 33), so below a withdrawn script answer
/// stands `Terminal N`, whatever the shell reported.
#[gpui::test]
fn a_withdrawn_provider_title_falls_back_to_the_report_and_keeps_a_rename(
    cx: &mut gpui::TestAppContext,
) {
    let shell = shell_with_a_scoped_tab(cx, "scope-withdraw");
    let (renamed, named) = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            let ids: Vec<TabId> = shell.tabs.records().iter().map(|tab| tab.id).collect();
            (ids[0], ids[2])
        })
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            // Two tabs under the scoped profile, each carrying a
            // shell report and a plugin's title; the first is the
            // user's rename on top.
            shell
                .tabs
                .note_spawn_facts(named, Some("ssh".to_owned()), false);
            shell.sync_tab_scopes();
            for id in [renamed, named] {
                shell.tabs.sync_title(id, Some("vim".to_owned()), None);
                shell
                    .tabs
                    .note_script_title(id, Some("git: main".to_owned()));
            }
            shell.tabs.commit_rename(renamed, "prod");
            // The edit: `ssh` trades `git` for another plugin.
            shell.config.profiles[0].plugins = Some(vec!["core-chips".to_owned()]);
            shell.sync_tab_scopes();
        });
    });
    assert_eq!(
        landed(&shell, renamed, cx),
        (None, None, "prod".to_owned()),
        "the rename stays over the withdrawn answer"
    );
    assert_eq!(
        landed(&shell, named, cx),
        (None, None, "Terminal 3".to_owned()),
        "with no rename the default shows, not the report"
    );
}

// --- a profile scopes its plugins: the palette and the menu (profile-plugin-scope P4) ---

/// One script command, registered by `plugin` (`None`: ownerless).
fn command_row(
    name: &str,
    description: &str,
    plugin: Option<&str>,
) -> dropterm::core::keybinds::CommandRow {
    dropterm::core::keybinds::CommandRow {
        name: name.to_owned(),
        description: description.to_owned(),
        plugin: plugin.map(str::to_owned),
        link_args: false,
    }
}

/// The script-command rows the palette would open over, by id.
fn script_rows(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<String> {
    cx.update(|cx| {
        shell
            .read(cx)
            .palette_catalog()
            .iter()
            .filter(|row| row.section == dropterm::core::palette::Section::ScriptCommands)
            .map(|row| row.id.clone())
            .collect()
    })
}

/// The palette lists only the plugins the active tab's scope
/// admits: under a scoped tab the refused plugin's command and an
/// ownerless one are absent, and under a tab running every plugin
/// all three list.
#[gpui::test]
fn the_palette_under_a_scoped_tab_lists_only_its_plugins_commands(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-palette");
    let [_ssh, plain, _top] = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_commands = vec![
                command_row("greet", "Say hello", Some("git")),
                command_row("build", "Build it", Some("core-chips")),
                command_row("loose", "No owner", None),
            ];
            let ids @ [ssh, _, _] = std::array::from_fn(|index| shell.tabs.records()[index].id);
            shell.tabs.select(ssh);
            ids
        })
    });
    assert_eq!(
        script_rows(&shell, cx),
        ["script/greet"],
        "the scoped tab's palette lists its plugin's command alone"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.select(plain)));
    assert_eq!(
        script_rows(&shell, cx),
        ["script/greet", "script/build", "script/loose"],
        "a tab running every plugin lists all three, the ownerless one included"
    );
}

/// `note_menu_rows` composes with no scope, so the undeclared-row
/// log stays whole: under a scoped active tab the list it prints
/// still carries a listed address nothing declares.
#[gpui::test]
fn note_menu_rows_still_logs_undeclared_rows(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-menu-log");
    let logged = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let ssh = shell.tabs.records()[0].id;
            shell.tabs.select(ssh);
            shell.config.context_menu_rows = Some(vec!["ghost/row".to_owned()]);
            shell.note_menu_rows();
            (shell.tab_scope(Some(ssh)), shell.undeclared_menu_rows())
        })
    });
    assert_eq!(
        logged.0,
        PluginScope::Only(git_only()),
        "the active tab is the scoped one"
    );
    assert_eq!(logged.1, ["ghost/row"], "the list the log prints is whole");
}

// --- a profile scopes its plugins: the editor (profile-plugin-scope P6) ---

/// One press on the pick list moves the draft's list through the
/// one pure rule, read against the live scan: unchecking `git`
/// from the unset list writes the other installed plugin, and
/// checking it again returns to the unset list. With no draft
/// open, nothing moves and none opens.
#[gpui::test]
fn the_plugin_toggle_flips_the_draft_pick(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "pick-toggle");
    assert_eq!(draft_plugins(&shell, cx), None, "no draft stands");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.profile_draft_plugin_toggle("git", false, cx);
        });
    });
    assert_eq!(
        draft_plugins(&shell, cx),
        Some(vec!["core-chips".to_owned()]),
        "an uncheck from the unset list writes the rest of the scan"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.profile_draft_plugin_toggle("git", true, cx);
        });
    });
    assert_eq!(
        draft_plugins(&shell, cx),
        None,
        "checking it again returns to every plugin"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = None;
            shell.profile_draft_plugin_toggle("git", false, cx);
        });
    });
    assert_eq!(
        draft_plugins(&shell, cx),
        None,
        "with no draft open, none opens"
    );
}
