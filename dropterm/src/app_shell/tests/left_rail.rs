use super::*;

use crate::panels::RailSettingRow;
use crate::panels::Summon;
// --- the page's second list (left-rail spec) ---

/// The page carries the left rail's list below the right's cards
/// and the left switch (left-rail spec): its card and its row
/// stand in page order, under the left rail's own hooks, each row
/// with its move pair. An unset left list ticks and loads its row.
#[gpui::test]
fn the_side_panel_page_lists_the_left_rail_s_rows_below_the_right_s(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut page = side_panel_page_over(&shell, cx);
    page.debug_bounds("settings-left-rail-list")
        .expect("the left list card");
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-list",
            "settings-left-rail-switch",
            "settings-left-rail-row-notes",
        ],
        "the left switch and its list below the right's cards, a row for the left view",
    );
    for hook in [
        "settings-left-rail-up-notes",
        "settings-left-rail-down-notes",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered no button"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-left-rail-empty",
            "settings-left-rail-unticked-notes",
            "settings-left-rail-not-loaded-notes",
        ],
        "an unset left list ticks and loads its row",
    );
}

/// A set left list marks its rows as the right's does (left-rail
/// spec): a listed id nothing stands behind is not loaded, and the
/// left view the list leaves out is unticked. Each mark stands on
/// its own kind of row alone, and the right's rows wear neither.
#[gpui::test]
fn a_set_left_list_marks_its_unticked_and_not_loaded_rows(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = Some(section_list(&["ghost"]));
        });
    });
    let mut page = side_panel_page_over(&shell, cx);
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-left-rail-row-ghost",
            "settings-left-rail-row-notes",
        ],
        "the list's order, then the unlisted left view in the rail's own order",
    );
    for hook in [
        "settings-left-rail-not-loaded-ghost",
        "settings-left-rail-unticked-notes",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered no mark"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-left-rail-empty",
            "settings-left-rail-unticked-ghost",
            "settings-left-rail-not-loaded-notes",
            "settings-rail-unticked-tasks",
            "settings-rail-not-loaded-ghost",
        ],
        "each mark on its own row alone, and none on the right's rows",
    );
}

/// Nothing to list on the left (left-rail spec): the page says so
/// in one muted line under the left switch, and lays no left card.
#[gpui::test]
fn the_side_panel_page_says_so_when_no_left_section_stands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let mut page = side_panel_page_over(&shell, cx);
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-switch",
            "settings-rail-list",
            "settings-left-rail-switch",
            "settings-left-rail-empty",
        ],
        "the left's empty line under its switch, the right's cards untouched above",
    );
    assert_no_hook(
        &mut page,
        &["settings-left-rail-list"],
        "no left card without a row",
    );
}

/// The shell's one read for the page (rail-settings RT3): the
/// running list, the registry's views, and the open channels. With
/// the list unset every standing section is a row in today's
/// order, ticked.
#[gpui::test]
fn the_shell_lists_the_rail_s_sections_for_the_side_panel_page(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let rows = cx.update(|cx| shell.read(cx).rail_setting_rows(PanelSeat::RightRail));
    assert_eq!(
        rows.iter()
            .map(|row| (row.address.as_str(), row.label.as_str()))
            .collect::<Vec<_>>(),
        [
            ("tasks", "Tasks"),
            ("toolkit/build", "build"),
            ("toolkit/zz-sentinel", "zz-sentinel"),
        ],
        "today's order: the view, then the channels in creation order, the fixture's sentinel last"
    );
    assert!(
        rows.iter().all(|row| row.ticked && row.loaded),
        "an unset list ticks every standing section"
    );
}

/// The shell's per-rail read for the page (left-rail spec, RT3's
/// shape): the left rail's rows list the left view alone, by its
/// title; the right's list its view and its channels. A rail's
/// rows never cross to the other's list.
#[gpui::test]
fn the_shell_lists_each_rail_s_sections_for_its_own_list(cx: &mut gpui::TestAppContext) {
    fn pairs(rows: &[RailSettingRow]) -> Vec<(&str, &str)> {
        rows.iter()
            .map(|row| (row.address.as_str(), row.label.as_str()))
            .collect()
    }
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let (left, right) = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.rail_setting_rows(PanelSeat::LeftRail),
            shell.rail_setting_rows(PanelSeat::RightRail),
        )
    });
    assert_eq!(pairs(&left), [("notes", "Notes")], "the left rail's row");
    assert_eq!(
        pairs(&right),
        [
            ("tasks", "Tasks"),
            ("toolkit/build", "build"),
            ("toolkit/zz-sentinel", "zz-sentinel"),
        ],
        "the right rail's rows: its view, then its channels"
    );
}

