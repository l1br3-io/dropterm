use super::*;

use crate::app_shell::plugins::{declared_command_rows_of, merge_script_command_rows};
// --- the advertising rows (plugin-manifest PM3) ---

fn write_script(plugins: &std::path::Path, id: &str, text: &str) {
    std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
    std::fs::write(plugins.join(id).join("plugin.lua"), text).expect("write script");
}

#[gpui::test]
fn declared_commands_advertise_at_launch_before_the_host_wakes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("advertise");
    // A one-command manifest and nothing else: the row stands from
    // boot, and construction wakes nothing. (The pin was
    // `..._without_a_host_thread`; since panel-bands decision 11
    // the host wakes at the first pump in every session, so the
    // row standing before that is the fact.)
    write_manifest(
        &dir.0.join("plugins"),
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go places" } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                !shell.lua_host.spawned(),
                "the boot scan never wakes the host"
            );
            assert_eq!(
                shell.script_commands,
                vec![dropterm::core::keybinds::CommandRow {
                    name: "go".to_owned(),
                    description: "Go places".to_owned(),
                    plugin: Some("lazy".to_owned()),
                    link_args: false,
                }],
                "the declared row renders from launch"
            );
        });
    });
}

#[gpui::test]
fn a_manifest_style_rule_stands_at_launch_before_the_host_wakes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("styled-launch");
    // One styles rule and nothing else: the rule stands in the
    // engine from boot, and construction wakes nothing. (The pin
    // was `..._without_a_host_thread`; since panel-bands decision
    // 11 the host wakes at the first pump in every session.)
    write_manifest(
        &dir.0.join("plugins"),
        "tabber",
        r#"{ "styles": [ { "selector": "tab.active",
                "declarations": { "color": "accent", "font-weight": "bold" } } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                !shell.lua_host.spawned(),
                "the boot scan never wakes the host"
            );
            // The engine's manifest layer carries the rule: a
            // resolve on the focused tab answers the manifest's
            // declarations (the tab strip's own consume is the
            // tab_bar suite's pin).
            let engine = shell.style_engine.borrow();
            let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "tab",
                classes: &["active"],
                id: None,
                inline: &[],
            });
            assert_eq!(
                resolved.color,
                Some(dropterm::core::slots::SlotColor::Token("accent".to_owned())),
                "the manifest rule resolves from launch"
            );
            assert_eq!(
                resolved.weight,
                Some(dropterm::core::style_engine::FontWeight::Bold)
            );
        });
    });
}

#[gpui::test]
fn an_open_settings_popup_picks_up_a_reloaded_rule_by_the_re_theme_pass(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("styled-settings");
    write_manifest(
        &dir.0.join("plugins"),
        "styler",
        r#"{ "styles": [ { "selector": "settings-page.plugins",
                "declarations": { "background": "accent" } } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            // The seam the page root consumes (SE4): the resolve
            // answers the rule from launch...
            let resolved =
                shell
                    .style_engine
                    .borrow()
                    .resolve(&dropterm::core::style_engine::StyleNode {
                        element: "settings-page",
                        classes: &["plugins"],
                        id: None,
                        inline: &[],
                    });
            assert_eq!(
                resolved.background,
                Some(dropterm::core::slots::SlotColor::Token("accent".to_owned())),
                "the page rule resolves from launch"
            );
            // ...and the re-theme pass IS a fresh resolve per
            // frame: an edited manifest + the rescan's fresh scan
            // changes the next frame's answer — the window
            // repainting by the standing notify, headless at the
            // seam.
            write_manifest(
                &dir.0.join("plugins"),
                "styler",
                r#"{ "styles": [ { "selector": "settings-page.plugins",
                        "declarations": { "background": "green" } } ] }"#,
            );
            shell.rescan_manifests(cx);
            let resolved =
                shell
                    .style_engine
                    .borrow()
                    .resolve(&dropterm::core::style_engine::StyleNode {
                        element: "settings-page",
                        classes: &["plugins"],
                        id: None,
                        inline: &[],
                    });
            assert_eq!(
                resolved.background,
                Some(dropterm::core::slots::SlotColor::Token("green".to_owned())),
                "the re-theme pass re-resolves the fresh sheets"
            );
        });
    });
}

#[gpui::test]
fn a_dropped_manifest_drops_its_rules_at_the_next_rescan(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("styled-drop");
    let plugins = dir.0.join("plugins");
    write_manifest(
        &plugins,
        "tabber",
        r#"{ "styles": [ { "selector": "tab.active",
                "declarations": { "color": "accent" } } ] }"#,
    );
    let shell = shell_over_plugins(plugins.clone(), cx);
    // The manifest leaves: the next rescan rebuilds the sheets
    // and the rule is gone.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let path = plugins.join("tabber").join("plugin.json");
            std::fs::remove_file(&path).expect("drop the manifest");
            shell.rescan_manifests(cx);
            let engine = shell.style_engine.borrow();
            let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "tab",
                classes: &["active"],
                id: None,
                inline: &[],
            });
            assert_eq!(
                resolved.color, None,
                "a dropped manifest drops its rules at the next reload"
            );
        });
    });
}

