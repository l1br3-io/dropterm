use super::*;

use crate::panels::RailSectionRef;
// --- the rail's section list (rail-sections, RS2) ---

/// The ordered rail (rail-sections spec): a set list lays exactly
/// the listed standing sections, in list order, a channel above a
/// view when the list says so.
#[gpui::test]
fn a_set_list_lays_the_rail_in_list_order_with_a_channel_above_a_view(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&[
                "toolkit/build",
                "tasks",
                "toolkit/zz-sentinel",
            ]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the build section painted");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let sentinel = visual
        .debug_bounds("output-channel-zz-sentinel")
        .expect("the sentinel section painted");
    assert!(
        column.size.width < root.size.width,
        "the rail takes its width from the column: {column:?} inside {root:?}"
    );
    let rail_left = column.origin.x + column.size.width;
    for section in [build, tasks, sentinel] {
        assert!(
            section.origin.x >= rail_left,
            "the section stands in the rail, right of the column: {section:?} {column:?}"
        );
    }
    assert!(
        tasks.origin.y >= build.origin.y + build.size.height,
        "the list's order, the channel above the view: {build:?} above {tasks:?}"
    );
    assert!(
        sentinel.origin.y >= tasks.origin.y + tasks.size.height,
        "the list's order, the view above the sentinel: {tasks:?} above {sentinel:?}"
    );
}

/// Hiding is on the paint side (rail-sections spec): an unlisted
/// view paints no section while its seat, its content, and the
/// ask that refreshes it stand, and an unlisted channel keeps its
/// lines; listing them again paints them, in list order.
#[gpui::test]
fn an_unlisted_view_paints_no_section_and_keeps_its_seat_and_content(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&["toolkit/build"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    assert!(
        visual.debug_bounds("output-channel-build").is_some(),
        "the listed channel paints"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_none(),
        "the unlisted view paints no section"
    );
    assert!(
        visual.debug_bounds("output-channel-zz-sentinel").is_none(),
        "the unlisted channel paints no section"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let laid = shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default());
            assert_eq!(
                laid.len(),
                1,
                "the unlisted view keeps its seat and its content: {laid:?}"
            );
            assert_eq!(laid[0].id, "tasks");
            assert_eq!(
                laid_text_row(&laid[0].rows[0]).runs[0].text,
                "ship the review",
                "the content it keeps"
            );
            assert_eq!(
                shell.panel_rail.due_views(),
                vec!["tasks".to_owned()],
                "the ask still names the hidden view"
            );
            // The store takes the line the drain would hand an
            // unlisted channel.
            shell.output_channels.line(
                "toolkit",
                OUTPUT_SENTINEL,
                "a line written while hidden".to_owned(),
            );
            shell.config.panel_rail_sections = Some(section_list(&[
                "toolkit/zz-sentinel",
                "tasks",
                "toolkit/build",
            ]));
        });
    });
    draw_a_frame(&mut visual);
    let sentinel = visual
        .debug_bounds("output-channel-zz-sentinel")
        .expect("listed again, the sentinel paints");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("listed again, the view paints");
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the listed channel paints");
    assert!(
        visual.debug_bounds("output-line-zz-sentinel-0").is_some(),
        "the line written while hidden shows"
    );
    assert!(
        tasks.origin.y >= sentinel.origin.y + sentinel.size.height,
        "the list's order, the sentinel above the view: {sentinel:?} above {tasks:?}"
    );
    assert!(
        build.origin.y >= tasks.origin.y + tasks.size.height,
        "the list's order, the view above the build channel: {tasks:?} above {build:?}"
    );
}