/// The page's rows with the list unset (rail-settings RT3): one
/// row per standing section in page order, each carrying its
/// toggle and its Up and Down; nothing unticked, nothing not
/// loaded, and no empty line.
#[gpui::test]
fn the_side_panel_page_lists_the_rail_s_rows_in_page_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let mut page = side_panel_page_over(&shell, cx);

    page.debug_bounds("settings-rail-list")
        .expect("the list card");
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-row-tasks",
            "settings-rail-row-toolkit/build",
            "settings-rail-row-toolkit/zz-sentinel",
        ],
        "today's order, a row per standing section",
    );
    for hook in [
        "settings-rail-up-tasks",
        "settings-rail-down-tasks",
        "settings-rail-up-toolkit/build",
        "settings-rail-down-toolkit/build",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered no button"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-rail-empty",
            "settings-rail-unticked-tasks",
            "settings-rail-not-loaded-toolkit/build",
        ],
        "an unset list ticks and loads every row",
    );
}

/// A set list on the page (rail-settings RT3): the list's order
/// with a not-loaded row in its place, then the sections the list
/// leaves out, unticked. Each mark stands on its own kind of row
/// alone.
#[gpui::test]
fn a_set_list_marks_its_unticked_and_not_loaded_rows(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections =
                Some(section_list(&["ghost/panel", "toolkit/build"]));
        });
    });
    let mut page = side_panel_page_over(&shell, cx);

    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-row-ghost/panel",
            "settings-rail-row-toolkit/build",
            "settings-rail-row-tasks",
            "settings-rail-row-toolkit/zz-sentinel",
        ],
        "the list's order, then the unlisted sections in the rail's own order",
    );
    for hook in [
        "settings-rail-not-loaded-ghost/panel",
        "settings-rail-unticked-tasks",
        "settings-rail-unticked-toolkit/zz-sentinel",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered nothing"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-rail-empty",
            "settings-rail-unticked-ghost/panel",
            "settings-rail-unticked-toolkit/build",
            "settings-rail-not-loaded-tasks",
            "settings-rail-not-loaded-toolkit/build",
        ],
        "a mark stands on its own kind of row alone",
    );
}

/// Nothing to list (rail-settings RT3): the page says so in one
/// muted line under the switch, and lays no card.
#[gpui::test]
fn the_side_panel_page_says_so_when_no_section_stands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("rail-page-empty");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    let mut page = side_panel_page_over(&shell, cx);

    page.debug_bounds("settings-rail-switch")
        .expect("the switch stands, whatever the list holds");
    page.debug_bounds("settings-rail-empty")
        .expect("the empty line");
    assert_no_hook(&mut page, &["settings-rail-list"], "no card without a row");
}

// --- the left rail's two gap lines (left-rail spec) ---

/// Nothing is said for the left rail before the registry's first
/// report (left-rail spec): the left memo latches on the report
/// the right's does, and a set left list is silent until then.
#[gpui::test]
fn nothing_is_said_for_the_left_rail_before_the_registry_reports(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_views_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = Some(section_list(&["ghost"]));
            assert!(
                shell.panel_views.is_empty(),
                "the registry has not reported"
            );
            assert!(
                shell.note_left_rail_sections().is_empty(),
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
            shell.panel_views.iter().any(|view| view.id == "notes")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "the report latched, and the gaps are news"
                );
            });
        });
}

/// A listed left id nothing stands behind costs the left line once,
/// and a standing left view the list leaves out costs its line
/// beside it (left-rail spec): both on the first evaluation, in
/// that order, and neither again.
#[gpui::test]
fn a_listed_left_id_nothing_stands_behind_costs_the_left_line_once(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.left_rail_sections = Some(section_list(&["ghost"]));
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "the not standing line, then the not listed line"
                );
                assert!(
                    shell.note_left_rail_sections().is_empty(),
                    "the next evaluation is quiet"
                );
            });
        });
}

