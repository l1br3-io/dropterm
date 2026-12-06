use super::*;
// --- floating Panels (panel-float, PF4) ---

/// A Shell over the `toolkit` plugin, whose `search` view carries
/// the one field `q` and names the Panel `review`; drained until
/// the answer lands, the rail's gate on.
fn shell_with_a_field_in_a_panel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let script = format!(
        "d.panel_view('search', {{ container = 'right-rail', title = 'Search', panel = 'review' }}, function()\n\
             return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let (shell, _plugins) = shell_over_output_plugins(&[("toolkit", &script)], cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_rail
            .sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .iter()
            .any(|section| section.id == "search")),
        "the view's answer lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    shell
}

/// The rail's three sections' bounds in the last frame.
fn three_sections(visual: &mut gpui::VisualTestContext) -> Vec<gpui::Bounds<gpui::Pixels>> {
    ["panel-view-tasks", "panel-view-notes", "panel-view-loose"]
        .map(|selector| {
            visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} painted"))
        })
        .to_vec()
}

/// Move the pointer onto `selector`'s center, and paint what
/// follows: two frames, since the hover's notify repaints.
fn hover(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    visual.simulate_mouse_move(bounds.center(), None, gpui::Modifiers::default());
    visual.run_until_parked();
    draw_a_frame(visual);
    draw_a_frame(visual);
}

/// Every Panel is docked at construction (ruling 10), the Panels
/// that stand are the declared one and the loose view's auto-Panel,
/// and the rail shows every view with no icon until a hover.
#[gpui::test]
fn nothing_floats_at_construction_and_the_rail_shows_every_view(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        let ids: Vec<&str> = shell
            .panels
            .rows()
            .iter()
            .map(|row| row.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["review", "walk"],
            "the declared, and the auto-Panel"
        );
        let review = shell.panels.row("review").expect("review stands");
        assert_eq!(review.title, "review", "a bare Panel, titled by its id");
        assert_eq!(review.members.len(), 2, "tasks and notes");
        assert!(shell.floating.is_empty(), "every Panel is docked");
    });
    let mut visual = draw_float_probe(&shell, cx);
    for selector in ["panel-view-tasks", "panel-view-notes", "panel-view-loose"] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "{selector} paints in the rail"
        );
    }
    assert!(visual.debug_bounds("panel-float-review").is_none());
    assert!(
        visual.debug_bounds("panel-pop-out-tasks").is_none(),
        "no pointer over the section, no icon"
    );
}

/// The pop-out icon stands on its section's title row while the
/// pointer is over that section alone, and takes no space (the
/// spec's open question 10).
#[gpui::test]
fn the_pop_out_icon_paints_only_while_its_section_is_hovered_and_nothing_moves(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    let before = three_sections(&mut visual);
    hover(&mut visual, "panel-view-tasks");
    let icon = visual
        .debug_bounds("panel-pop-out-tasks")
        .expect("the icon paints under the pointer");
    let after = three_sections(&mut visual);
    assert_eq!(before, after, "no section's bounds move");
    assert!(
        inside(icon, after[0]),
        "the icon stands on its section: {icon:?} in {:?}",
        after[0]
    );
    assert!(
        visual.debug_bounds("panel-pop-out-notes").is_none(),
        "and on no other section"
    );
    hover(&mut visual, "probe-column");
    assert!(
        visual.debug_bounds("panel-pop-out-tasks").is_none(),
        "the icon leaves with the pointer"
    );
}