/// The gate stands above the list (rail-sections spec): with the
/// rail off, a set list changes nothing in the composition. The
/// column is the whole root and no section paints.
#[gpui::test]
fn with_the_rail_off_a_set_list_changes_nothing_in_the_composition(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections =
                Some(section_list(&["toolkit/zz-sentinel", "tasks"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        column, root,
        "gate off: the column comes back as the whole root, whatever the list says"
    );
    for selector in [
        "panel-view-tasks",
        "output-channel-build",
        "output-channel-zz-sentinel",
    ] {
        assert!(
            visual.debug_bounds(selector).is_none(),
            "no section paints: {selector}"
        );
    }
}

/// A listed view that stands without content paints nothing and
/// sits in neither gap list (rail-sections spec): the registry
/// says what stands, never the laid sections, so a nil answer
/// hides a section for a round without a line.
#[gpui::test]
fn a_listed_view_without_content_paints_nothing_and_sits_in_neither_gap_list(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "local asked = false\n\
                 d.panel_view('quiet', { container = 'right-rail', title = 'Quiet' }, function()\n\
                   if asked then return nil end\n\
                   asked = true\n\
                   return { rows = { { text = 'once' } } }\n\
                 end)\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the sentinel's open lands once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "quiet")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "quiet")
        }),
        "the first answer lands, with its row"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&["quiet"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    assert!(
        visual.debug_bounds("panel-view-quiet").is_some(),
        "the listed view paints while it has content"
    );
    // The second ask rides the status-refresh pull, so no real
    // interval has to pass; the surface is shown first, as a
    // re-ask needs it (panel-bands ruling 20).
    show_the_surface(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .all(|section| section.id != "quiet")
        }),
        "the nil answer lands: the content is gone"
    );
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-quiet").is_none(),
        "a listed view with no content paints nothing"
    );
    cx.update(|cx| {
        with_rail_order(shell.read(cx), |order| {
            assert_eq!(
                order.sections,
                [RailSectionRef::View("quiet")],
                "the registry lists the view, so it stands"
            );
            assert!(
                order.absent.is_empty() && order.repeated.is_empty(),
                "and it sits in neither gap list: {order:?}"
            );
            assert_eq!(
                order.hidden,
                ["toolkit/zz-sentinel"],
                "the unlisted channel alone is hidden"
            );
        });
    });
}

// --- the rail's two gap lines (rail-sections, RS3) ---

/// The latch (rail-sections spec): before the registry's first
/// report lands nothing is said, whatever the list names, because
/// the tick loop starts before the plugin host has loaded. Once
/// the registry has reported, the same set says its lines.
#[gpui::test]
fn a_set_list_says_nothing_until_the_registry_reports(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    // Nothing has been drained, so the registry's report cannot
    // have reached the shell.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["toolkit/build", "ghost"]));
            assert!(
                shell.panel_views.is_empty(),
                "the registry has not reported"
            );
            assert!(
                shell.note_rail_sections().is_empty(),
                "no line before the registry's first report"
            );
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the report latched, and the gaps are news"
                );
            });
        });
}

/// A listed id nothing stands behind costs one line, and a
/// standing section the list leaves out costs one line beside it
/// (rail-sections spec): both on the first evaluation, in that
/// order, and neither again.
#[gpui::test]
fn a_listed_id_nothing_stands_behind_costs_one_line_and_no_second(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["toolkit/build", "ghost"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the not standing line, then the not listed line"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "the next evaluation is quiet"
                );
            });
        });
}

/// The hidden set follows the live state (rail-sections spec): a
/// channel opening unlisted says the longer list once, and a sweep
/// that empties the set says nothing but stores it, so the next
/// unlisted opening is news again.
#[gpui::test]
fn a_channel_opening_unlisted_is_named_once_and_a_sweep_updates_the_set(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["tasks"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/build\", \"toolkit/zz-sentinel\"]"],
                    "the two unlisted channels, in creation order"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy", None),
                    vec!["dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()],
                    "the opening says its own line"
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/build\", \"toolkit/zz-sentinel\", \"toolkit/deploy\"]"],
                    "the longer list is said once"
                );
                assert!(shell.note_rail_sections().is_empty());
                // Every plugin left the scan (the sweep pin's shape):
                // the channels go, and the hidden set with them.
                shell.plugin_manifests.clear();
                assert_eq!(
                    shell.sweep_output_channels().as_deref(),
                    Some("dropterm: plugins: 3 output channels swept: their plugins left the scan"),
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "a gap that empties is stored, never said"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy", None),
                    vec!["dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()],
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/deploy\"]"],
                    "the emptied set was stored: the one channel back is news again"
                );
            });
        });
}