/// The two rails' lines name their own sections (left-rail spec):
/// with both lists set, each rail's lines name its own views and
/// channels alone, and the right's are RS3's, byte-identical.
#[gpui::test]
fn the_two_rails_lines_name_their_own_sections(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["toolkit/build", "ghost-right"]));
                shell.config.left_rail_sections = Some(section_list(&["ghost-left"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost-right\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the right's lines: its view, its channels, its ghost, and never the left view"
                );
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost-left\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "the left's lines: its view and its ghost, and never a right view or a channel"
                );
            });
        });
}

/// The left lines are said whatever the left gate says (left-rail
/// spec): the gate off and a set left list still say the lines once.
#[gpui::test]
fn the_left_lines_are_said_whatever_the_left_gate_says(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(!shell.config.left_rail_enabled, "the gate stands off");
                shell.config.left_rail_sections = Some(section_list(&["ghost"]));
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "said with the gate off"
                );
                assert!(
                    shell.note_left_rail_sections().is_empty(),
                    "and once"
                );
            });
        });
}

// --- the left rail stands (left-rail spec) ---

/// Each rail lays at exactly its container's width: with the right
/// rail alone the column is the root's width less 280, and with the
/// left rail on the rail is 280 px from the root's left edge and
/// the column takes the rest. Both are `flex_none()`, so the flex
/// row shrinks neither under the width the docs promise. The
/// measurement of the width finding, read first on the right rail,
/// the one that laid narrower.
#[gpui::test]
fn each_rail_lays_at_its_container_s_width(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        column.origin.x, root.origin.x,
        "no left rail: the column begins at the root's left edge: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(280.),
        "with the right rail alone the column is the root's width less 280: {column:?} in {root:?}"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = false;
            shell.config.left_rail_enabled = true;
        });
    });
    draw_a_frame(&mut visual);
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        left.origin.x, root.origin.x,
        "the left rail begins at the root's left edge: {left:?} in {root:?}"
    );
    assert_eq!(
        left.size.width,
        px(280.),
        "the left rail lays at its container's width: {left:?}"
    );
    assert_eq!(
        column.origin.x,
        root.origin.x + px(280.),
        "the column begins at the standing left rail's width: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(280.),
        "and takes the rest: {column:?}"
    );
}

/// With the left rail on and the right gate off, the column stands
/// right of the rail, the left view paints inside it, and no
/// channel paints there.
#[gpui::test]
fn with_the_left_rail_on_the_column_stands_right_of_the_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        left.origin.x, root.origin.x,
        "the rail at the root's left edge"
    );
    assert_eq!(left.size.width, px(280.), "280 px wide: {left:?}");
    assert_eq!(
        column.origin.x,
        root.origin.x + px(280.),
        "the column begins 280 px into the root: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(280.),
        "and is the root's width less 280: {column:?}"
    );
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("the left view painted");
    assert!(
        inside(notes, left),
        "the left view paints inside the left rail: {notes:?} in {left:?}"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_none(),
        "the right gate is off: the right view paints nowhere"
    );
    for selector in ["output-channel-build", "output-channel-zz-sentinel"] {
        assert!(
            visual.debug_bounds(selector).is_none(),
            "no channel paints on the left rail: {selector}"
        );
    }
}

/// With both gates on, both rails stand and the column sits between
/// them: `notes` left of it, `tasks` and its channel right of it.
#[gpui::test]
fn with_both_rails_on_the_column_stands_between_them(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(left.size.width, px(280.), "the left rail: {left:?}");
    assert_eq!(
        column.origin.x,
        root.origin.x + px(280.),
        "the column begins after the left rail: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(560.),
        "the root's width less 280 at each end: {column:?}"
    );
    let column_right = column.origin.x + column.size.width;
    assert_eq!(
        root.origin.x + root.size.width - column_right,
        px(280.),
        "the right rail lays at 280 too"
    );
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("the left view painted");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the right view painted");
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the channel painted");
    assert!(
        notes.origin.x + notes.size.width <= column.origin.x,
        "notes stands left of the column: {notes:?} {column:?}"
    );
    for (selector, bounds) in [("panel-view-tasks", tasks), ("output-channel-build", build)] {
        assert!(
            bounds.origin.x >= column_right,
            "{selector} stands right of the column: {bounds:?} {column:?}"
        );
    }
}