/// The icon's press floats the whole Panel: its members leave the
/// rail while the rail's state keeps their content and the ask
/// still names them, the loose view stays, and a window paints at
/// the anchor with the two in order and the dock button, whose
/// press returns both where they stood.
#[gpui::test]
fn the_icon_s_press_floats_the_panel_and_the_dock_button_returns_it(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    let before = three_sections(&mut visual);
    hover(&mut visual, "panel-view-tasks");
    click_selector(&mut visual, "panel-pop-out-tasks");
    draw_a_frame(&mut visual);
    draw_a_frame(&mut visual);
    assert!(floats(cx, &shell, "review"), "the press floats the Panel");

    let window = visual
        .debug_bounds("panel-float-review")
        .expect("the window paints");
    assert_eq!(
        (
            window.origin.x,
            window.origin.y,
            window.size.width,
            window.size.height
        ),
        (px(504.), px(48.), px(480.), px(320.)),
        "at the anchor, 16 in from the right of the 1000-wide window and 48 down: {window:?}"
    );
    let loose = visual
        .debug_bounds("panel-view-loose")
        .expect("the loose view still paints in the rail");
    assert_eq!(
        loose.origin.y, before[0].origin.y,
        "the two members take no room in the rail: the loose view lays where the first did: {loose:?}"
    );
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("tasks paints in the window");
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("notes paints in the window");
    assert!(
        inside(tasks, window) && inside(notes, window),
        "both members inside the window: {tasks:?} {notes:?} in {window:?}"
    );
    assert!(
        notes.origin.y >= tasks.origin.y + tasks.size.height,
        "Tasks above Notes: {tasks:?} {notes:?}"
    );
    let dock = visual
        .debug_bounds("panel-float-dock-review")
        .expect("the dock button paints");
    assert!(
        inside(dock, window),
        "the dock button inside the window: {dock:?}"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell.panel_rail.has_content("tasks") && shell.panel_rail.has_content("notes"),
            "the rail's state keeps their content"
        );
        let asked = shell.panel_rail.due_views();
        assert!(
            asked.iter().any(|view| view == "tasks") && asked.iter().any(|view| view == "notes"),
            "and the ask still names them: {asked:?}"
        );
    });

    click_selector(&mut visual, "panel-float-dock-review");
    draw_a_frame(&mut visual);
    draw_a_frame(&mut visual);
    assert!(
        cx.update(|cx| shell.read(cx).floating.is_empty()),
        "the dock button docks it"
    );
    assert_eq!(
        three_sections(&mut visual),
        before,
        "both sections stand in the rail where they stood"
    );
}

/// A row press inside the window reaches the owner as the rail's
/// own does: the `slot-event` is unchanged.
#[gpui::test]
fn a_row_press_inside_the_window_reaches_the_owner_as_the_rail_s_does(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-float-review").is_some(),
        "the window paints"
    );
    // A row carries an element id and no debug selector (the
    // standing pins reach the owner through `panel_row_pressed`);
    // the row is its section's last child, so a point just above
    // the section's bottom edge lands on it.
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("tasks paints in the window");
    visual.simulate_click(
        gpui::point(
            tasks.origin.x + tasks.size.width / 2.,
            tasks.origin.y + tasks.size.height - px(4.),
        ),
        gpui::Modifiers::default(),
    );
    visual.run_until_parked();
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "neighbor", "woke-1"
        )),
        "the wake behind the click is served"
    );
    let heard: Vec<String> = cx.update(|cx| {
        output_seats(shell.read(cx))
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| name.starts_with("saw-press"))
            .collect()
    });
    assert_eq!(
        heard,
        vec!["saw-press-0".to_owned()],
        "the row's press carries its element id, the rail's own event"
    );
}

/// The two gap lines and the Side panel page's rows are the same
/// with a member floating as with it docked (decision 11, success
/// criterion 13): both read the unfiltered order.
#[gpui::test]
fn the_gap_lines_and_the_side_panel_page_do_not_change_when_a_panel_floats(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["loose", "ghost"]));
        });
    });
    let gap_lines = |shell: &Shell| {
        let mut lines = Vec::new();
        with_rail_order(shell, |order| {
            let mut notices = RailSectionNotices::default();
            notices.note_registry_report();
            lines = notices.note(order);
        });
        lines
    };
    let (docked, rows_docked) = cx.update(|cx| {
        let shell_ref = shell.read(cx);
        (
            gap_lines(shell_ref),
            shell_ref.rail_setting_rows(PanelSeat::RightRail),
        )
    });
    assert_eq!(docked.len(), 2, "a gap line each: {docked:?}");
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    let (floating, rows_floating) = cx.update(|cx| {
        let shell_ref = shell.read(cx);
        (
            gap_lines(shell_ref),
            shell_ref.rail_setting_rows(PanelSeat::RightRail),
        )
    });
    assert_eq!(docked, floating, "the two gap lines do not change");
    assert_eq!(
        rows_docked, rows_floating,
        "the Side panel page's rows are the same"
    );
}

/// A focused field whose view floats keeps the keyboard (the
/// window claims no focus, decision 12), and one whose view
/// neither floats nor paints hands it on.
#[gpui::test]
fn a_focused_field_whose_view_floats_keeps_the_keyboard_and_one_that_paints_nowhere_hands_it_on(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_field_in_a_panel(cx);
    let mut visual = float_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    assert_eq!(holder(&mut visual, &shell), "q");

    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-float-review").is_some(),
        "the view paints in the window"
    );
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "a focused field whose view floats keeps the keyboard"
    );

    // Docked while the rail's gate is off, the view paints nowhere.
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    cx.update(|cx| shell.update(cx, |shell, cx| shell.dock_panel("review", cx)));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-search").is_none(),
        "the view paints nowhere"
    );
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "and hands the keyboard on"
    );
}