/// A list that arrives through the config echo lands in the running
/// config and says its lines once (rail-sections spec): the first
/// evaluation after the reload says them, and the same reload again
/// says nothing.
#[gpui::test]
fn a_reloaded_list_lands_and_says_its_lines_once(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                shell.config.panel_rail_sections.is_none(),
                "the list is unset"
            );
            assert!(shell.note_rail_sections().is_empty(), "and quiet");
        });
    });
    let store = ScratchDir::new("rail-sections-reload");
    let config = DropTermConfig {
        panel_rail_enabled: true,
        panel_rail_sections: Some(section_list(&["toolkit/build", "ghost"])),
        ..DropTermConfig::default()
    };
    dropterm::core::config::store::save_atomic(&store.0.join("config.ron"), &config)
        .expect("the editor saves the list");

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.apply_config_reload(&store.0, &mut Vec::new());
        });
    });
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.config.panel_rail_sections.as_deref(),
                    Some(section_list(&["toolkit/build", "ghost"]).as_slice()),
                    "the list lands in the running config"
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "said once, on the evaluation after the reload"
                );
                assert!(shell.note_rail_sections().is_empty(), "and not again");
            });
        });

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.apply_config_reload(&store.0, &mut Vec::new());
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                shell.note_rail_sections().is_empty(),
                "the same reload says nothing"
            );
        });
    });
}

// --- the walk fixture, verified headlessly (rail-sections) ---

/// The owner's walk fixture: one plugin, `rail-walk`, that
/// activates at startup (a manifest's empty `activation` is lazy,
/// and the view and both channels must stand at launch). It
/// registers the view `tasks` with two rows, opens the channels
/// `build` and `test`, and prints `press` with the row's
/// `element_id` on a `slot-event`. Both consts are the walk
/// handoff's files, byte for byte.
const RAIL_WALK_MANIFEST: &str = r#"{ "name": "Rail walk", "activation": ["on_startup"] }"#;

const RAIL_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
\n\
d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
  return { rows = { { text = 'ship the review' }, { text = 'walk the rows' } } }\n\
end)\n\
\n\
local build = d.output('build')\n\
build:line('compile started')\n\
local test = d.output('test')\n\
test:line('42 passed')\n\
\n\
d.on('slot-event', function(p)\n\
  if p.slot == 'tasks' then print('press', p.element_id) end\n\
end)";

/// A Shell over the walk fixture with its load landed whole: both
/// channels open, the registry reported, and the view's answer in.
fn shell_over_rail_walk(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("rail-walk");
    let plugins = dir.0.join("plugins");
    let plugin = plugins.join("rail-walk");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(plugin.join("plugin.json"), RAIL_WALK_MANIFEST).expect("the manifest writes");
    std::fs::write(plugin.join("plugin.lua"), RAIL_WALK_SCRIPT).expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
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
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "rail-walk", "test").is_some()
                && shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the load lands: both channels open and the registry reports"
    );
    // The view's content comes from the host's ask, which the
    // paneless shell has no pump to send.
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "tasks")
        }),
        "the view's answer lands"
    );
    shell
}