/// With the right rail alone the tree is what it was before the
/// left rail: the column at the root's left edge, both sections
/// right of it and the channel below the view, and the left view
/// nowhere. The regression guard.
#[gpui::test]
fn with_the_right_rail_alone_the_tree_is_today_s(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let view = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let channel = visual
        .debug_bounds("output-channel-build")
        .expect("the channel section painted");
    assert_eq!(column.origin.x, root.origin.x, "no rail left of the column");
    assert!(
        column.size.width < root.size.width,
        "the rail takes its width from the column: {column:?} inside {root:?}"
    );
    let rail_left = column.origin.x + column.size.width;
    assert!(
        view.origin.x >= rail_left && channel.origin.x >= rail_left,
        "both sections stand in the rail, right of the column: {view:?} {channel:?} {column:?}"
    );
    assert!(
        channel.origin.y >= view.origin.y + view.size.height,
        "the channel section lays out below the view section: {channel:?} under {view:?}"
    );
    assert!(
        visual.debug_bounds("panel-rail-left").is_none(),
        "the left gate is off: no left rail"
    );
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "the left view paints nowhere"
    );
}

/// With the left gate off a left view paints nowhere while its
/// seat, its content, and its place in the ask stand; the gate
/// back on paints it again.
#[gpui::test]
fn with_the_left_gate_off_a_left_view_paints_nowhere_and_keeps_its_seat(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut visual = draw_rail_probe(&shell, cx);
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "the gate off: the left view paints nowhere"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell.panel_views.iter().any(|view| view.id == "notes"),
            "its seat stands: {:?}",
            shell.panel_views
        );
        assert!(
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "notes"),
            "its content stands"
        );
        assert!(
            shell.panel_rail.due_views().contains(&"notes".to_owned()),
            "the ask still names it"
        );
    });
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-notes").is_some(),
        "the gate back on paints it again"
    );
}

/// With the left gate off, the left list changes nothing in the
/// composition: a set list under the gate off is the gate-off tree.
#[gpui::test]
fn with_the_left_gate_off_the_left_list_changes_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(column, root, "gate off: the column is the whole root");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = Some(vec!["ghost".to_owned()]);
        });
    });
    draw_a_frame(&mut visual);
    assert_eq!(
        visual.debug_bounds("probe-column"),
        Some(column),
        "the list under the gate off moves nothing"
    );
    assert!(
        visual.debug_bounds("panel-rail-left").is_none(),
        "no left rail"
    );
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "and no left view"
    );
}

/// A field on the left rail paints there and loses the keyboard
/// with its gate: CTL4's rule one rail over. The field's selector
/// resolves inside the left rail's bounds; the gate switched off
/// between frames leaves no field holding the keyboard; back on,
/// the field and its text return.
#[gpui::test]
fn a_field_on_the_left_rail_paints_and_loses_the_keyboard_with_the_gate(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_seated_view(cx, "left-rail", ASKING_VIEW);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    let mut visual = draw_rail_probe_rooted(&shell, cx);
    let key = field_key();
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    assert!(
        inside(frame, left),
        "the field paints inside the left rail: {frame:?} in {left:?}"
    );
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "the click gives the field the keyboard"
    );

    // The gate off between frames: the left rail leaves.
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-search").is_none(),
        "the left rail left"
    );
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "the keyboard went with the rail"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    draw_a_frame(&mut visual);
    assert!(section_paints(&mut visual), "the left rail is back");
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some("bra".to_owned()),
            "with its text"
        );
    });
}

/// A view paints exactly when its rail's gate is on and that
/// rail's order names it: each rail's gate and list are its own.
#[gpui::test]
fn view_paints_reads_each_rail_s_gate_and_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let paints = |cx: &mut gpui::TestAppContext, view: &str| {
        cx.update(|cx| shell.read(cx).view_paints(view))
    };
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
        });
    });
    assert!(
        paints(cx, "notes") && paints(cx, "tasks"),
        "both gates on: both paint"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    assert!(!paints(cx, "notes"), "the left gate off: notes does not");
    assert!(paints(cx, "tasks"), "and tasks does");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.left_rail_sections = Some(Vec::new());
        });
    });
    assert!(!paints(cx, "notes"), "the left list empty: notes does not");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = None;
            shell.config.panel_rail_sections = Some(Vec::new());
        });
    });
    assert!(!paints(cx, "tasks"), "the right list empty: tasks does not");
    assert!(paints(cx, "notes"), "and notes does");
}