#[gpui::test]
fn the_declared_and_runtime_merge_is_one_seat_per_slug(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("merge");
    // The both-seats case: the manifest declares "go", an eager
    // script also registers it — the manifest wins the row.
    // The eager activation: the script must load so its runtime
    // registrations land for the merge.
    write_manifest(
        &dir.0.join("plugins"),
        "declared",
        r#"{ "commands": [ { "id": "go", "description": "manifest one" } ],
                "activation": ["on_startup"] }"#,
    );
    write_script(
        &dir.0.join("plugins"),
        "declared",
        "local d = require('dropterm')\n\
             d.command('go', 'runtime one', function() end)\n\
             d.command('other', 'runtime only', function() end)",
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // The mark seeds the host (the pump's own boot anchor): the
    // eager plugin loads, reports its registrations; the drain
    // merges them with the declared set.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 10 });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let done = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.script_commands.len() == 2
            })
        });
        if done || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        cx.update(|cx| shell.update(cx, |shell, cx| {
            shell.drain_lua_host(cx);
            shell.script_commands.clone()
        })),
        vec![
            dropterm::core::keybinds::CommandRow {
                name: "go".to_owned(),
                description: "manifest one".to_owned(),
                plugin: Some("declared".to_owned()),
                link_args: false,
            },
            dropterm::core::keybinds::CommandRow {
                name: "other".to_owned(),
                description: "runtime only".to_owned(),
                plugin: Some("declared".to_owned()),
                link_args: false,
            },
        ],
        "declared rows lead, runtime-only seats follow, the both-seat slug reads the manifest"
    );
}

#[gpui::test]
fn a_manifest_removal_drops_its_rows_on_the_next_rescan(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("removal");
    write_manifest(
        &dir.0.join("plugins"),
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go places" } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert_eq!(shell.script_commands.len(), 1);
        });
    });
    // The watcher's wake shape: the dir edit lands, the shell-side
    // rescan re-runs the scan and re-merges.
    std::fs::remove_dir_all(dir.0.join("plugins").join("lazy")).expect("remove the plugin");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.rescan_manifests(cx);
            assert!(
                shell.script_commands.is_empty(),
                "the dropped manifest drops its rows"
            );
        });
    });
}

/// The chunk's filter (`just test link_args`) finds the flag's merge
/// pin through the module's name, as the host's three are found
/// through theirs (dropterm-scheme spec, criterion 6).
mod link_args {
    use super::*;

    /// A command a manifest advertises and the script registers with
    /// `link_args` accepts arguments: the seat keeps the manifest's
    /// row, its description and its plugin, and takes the flag from
    /// the runtime row, the dispatch-time truth.
    #[test]
    fn the_merge_takes_the_runtime_row_s_flag_when_a_slug_stands_in_both() {
        let row = |name: &str, description: &str, plugin: &str, link_args: bool| {
            dropterm::core::keybinds::CommandRow {
                name: name.to_owned(),
                description: description.to_owned(),
                plugin: Some(plugin.to_owned()),
                link_args,
            }
        };
        let merged = merge_script_command_rows(
            &[row("go", "manifest one", "declared", false)],
            vec![
                row("go", "runtime one", "rival", true),
                row("quiet", "runtime only", "rival", false),
            ],
        );
        assert_eq!(
            merged,
            vec![
                row("go", "manifest one", "declared", true),
                row("quiet", "runtime only", "rival", false),
            ],
            "the manifest's row keeps its seat and takes the runtime's flag; a runtime-only row keeps its own"
        );
    }
}

/// Each declared row names the plugin whose manifest declares it
/// (plugin-audience): the dir id, the scope vocabulary.
#[test]
fn declared_command_rows_carry_their_plugin() {
    let dir = ScratchDir::new("declared-owner");
    let plugins = dir.0.join("plugins");
    write_manifest(
        &plugins,
        "toolkit",
        r#"{ "commands": [
                  { "id": "deploy", "description": "Ship the build" },
                  { "id": "rollback", "description": "Undo the last deploy" } ] }"#,
    );
    let scan = dropterm::core::plugins_manifest::scan(&plugins);
    let rows = declared_command_rows_of(&scan.plugins);
    assert_eq!(
        rows,
        vec![
            dropterm::core::keybinds::CommandRow {
                name: "deploy".to_owned(),
                description: "Ship the build".to_owned(),
                plugin: Some("toolkit".to_owned()),
                link_args: false,
            },
            dropterm::core::keybinds::CommandRow {
                name: "rollback".to_owned(),
                description: "Undo the last deploy".to_owned(),
                plugin: Some("toolkit".to_owned()),
                link_args: false,
            },
        ],
        "every declared row carries its declaring plugin's id"
    );
}

