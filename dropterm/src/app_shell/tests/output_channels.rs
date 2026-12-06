use super::*;
// --- the output channels through the shell (output-channels, OC2) ---

// --- the rail's channel sections (output-channels, OC3) ---

/// A left-seated view lays nothing on the right rail (left-rail
/// spec): with the right gate on, the right rail paints its own
/// view and its channels alone, right of the column, while the
/// left view keeps its seat and its content.
#[gpui::test]
fn a_left_seated_view_lays_nothing_on_the_right_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let rail_left = column.origin.x + column.size.width;
    for selector in ["panel-view-tasks", "output-channel-build"] {
        let section = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted in the right rail"));
        assert!(
            section.origin.x >= rail_left,
            "{selector} stands in the right rail: {section:?} {column:?}"
        );
    }
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "the left view paints nowhere on the right rail"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell
                .panel_views
                .iter()
                .any(|view| view.id == "notes" && view.container == "left-rail"),
            "the left view keeps its seat: {:?}",
            shell.panel_views
        );
        assert!(
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "notes"),
            "the left view keeps its content"
        );
    });
}

// --- the walk fixture, verified headlessly (output-channels) ---

/// The owner's walk fixture: one plugin, `walk`, that activates at
/// startup (a manifest's empty `activation` is lazy, and the
/// channel must open at launch), opens `build` as it loads, writes
/// two lines, and registers the commands `deploy` (opens `deploy`,
/// writes a line) and `reset` (clears `deploy`).
const OUTPUT_WALK_MANIFEST: &str = r#"{ "name": "Output walk",
  "commands": [
    { "id": "deploy", "description": "Output walk: deploy" },
    { "id": "reset", "description": "Output walk: reset" }
  ],
  "activation": ["on_startup"] }"#;

const OUTPUT_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
local build = d.output('build')\n\
build:line('compile started')\n\
build:line('compile done in 12.4s')\n\
d.command('deploy', 'Output walk: deploy', function()\n\
  local log = d.output('deploy')\n\
  log:line('deploying')\n\
end)\n\
d.command('reset', 'Output walk: reset', function()\n\
  d.output('deploy'):clear()\n\
end)";

/// A Shell over the walk fixture, its load under way on the host's
/// own thread.
fn shell_over_output_walk(cx: &mut gpui::TestAppContext) -> (Entity<Shell>, std::path::PathBuf) {
    let dir = ScratchDir::new("output-walk");
    let plugins = dir.0.join("plugins");
    let plugin = plugins.join("walk");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(plugin.join("plugin.json"), OUTPUT_WALK_MANIFEST).expect("the manifest writes");
    std::fs::write(plugin.join("plugin.lua"), OUTPUT_WALK_SCRIPT).expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins.clone(), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    (shell, plugins)
}

/// The walk fixture's load-time lines, as the store holds them.
fn build_lines(shell: &Shell) -> Option<Vec<String>> {
    output_lines(shell, "walk", "build")
}

/// Press one of the walk fixture's commands.
fn press_output_command(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, name: &str) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: name.to_owned(),
                    tab: 1,
                });
        });
    });
}

/// Lines written before a hot reload are still there after it (the
/// spec's success criterion 3). The reload re-creates the
/// interpreter and the script runs again as it loads, so its
/// load-time lines append below the ones that survived; the rescan
/// that rides a watcher reload sweeps nothing, the plugin standing.
#[gpui::test]
fn channel_lines_survive_an_interpreter_reload(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_walk(cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            build_lines(shell).is_some_and(|lines| lines.len() == 2)
        }),
        "the load writes its two lines"
    );
    cx.update(|cx| {
        assert_eq!(
            build_lines(shell.read(cx)),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned()
            ])
        );
    });
    // The watcher's reload, both halves: the host re-creates the
    // interpreter, the shell rescans.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
            shell.rescan_manifests(cx);
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            build_lines(shell).is_some_and(|lines| lines.len() == 4)
        }),
        "the reloaded script's lines land"
    );
    cx.update(|cx| {
        let lines = build_lines(shell.read(cx)).expect("the channel stands");
        assert_eq!(
            lines,
            vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned(),
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned()
            ],
            "the first two never left; the reloaded script's own two follow them"
        );
    });
}

/// A channel opened inside a command handler reaches the store as
/// its own section, and a later handler's `clear()` empties it
/// without closing it (the handler's half of the spec's success
/// criterion 2, and the walk's second row).
#[gpui::test]
fn a_handlers_channel_reaches_the_store_and_a_handler_clears_it(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_walk(cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            build_lines(shell).is_some_and(|lines| lines.len() == 2)
        }),
        "the load lands"
    );
    assert!(
        cx.update(|cx| output_lines(shell.read(cx), "walk", "deploy").is_none()),
        "no deploy channel before the command runs"
    );
    press_output_command(&shell, cx, "deploy");
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "walk", "deploy").is_some_and(|lines| lines == ["deploying"])
        }),
        "the handler's channel opens with its line"
    );
    press_output_command(&shell, cx, "reset");
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "walk", "deploy").is_some_and(|lines| lines.is_empty())
        }),
        "the handler's clear empties the channel"
    );
    cx.update(|cx| {
        assert_eq!(
            output_seats(shell.read(cx)),
            vec![
                ("walk".to_owned(), "build".to_owned()),
                ("walk".to_owned(), "deploy".to_owned())
            ],
            "a clear is not a close"
        );
    });
}