/// A Panel standing on the left rail alone reads as paintable
/// behind the left gate (panel-float, the both-rails note): its
/// reveal flashes its member instead of falling back to a float,
/// though the right gate is off.
#[gpui::test]
fn a_summon_reads_a_left_rail_panel_as_paintable_behind_its_own_gate(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = false;
        });
    });
    let decision = cx.update(|cx| {
        let shell = shell.read(cx);
        let panel = shell
            .panels
            .row("toolkit")
            .expect("the auto-Panel stands")
            .clone();
        shell.summon_decision(&panel)
    });
    assert_eq!(
        decision,
        Summon::Flash(vec!["notes".to_owned()]),
        "the left member would paint, so the reveal flashes it"
    );
}

/// A floating window gathers the left rail's members as it does
/// the right's (panel-float, the both-rails note): once the Panel
/// floats, its left view paints in the window and no longer in
/// the left rail.
#[gpui::test]
fn a_floating_window_gathers_the_left_rail_s_members(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
            shell.pop_out("toolkit", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("the left member paints in the window");
    assert!(
        !inside(notes, left),
        "and no longer in the left rail: {notes:?} in {left:?}"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_some(),
        "the right member paints in the window, as before"
    );
}

/// The reveal's scroll answers the rail (panel-float, the
/// both-rails note): the first member among the rails' painted
/// children names its rail, the left read first; a rail whose gate
/// is off contributes nothing.
#[gpui::test]
fn reveal_scroll_index_names_the_rail_it_scrolls(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).reveal_scroll_index("toolkit")),
        Some((PanelSeat::LeftRail, 0)),
        "both gates on: the left rail's first member"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    assert_eq!(
        cx.update(|cx| shell.read(cx).reveal_scroll_index("toolkit")),
        Some((PanelSeat::RightRail, 0)),
        "the left gate off: the right rail's"
    );
}

/// The surface pin (output-channels spec): with the gate on, one
/// registered view and one channel, the channel's section lays
/// out below the view's, both in the rail beside the column.
#[gpui::test]
fn the_channel_section_lays_out_below_the_view_section(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let view = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let channel = visual
        .debug_bounds("output-channel-build")
        .expect("the channel section painted");
    assert!(
        column.size.width < root.size.width,
        "the rail takes its width from the column: {column:?} inside {root:?}"
    );
    let rail_left = column.origin.x + column.size.width;
    assert!(
        view.origin.x >= rail_left && channel.origin.x >= rail_left,
        "both sections stand in the rail, right of the column: {view:?} {channel:?} {column:?}"
    );
    assert!(
        channel.origin.y >= view.origin.y + view.size.height,
        "the channel section lays out below the view section: {channel:?} under {view:?}"
    );
}

/// Each line is one row of plain wrapping text, in order, inside
/// its section: a line longer than the rail is wide wraps to a
/// taller row instead of running past the rail.
#[gpui::test]
fn a_channel_line_wraps_inside_the_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "local wide = d.output('wide')\n\
                 wide:line('short')\n\
                 wide:line(string.rep('w', 300))\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let section = visual
        .debug_bounds("output-channel-wide")
        .expect("the section painted");
    let short = visual
        .debug_bounds("output-line-wide-0")
        .expect("the first line painted");
    let long = visual
        .debug_bounds("output-line-wide-1")
        .expect("the second line painted");
    assert!(
        long.origin.y >= short.origin.y + short.size.height,
        "the lines lay out in order, one row each: {long:?} under {short:?}"
    );
    assert!(
        long.size.height > short.size.height,
        "a line past the rail's width wraps to a taller row: {long:?} vs {short:?}"
    );
    for row in [short, long] {
        assert!(
            row.origin.x >= section.origin.x
                && row.origin.x + row.size.width <= section.origin.x + section.size.width,
            "a row stays inside its section: {row:?} in {section:?}"
        );
    }
}

/// With the gate off (output-channels spec), `rail_column`
/// returns the column unchanged — the early return — so no
/// section paints, while the channels keep accumulating
/// host-side.
#[gpui::test]
fn with_the_rail_off_the_column_passes_through_unchanged(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        column, root,
        "gate off: the column comes back as the whole root"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_none(),
        "no view section paints"
    );
    assert!(
        visual.debug_bounds("output-channel-build").is_none(),
        "no channel section paints"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(!shell.config.panel_rail_enabled, "the gate stands off");
        assert_eq!(
            output_lines(shell, "toolkit", "build"),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned()
            ]),
            "the lines accumulated host-side anyway"
        );
    });
}