/// The floating layer is its own `if` between the band and the
/// dialog (decision 11), so the palette and every dialog cover it,
/// and it stands outside the palette's `else if` chain: a Panel
/// stays under a palette the way the rail does.
#[test]
fn the_floating_layer_sits_between_the_band_and_the_dialog() {
    let source = include_str!("../../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let render = production
        .split("impl gpui::Render for Shell {\n")
        .nth(1)
        .expect("the Shell's render")
        .split("\nimpl Shell {\n")
        .next()
        .expect("the render's own");
    let band = render
        .find("        band = self.slide(band);\n")
        .expect("the slid band");
    let floating = render
        .find("            band = self.floating_overlay(band, cx);\n")
        .expect("the floating layer stands");
    let dialog = render
        .find("            band = self.dialog_overlay(band);\n")
        .expect("the dialog layer");
    let palette = render
        .find("            band = self.palette_overlay(band);\n")
        .expect("the palette layer");
    assert!(
        band < floating && floating < dialog && dialog < palette,
        "band, then the floating layer, then the dialog, then the palette"
    );
    assert_eq!(
        render[band..floating].trim(),
        "band = self.slide(band);\n        if !self.floating.is_empty() {",
        "the floating layer is its own `if`, on the slid band, on anything floating"
    );
    assert_eq!(
        render[floating..dialog].trim(),
        "band = self.floating_overlay(band, cx);\n        }\n        if self.dialog.is_some() {",
        "and it closes before the dialog's `if`: not in the palette's `else if` chain"
    );
}

/// A views report that brings the views back leaves the Panel
/// floating (decision 5); a report, or a sweep, that takes its
/// last member removes it (ruling 9); `reset_show_watch` leaves it
/// floating (ruling 22).
#[gpui::test]
fn a_floating_panel_stays_through_a_report_that_keeps_a_member_and_leaves_with_the_last(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let rows = cx.update(|cx| shell.read(cx).panel_views.clone());
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.note_panel_views(rows, cx);
        });
    });
    assert!(
        floats(cx, &shell, "review"),
        "the same rows again leave it floating"
    );
    cx.update(|cx| reset_show_watch(cx, &shell));
    assert!(
        floats(cx, &shell, "review"),
        "and so does the drop-down's hide and show"
    );

    // A sweep alone takes no member while the views stand.
    cx.update(|cx| shell.update(cx, |shell, _| shell.sweep_output_channels()));
    assert!(floats(cx, &shell, "review"));
    // The report that takes the last member.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.note_panel_views(Vec::new(), cx)));
    assert!(
        !floats(cx, &shell, "review"),
        "it leaves with its last member"
    );

    // A channel's Panel, floated, leaves with the sweep that takes it.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.open_output_channel("walk", "log", Some("review".to_owned()));
            shell.pop_out("review", cx);
        });
    });
    assert!(
        floats(cx, &shell, "review"),
        "the channel keeps it standing"
    );
    // The plugin leaves the scan, as a rescan sees: the sweep
    // that drops its channel drops the Panel.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.plugin_manifests.retain(|plugin| plugin.id != "walk");
            shell.sweep_output_channels();
        });
    });
    assert!(
        !floats(cx, &shell, "review"),
        "and the sweep that drops the channel drops the Panel"
    );
}

/// A declared Panel with no member, floated, shows the Kit's empty
/// state and its line (decision 10, the spec's open question 12).
#[gpui::test]
fn a_declared_memberless_panel_floated_shows_the_empty_state(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("panel-float-empty");
    let root = dir.0.join("plugins");
    let inbox = root.join("inbox");
    std::fs::create_dir_all(&inbox).expect("the plugin dir");
    std::fs::write(
        inbox.join("plugin.json"),
        r#"{ "activation": ["on_startup"], "panels": [{ "id": "inbox", "title": "Inbox" }] }"#,
    )
    .expect("the manifest writes");
    std::fs::write(inbox.join("plugin.lua"), "local d = require('dropterm')")
        .expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(root, cx);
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
        drain_until(cx, &shell, |shell| shell
            .panels
            .row("inbox")
            .is_some_and(|row| row.declared && row.members.is_empty())),
        "the declared Panel stands from its manifest, with no member"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("inbox", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    let window = visual
        .debug_bounds("panel-float-inbox")
        .expect("the window paints");
    assert!(
        visual.debug_bounds("panel-float-content-inbox").is_some()
            && visual
                .debug_bounds("panel-float-empty-inbox")
                .is_some_and(|empty| inside(empty, window)),
        "the content area shows the empty state inside the window"
    );
}
// --- a floating window drags, resizes, raises, and is remembered
// (panel-float, PF5) ---

/// A Shell over the `walk` and `neighbor` plugins and no state
/// file.
fn shell_with_a_panel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (dir, root) = panel_plugins("panel-float");
    keep_scratch(dir);
    shell_over_panel_plugins(&root, &absent_panels_state(), cx)
}