/// The walk's two rows, headless, over the exact files the handoff
/// shows (rail-sections spec). Row 1: the list lays `build` above
/// `tasks` with no `test`, the hidden line is said once, and a
/// press of the second row reaches the fixture's own handler. Row
/// 2: the hand-edited list lands through the config echo, repaints
/// the probe with `tasks` above `test`, and says its two lines
/// once. Only the walk shows the real screen, the pointer, the
/// watcher's signal, and the real log.
#[gpui::test]
fn the_walk_fixture_orders_the_rail_and_applies_a_hand_edited_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_rail_walk(cx);

    // Row 1: the list orders and hides.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&["rail-walk/build", "tasks"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the build section painted");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    assert!(
        tasks.origin.y >= build.origin.y + build.size.height,
        "build above Tasks: {build:?} above {tasks:?}"
    );
    assert!(
        visual.debug_bounds("output-channel-test").is_none(),
        "no test section"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert_eq!(
                shell.note_rail_sections(),
                ["dropterm: plugins: rail sections standing but not listed: [\"rail-walk/test\"]"],
                "the one hidden line"
            );
            assert!(shell.note_rail_sections().is_empty(), "and no second");
        });
    });
    // The second row is the section's last child and the section
    // carries no padding, so a click just inside the section's
    // bottom edge lands on that row.
    visual.simulate_click(
        gpui::point(
            tasks.origin.x + px(10.),
            tasks.origin.y + tasks.size.height - px(4.),
        ),
        gpui::Modifiers::default(),
    );
    let lines = shell_lua_lines_until(&shell, &mut visual, |line| line.contains("press"));
    assert!(
        lines.iter().any(|line| line.contains("press\t1")),
        "the press reaches the fixture's own handler with the second row's id: {lines:?}"
    );

    // Row 2: a hand-edited list, landed through the config echo.
    let store = ScratchDir::new("rail-walk-reload");
    let config = DropTermConfig {
        panel_rail_enabled: true,
        panel_rail_sections: Some(section_list(&["tasks", "rail-walk/test", "ghost"])),
        ..DropTermConfig::default()
    };
    dropterm::core::config::store::save_atomic(&store.0.join("config.ron"), &config)
        .expect("the editor saves the list");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.apply_config_reload(&store.0, &mut Vec::new());
        });
    });
    draw_a_frame(&mut visual);
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let test = visual
        .debug_bounds("output-channel-test")
        .expect("the test section painted");
    assert!(
        test.origin.y >= tasks.origin.y + tasks.size.height,
        "Tasks above test: {tasks:?} above {test:?}"
    );
    assert!(
        visual.debug_bounds("output-channel-build").is_none(),
        "build is gone"
    );
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"rail-walk/build\"]",
                    ],
                    "the two lines, once"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "and not again"
                );
            });
        });
}

/// A channel opening while the rail is off costs one notice per
/// session: the section stands where nothing shows it.
#[gpui::test]
fn a_channel_opening_with_the_rail_off_says_so_once_a_session(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("output-rail-off");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(!shell.config.panel_rail_enabled, "the gate stands off");
                assert_eq!(
                    shell.open_output_channel("toolkit", "build", None),
                    vec![
                        "dropterm: plugins: output channel 'build' opened by 'toolkit'".to_owned(),
                        "dropterm: plugins: output channels are not visible: the rail is off (panel_rail_enabled)".to_owned(),
                    ],
                    "the creation line, then the notice"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy", None),
                    vec![
                        "dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()
                    ],
                    "the next creation says its line; the notice is spent"
                );
                assert!(
                    shell.open_output_channel("toolkit", "build", None).is_empty(),
                    "a standing seat costs nothing"
                );
            });
        });
}

/// The rescan sweeps the channels of a plugin that left the scan —
/// the survivor keeps its seat and lines — and says so in one line
/// when any dropped.
#[gpui::test]
fn a_rescan_sweeps_the_channels_of_a_plugin_that_left(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, plugins) = shell_over_output_plugins(
        &[
            ("a", "local log = d.output('a-log')\nlog:line('a wrote')"),
            (
                "b",
                "local log = d.output('b-log')\n\
                     log:line('b wrote')\n\
                     d.output('zz-sentinel')",
            ),
        ],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channels land once the loads ran"
    );
    cx.update(|cx| {
        assert_eq!(
            output_seats(shell.read(cx)),
            vec![
                ("a".to_owned(), "a-log".to_owned()),
                ("b".to_owned(), "b-log".to_owned()),
                ("b".to_owned(), OUTPUT_SENTINEL.to_owned())
            ]
        );
    });
    std::fs::remove_dir_all(plugins.join("b")).expect("b leaves the plugins dir");
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_seats(shell),
            vec![("a".to_owned(), "a-log".to_owned())],
            "b's two channels left with b; a's stands"
        );
        assert_eq!(
            output_lines(shell, "a", "a-log"),
            Some(vec!["a wrote".to_owned()]),
            "the survivor keeps its lines"
        );
    });
    // The line a sweep costs, by the count of channels it took.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.plugin_manifests.clear();
            shell.open_output_channel("a", "deploy", None);
            assert_eq!(
                shell.sweep_output_channels().as_deref(),
                Some("dropterm: plugins: 2 output channels swept: their plugins left the scan"),
                "a's two channels, one line"
            );
            assert!(
                shell.sweep_output_channels().is_none(),
                "a sweep with nothing to drop is quiet"
            );
        });
    });
}