/// The owner field leaves the merge unchanged (plugin-audience):
/// one seat per slug, and the seat carries the manifest's row
/// whole, its `plugin` included, so a runtime registration by
/// another plugin does not re-own the slug.
#[test]
fn the_merge_keeps_the_manifest_row_and_its_plugin() {
    let row = |name: &str, description: &str, plugin: &str| dropterm::core::keybinds::CommandRow {
        name: name.to_owned(),
        description: description.to_owned(),
        plugin: Some(plugin.to_owned()),
        link_args: false,
    };
    let merged = merge_script_command_rows(
        &[row("go", "manifest one", "declared")],
        vec![
            row("go", "runtime one", "rival"),
            row("other", "runtime only", "rival"),
        ],
    );
    assert_eq!(
        merged,
        vec![
            row("go", "manifest one", "declared"),
            row("other", "runtime only", "rival"),
        ],
        "one seat per slug; the manifest's row, its plugin included, wins the both-seat slug"
    );
}

#[gpui::test]
fn a_settings_push_reaches_the_next_dispatch_ctx(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("carry-save");
    // The eager plugin's command opens a dialog whose title names
    // the ctx carry — the shell-observable half of the SettingsSync
    // path (plugin-manifest PM4).
    std::fs::create_dir_all(dir.0.join("plugins").join("save")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("save").join("plugin.json"),
        r#"{ "commands": [ { "id": "show", "description": "Show" } ],
                "settings": [
                    { "key": "prefix", "type": "string", "label": "P", "default": "" }
                ],
                "activation": ["on_startup"] }"#,
    )
    .expect("write manifest");
    std::fs::write(
        dir.0.join("plugins").join("save").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.command('show', 'Show', function(p)\n\
               d.dialog({ title = 'prefix=' .. tostring(p.settings.prefix),\n\
                          buttons = { { id = 'ok', label = 'OK' } } })\n\
             end)",
    )
    .expect("write script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // The boot arm: the push rides the mark's guard. Drive it the
    // way the pump does, then dispatch.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 10 });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let loaded = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                !shell.script_commands.is_empty()
            })
        });
        if loaded || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // The save path: the shell's values update, the push crosses,
    // the next dispatch's ctx carries them.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.plugin_settings_values.insert(
                "save".to_owned(),
                std::collections::BTreeMap::from([(
                    "prefix".to_owned(),
                    serde_json::json!("saved"),
                )]),
            );
            shell.push_plugin_settings();
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: "show".to_owned(),
                    tab: 1,
                });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut title = String::new();
    loop {
        let opened = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                if let Some(dialog) = &shell.pending_dialog {
                    title.clone_from(&dialog.title);
                    true
                } else {
                    false
                }
            })
        });
        if opened || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(title, "prefix=saved", "the push reached the ctx");
}

// --- the Plugins page's write path (plugin-manifest PM5) ---

#[gpui::test]
fn a_valid_plugin_setting_write_persists_and_pushes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("pm-write");
    std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("p").join("plugin.json"),
        r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
    )
    .expect("write manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_setting_write("p", "enabled", serde_json::json!(true), cx);
            assert!(shell.plugin_setting_error("p", "enabled").is_none());
            assert_eq!(
                shell.plugin_settings_values["p"]["enabled"],
                serde_json::json!(true)
            );
        });
    });
    // The store file holds the write, atomically.
    let path = dir.0.join("plugins-settings.json");
    let (values, _) = dropterm::core::plugins_manifest::read_store(&path);
    assert_eq!(values["p"]["enabled"], serde_json::json!(true));
}

#[gpui::test]
fn a_wrong_typed_plugin_setting_write_keeps_the_prior_value_with_an_error(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("pm-wrong");
    std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("p").join("plugin.json"),
        r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
    )
    .expect("write manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            // The prior value lands first.
            shell.plugin_setting_write("p", "enabled", serde_json::json!(true), cx);
            // The wrong-typed write: the error sets, the prior stands.
            shell.plugin_setting_write("p", "enabled", serde_json::json!("yes"), cx);
            let error = shell
                .plugin_setting_error("p", "enabled")
                .expect("the inline error")
                .clone();
            assert!(error.contains("boolean"), "{error}");
            assert_eq!(
                shell.plugin_settings_values["p"]["enabled"],
                serde_json::json!(true),
                "the prior value stands"
            );
        });
    });
    let (values, _) =
        dropterm::core::plugins_manifest::read_store(&dir.0.join("plugins-settings.json"));
    assert_eq!(values["p"]["enabled"], serde_json::json!(true));
}

#[gpui::test]
fn an_unknown_plugin_setting_row_writes_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("pm-unknown");
    std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("p").join("plugin.json"),
        r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
    )
    .expect("write manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_setting_write("p", "ghost", serde_json::json!(true), cx);
            assert!(
                shell
                    .plugin_setting_error("p", "ghost")
                    .is_some_and(|e| e.contains("no declared row"))
            );
            assert!(shell.plugin_settings_values.is_empty());
        });
    });
    assert!(
        !dir.0.join("plugins-settings.json").exists(),
        "no store file without an accepted write"
    );
}