/// Whether a header drag is armed.
fn drag_armed(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> bool {
    cx.update(|cx| shell.read(cx).floating.drag().is_some())
}

/// A header press, moves, and a release move the window by the
/// pointer's travel; the release writes `panels.ron` once, with
/// the entry and the bands; the other window never moves.
#[gpui::test]
fn a_header_drag_moves_the_window_and_its_release_writes_the_file_once(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-float-drag");
    let (dir, root) = panel_plugins("panel-float-drag");
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let review = xywh(&mut visual, "panel-float-review");
    let walk = xywh(&mut visual, "panel-float-walk");
    assert_eq!(
        (walk.0, walk.1),
        (px(480.), px(72.)),
        "the second first float, one cascade step in"
    );

    let press = gpui::point(walk.0 + px(100.), walk.1 + px(10.));
    left_down(&mut visual, press);
    assert!(drag_armed(cx, &shell), "the header's press arms the drag");
    let mid = gpui::point(press.x + px(30.), press.y + px(40.));
    left_move(&mut visual, mid);
    assert_eq!(
        (
            xywh(&mut visual, "panel-float-walk").0,
            xywh(&mut visual, "panel-float-walk").1
        ),
        (walk.0 + px(30.), walk.1 + px(40.)),
        "moves with no release move the window by the pointer's travel"
    );
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        review,
        "one window's drag never moves another"
    );
    assert!(!state.exists(), "and write nothing");

    left_up(&mut visual, mid);
    assert!(!drag_armed(cx, &shell), "the release ends the drag");
    assert!(
        !state.exists(),
        "the release queues the write; the tick performs it"
    );
    pump_panels(&shell, cx);
    let written = written_file(&state);
    assert_eq!(
        written.panels.get("walk").copied(),
        Some(crate::panels::PanelBounds {
            x: 510.,
            y: 112.,
            w: 480.,
            h: 320.
        }),
        "the entry, as the window stands"
    );
    assert_eq!(
        written.panels.len(),
        1,
        "the window that did not move is not written"
    );
    assert!(
        !written.bands.is_empty(),
        "and the bands ride the same file: {:?}",
        written.bands
    );
    let first = modified(&state);
    pump_panels(&shell, cx);
    assert_eq!(
        modified(&state),
        first,
        "nothing pending after it: no second write"
    );
}

/// A press on the dock button arms no drag: the Kit's Button stops
/// the press, and a press that slides off it is no click either.
#[gpui::test]
fn a_press_on_the_dock_button_arms_no_drag(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("walk", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    let before = xywh(&mut visual, "panel-float-walk");
    let dock = visual
        .debug_bounds("panel-float-dock-walk")
        .expect("the dock button paints");
    let press = dock.center();
    left_down(&mut visual, press);
    assert!(!drag_armed(cx, &shell), "the button's press arms nothing");
    let away = gpui::point(press.x - px(80.), press.y + px(60.));
    left_move(&mut visual, away);
    left_up(&mut visual, away);
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        before,
        "the window did not move"
    );
    assert!(
        floats(cx, &shell, "walk"),
        "and a press that slid off the button is no dock"
    );
}

/// The right edge's handle grows the width alone and the bottom
/// edge's the height alone, each clamped to the window's edge, and
/// each written at its release.
#[gpui::test]
fn the_right_edge_resizes_the_width_alone_and_the_bottom_edge_the_height_alone(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-float-resize");
    let (dir, root) = panel_plugins("panel-float-resize");
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    // One cascade step in, `walk` has the anchor's 16 px and its
    // own step of room to the right; at the anchor, the 16 alone.
    let (x, y, w, h) = xywh(&mut visual, "panel-float-walk");
    assert_eq!((x, y, w, h), (px(480.), px(72.), px(480.), px(320.)));

    // The right edge: the first move begins the drag where the
    // pointer stands; the next ones travel from there.
    let press = gpui::point(x + w - px(2.), y + px(100.));
    left_down(&mut visual, press);
    assert!(
        !drag_armed(cx, &shell),
        "a handle's press is no header drag"
    );
    left_move(&mut visual, gpui::point(press.x + px(10.), press.y));
    left_move(&mut visual, gpui::point(press.x + px(40.), press.y));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, w + px(30.), h),
        "the width alone, by the travel past the move that began the drag"
    );
    left_move(&mut visual, gpui::point(press.x + px(300.), press.y));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, px(520.), h),
        "and never past the drop-down's right edge: 1000 less the 480 it stands at"
    );
    assert!(!state.exists(), "a resize's moves write nothing");
    left_up(&mut visual, gpui::point(press.x + px(300.), press.y));
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("walk").copied(),
        Some(crate::panels::PanelBounds {
            x: 480.,
            y: 72.,
            w: 520.,
            h: 320.
        }),
        "written at its release"
    );

    // The bottom edge, from the window as it now stands.
    let (x, y, w, h) = xywh(&mut visual, "panel-float-walk");
    let press = gpui::point(x + px(100.), y + h - px(2.));
    left_down(&mut visual, press);
    left_move(&mut visual, gpui::point(press.x, press.y + px(10.)));
    left_move(&mut visual, gpui::point(press.x, press.y + px(60.)));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, w, h + px(50.)),
        "the height alone"
    );
    left_move(&mut visual, gpui::point(press.x, press.y - px(900.)));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, w, px(160.)),
        "and never under 160 tall"
    );
    left_up(&mut visual, gpui::point(press.x, press.y - px(900.)));
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("walk").copied(),
        Some(crate::panels::PanelBounds {
            x: 480.,
            y: 72.,
            w: 520.,
            h: 160.
        }),
        "written at its release"
    );
}

/// A press on the window behind brings it to the front, and still
/// reaches the row under the pointer.
#[gpui::test]
fn a_press_on_the_window_behind_brings_it_to_the_front_and_reaches_the_row(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let front = |cx: &mut gpui::TestAppContext| {
        cx.update(|cx| shell.read(cx).floating.floating().last().cloned())
    };
    assert_eq!(
        front(cx).as_deref(),
        Some("walk"),
        "the last floated stands in front"
    );
    // `review` stands at the anchor; `walk`, one step in, covers
    // all but its top and right strips. A press on `review`'s row
    // through the right strip reaches the window behind.
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("review's tasks section paints");
    let walk = visual
        .debug_bounds("panel-float-walk")
        .expect("walk paints");
    let press = gpui::point(
        tasks.origin.x + tasks.size.width - px(12.),
        tasks.origin.y + tasks.size.height - px(4.),
    );
    assert!(
        press.x >= walk.origin.x + walk.size.width,
        "the press stands clear of the front window: {press:?} against {walk:?}"
    );
    left_down(&mut visual, press);
    left_up(&mut visual, press);
    assert_eq!(
        front(cx).as_deref(),
        Some("review"),
        "the press brought it to the front"
    );
    wake_the_host(&shell, cx, 1);
    assert!(drain_until(&mut visual, &shell, |shell| channel_stands(
        shell, "neighbor", "woke-1"
    )));
    let heard: Vec<String> = cx.update(|cx| {
        output_seats(shell.read(cx))
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| name.starts_with("saw-press"))
            .collect()
    });
    assert_eq!(
        heard,
        vec!["saw-press-0".to_owned()],
        "and reached the row under the pointer"
    );
}

/// A Shell built over a file with a stored entry floats that Panel
/// at the stored bounds, and floats nothing at construction.
#[gpui::test]
fn a_shell_over_a_file_with_a_stored_entry_floats_that_panel_at_the_stored_bounds(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-float-stored");
    let stored = crate::panels::PanelBounds {
        x: 100.,
        y: 120.,
        w: 400.,
        h: 300.,
    };
    let file = crate::panels::PanelsFile {
        version: crate::panels::PANELS_VERSION,
        bands: std::collections::BTreeMap::new(),
        panels: std::collections::BTreeMap::from([("review".to_owned(), stored)]),
    };
    std::fs::write(&state, file.encode()).expect("the file writes");
    let (dir, root) = panel_plugins("panel-float-stored");
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    assert!(
        cx.update(|cx| shell.read(cx).floating.is_empty()),
        "every Panel is docked at construction, whatever the file remembers"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(100.), px(120.), px(400.), px(300.)),
        "at the stored bounds"
    );
}

/// A drag moves no focus and no drawer geometry: the active pane's
/// focus handle and the drop-down's inputs are the same before and
/// after, and the drawer's own drag never arms.
#[gpui::test]
fn a_drag_moves_no_focus_and_no_drawer_geometry(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("walk", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    let before = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.active_pane().map(|pane| pane.read(cx).focus_handle()),
            shell.inputs.geometry,
            shell
                .floating
                .live("walk", crate::panels::PanelSize { w: 1000., h: 800. }),
        )
    });
    drag_window(
        &mut visual,
        "panel-float-walk",
        gpui::point(px(100.), px(10.)),
        &[(60., 40.)],
    );
    let after = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.active_pane().map(|pane| pane.read(cx).focus_handle()),
            shell.inputs.geometry,
            shell
                .floating
                .live("walk", crate::panels::PanelSize { w: 1000., h: 800. }),
            shell.machine.drag.is_none(),
        )
    });
    assert_eq!(before.0, after.0, "the active pane's focus handle");
    assert_eq!(before.1, after.1, "the drawer's own geometry");
    assert_ne!(before.2, after.2, "while the window did move");
    assert!(after.3, "and the drawer's own drag never armed");
}
// --- the Panel rows, their chords, and the summon (panel-float, PF6) ---

/// The Panel rows of the shell's catalog, in catalog order.
fn catalog_panel_rows(
    cx: &mut gpui::TestAppContext,
    shell: &Entity<Shell>,
) -> Vec<dropterm::core::palette::Command> {
    cx.update(|cx| {
        shell
            .read(cx)
            .palette_catalog()
            .into_iter()
            .filter(|command| command.section == dropterm::core::palette::Section::PluginPanels)
            .collect()
    })
}

/// Whether `view`'s section wears the reveal ring, as the painters
/// read it.
fn wears(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, view: &str) -> bool {
    cx.update(|cx| shell.read(cx).section_flashes(view))
}

/// The catalog lists one row per standing Panel under `Plugin
/// panels`, titled with the Panel's title, unbound until bound, and
/// standing right after the script commands.
#[gpui::test]
fn the_catalog_lists_the_panel_rows_under_plugin_panels_after_the_script_commands(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let rows = catalog_panel_rows(cx, &shell);
    let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(ids, vec!["panel/review", "panel/walk"], "by Panel id");
    assert_eq!(
        labels,
        vec!["review", "Walk"],
        "the bare Panel by its id, the declared by its title"
    );
    assert!(
        rows.iter().all(|row| row.chord.is_none()),
        "unbound until the user binds one: {rows:?}"
    );
    for (row, panel) in rows.iter().zip(["review", "walk"]) {
        assert_eq!(
            row.verb,
            dropterm::core::palette::Verb::PanelSummon(panel.to_owned()),
            "the verb carries the Panel's own id"
        );
    }
    let catalog = cx.update(|cx| shell.read(cx).palette_catalog());
    let last_script = catalog
        .iter()
        .rposition(|command| command.section == dropterm::core::palette::Section::ScriptCommands)
        .expect("the script command stands");
    let first_panel = catalog
        .iter()
        .position(|command| command.section == dropterm::core::palette::Section::PluginPanels)
        .expect("the Panel rows stand");
    assert_eq!(
        first_panel,
        last_script + 1,
        "right after the script commands"
    );
}

/// A chord the user bound on `panel/<id>` shows on the row.
#[gpui::test]
fn a_bound_panel_row_shows_its_chord(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.custom_key_binds.insert(
                "panel/review".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![
                        dropterm::core::keybinds::ModifierName::Ctrl,
                        dropterm::core::keybinds::ModifierName::Alt,
                    ],
                    key: "R".to_owned(),
                },
            );
        });
    });
    let rows = catalog_panel_rows(cx, &shell);
    assert_eq!(rows[0].chord.as_deref(), Some("Ctrl + Alt + R"));
    assert_eq!(rows[1].chord, None, "the other row stays unbound");
}

/// A `reveal` pick with the rail on flashes the Panel's members
/// alone, in the resolver's order, and no section's bounds move;
/// the rail scrolls the first flashing member into view.
#[gpui::test]
fn a_reveal_pick_with_the_rail_on_flashes_the_members_alone_and_nothing_moves(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["loose", "notes", "tasks"]));
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let before = three_sections(&mut visual);
    assert_eq!(
        summon(cx, &shell, "review"),
        None,
        "a standing Panel costs no line"
    );
    assert_eq!(reveal_seat(cx, &shell).as_deref(), Some("review"));
    assert!(
        !floats(cx, &shell, "review"),
        "the rail could show it, so it floats not"
    );
    assert!(
        wears(cx, &shell, "tasks") && wears(cx, &shell, "notes"),
        "the members wear the ring"
    );
    assert!(!wears(cx, &shell, "loose"), "and no other section does");
    draw_a_frame(&mut visual);
    assert_eq!(
        three_sections(&mut visual),
        before,
        "no section's bounds move"
    );
    // The painted children are `loose`, `notes`, `tasks`; the
    // first flashing member is `notes`, the second child, in the
    // right rail.
    assert_eq!(
        cx.update(|cx| shell.read(cx).reveal_scroll_index("review")),
        Some((PanelSeat::RightRail, 1)),
        "the rail scrolls the first member into view"
    );
}

/// The ring is gone once the instant passes: the tick clears the
/// seat with the rest of its flashes.
#[gpui::test]
fn the_ring_is_gone_once_the_instant_passes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    summon(cx, &shell, "review");
    assert!(wears(cx, &shell, "tasks"));
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let until = &mut shell.reveal_flash.as_mut().expect("the seat stands").1;
            *until = Instant::now()
                .checked_sub(Duration::from_secs(1))
                .expect("now is more than a second past the epoch's clocks");
        });
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_reveal_flash));
    assert_eq!(reveal_seat(cx, &shell), None, "the seat clears");
    assert!(!wears(cx, &shell, "tasks"), "and the ring with it");
}

/// With the rail off, a `reveal` pick floats the Panel and the
/// config is unchanged, field for field (ruling 24).
#[gpui::test]
fn with_the_rail_off_a_reveal_pick_floats_the_panel_and_the_config_is_unchanged(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let before = cx.update(|cx| shell.read(cx).config.clone());
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    let gated = cx.update(|cx| shell.read(cx).config.clone());
    summon(cx, &shell, "review");
    assert!(
        floats(cx, &shell, "review"),
        "nothing could show it, so it floats"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and nothing flashes");
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        gated,
        "the config is unchanged, field for field"
    );
    assert_ne!(gated, before, "the fixture did turn the gate off");
}

/// The row toggles: a floating Panel's pick docks it, whatever its
/// act; a `float` Panel's pick floats it, the rail on or off.
#[gpui::test]
fn a_floating_panel_s_pick_docks_it_and_a_float_panel_s_pick_floats_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    summon(cx, &shell, "review");
    assert!(
        !floats(cx, &shell, "review"),
        "the pick docks a floating Panel"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and flashes nothing");

    summon(cx, &shell, "walk");
    assert!(
        floats(cx, &shell, "walk"),
        "a `float` Panel floats, the rail on"
    );
    summon(cx, &shell, "walk");
    assert!(!floats(cx, &shell, "walk"), "and its pick docks it again");

    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    summon(cx, &shell, "walk");
    assert!(
        floats(cx, &shell, "walk"),
        "the rail off, it floats the same"
    );
}

/// A row whose Panel is gone costs one line and moves nothing.
#[gpui::test]
fn a_row_whose_panel_is_gone_costs_one_line_and_moves_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    assert_eq!(
        summon(cx, &shell, "gone").as_deref(),
        Some("dropterm: panels: no panel 'gone' stands")
    );
    assert!(cx.update(|cx| shell.read(cx).floating.is_empty()));
    assert_eq!(reveal_seat(cx, &shell), None);
}

/// The chord's road: a `PanelSummon` the keyboard hands up lands in
/// `shell_verb`, whose arm is the summon, the funnel the pick rides
/// too (`palette::route` pins the pick's half).
#[gpui::test]
fn a_panel_summon_verb_reaches_the_summon_through_the_shell_verb_funnel(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(
                &crate::terminal::input::TermAction::PanelSummon("review".to_owned()),
                TabId(1),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        reveal_seat(cx, &shell).as_deref(),
        Some("review"),
        "the verb reached the summon"
    );
}

/// The numbered seat activates its own tab: seat 1 is the first
/// tab — 1-based, the registry labels' and the docs' contract —
/// and seat 3 the third. The dispatch once fed the 1-based slot
/// to the 0-based keybind helper, so every seat landed one tab
/// right of its own (the press the fold let through made it
/// visible).
#[gpui::test]
fn the_numbered_seat_activates_its_one_based_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "seat-one-based", 3);
    let mut visual = draw_float_probe(&shell, cx);
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(
                &crate::terminal::input::TermAction::ActivateTab(1),
                TabId(0),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.active_index()),
        0,
        "seat 1 activates the first tab"
    );
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(
                &crate::terminal::input::TermAction::ActivateTab(3),
                TabId(0),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.active_index()),
        2,
        "seat 3 activates the third tab"
    );
}

// --- the wake (panel-float, PF8) ---

/// A Shell over `wake_plugins`, drained past its boot report:
/// `inbox` stands declared and memberless, its plugin asleep, the
/// rail's gate on.
fn shell_over_a_sleeping_declarer(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (dir, root) = wake_plugins("panel-float-wake");
    keep_scratch(dir);
    shell_over_wake_plugins(&root, cx)
}

/// The ids parked on a wake, read off the shell.
fn parked(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Vec<String> {
    cx.update(|cx| shell.read(cx).pending_summons.keys().cloned().collect())
}

/// Hand the shell a views report carrying the rows it already
/// holds: a bare report's shape.
fn bare_report(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let views = shell.panel_views.clone();
            shell.note_panel_views(views, cx);
        });
    });
}

/// The summon of a declared, memberless Panel parks and wakes its
/// declarer; the report that follows performs the summon once, with
/// the view the declarer seated, and the report after performs
/// nothing.
#[gpui::test]
fn a_memberless_panel_s_summon_wakes_its_declarer_and_performs_once_at_the_report(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_sleeping_declarer(cx);
    assert_eq!(
        summon(cx, &shell, "inbox"),
        None,
        "a standing Panel costs no line"
    );
    assert_eq!(
        parked(cx, &shell),
        vec!["inbox".to_owned()],
        "parked on the wake"
    );
    assert!(
        !floats(cx, &shell, "inbox") && reveal_seat(cx, &shell).is_none(),
        "and nothing moves before the report"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.pending_summons.is_empty()),
        "the report that follows the wake performs the parked summon"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.panels.row("inbox").map(|row| row.members.len()),
            Some(1),
            "the declarer's view joined the Panel"
        );
    });
    // The view's content comes from the ask, which a paneless
    // shell has no pump to send: nothing paints yet, so `reveal`
    // falls back to floating (ruling 24). The float is the one
    // performance; a second would dock it.
    assert!(
        floats(cx, &shell, "inbox"),
        "performed once: floated, its one view still without content"
    );
    bare_report(cx, &shell);
    assert!(
        floats(cx, &shell, "inbox"),
        "and not again at the report after: a second summon would have docked it"
    );
}

/// A Panel with members summons at once and sends no wake.
#[gpui::test]
fn a_panel_with_members_sends_no_wake(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    // The bare `review` and the declared `walk` alike: a declared
    // Panel with a member wakes nobody.
    summon(cx, &shell, "review");
    summon(cx, &shell, "walk");
    assert!(parked(cx, &shell).is_empty(), "nothing is parked");
    assert_eq!(
        reveal_seat(cx, &shell).as_deref(),
        Some("review"),
        "the first summoned at once"
    );
    assert!(
        floats(cx, &shell, "walk"),
        "and the second, a `float` Panel, floated at once"
    );
}

/// A report that brings no member, then the real one, still
/// performs one summon: the bare report floats the memberless Panel
/// once onto its empty state, and the real report after it performs
/// nothing more.
#[gpui::test]
fn a_panel_that_stays_memberless_floats_once_onto_its_empty_state(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_sleeping_declarer(cx);
    summon(cx, &shell, "inbox");
    assert_eq!(parked(cx, &shell), vec!["inbox".to_owned()]);
    // The bare report: nothing to paint, so the reveal floats.
    bare_report(cx, &shell);
    assert!(
        floats(cx, &shell, "inbox"),
        "floated once onto its empty state"
    );
    assert!(parked(cx, &shell).is_empty(), "and the summon is spent");
    assert!(reveal_seat(cx, &shell).is_none(), "floated, not flashed");
    // The real report, behind the wake the summon sent: the view
    // joins the floating Panel, and nothing performs a second time.
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panels
                .row("inbox")
                .is_some_and(|row| !row.members.is_empty())
        }),
        "the declarer's view joins"
    );
    assert!(floats(cx, &shell, "inbox"), "still the one float");
    assert!(reveal_seat(cx, &shell).is_none(), "and no flash after it");
    bare_report(cx, &shell);
    assert!(floats(cx, &shell, "inbox") && reveal_seat(cx, &shell).is_none());
}
