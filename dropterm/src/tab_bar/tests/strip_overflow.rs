use super::*;
// --- the strip's overflow ---

/// Whether `bounds` lays whole inside the row area's viewport.
fn inside_viewport(
    bounds: gpui::Bounds<gpui::Pixels>,
    viewport: gpui::Bounds<gpui::Pixels>,
) -> bool {
    bounds.origin.x >= viewport.origin.x
        && bounds.origin.x + bounds.size.width <= viewport.origin.x + viewport.size.width
}

/// A long title lays on one line (owner ruling 2026-12-03): its label
/// is as tall as a short one's, at the host's own height and at the
/// default band's. The heights are laid boxes read against each other,
/// never a pixel count: a runner's font and scale factor are not this
/// machine's.
#[gpui::test]
fn a_long_title_lays_on_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut short = Vec::new();
    let mut long = Vec::new();
    for label in ["Terminal", LONG_LABEL] {
        let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
        reframe(&mut visual, &host, |host| host.label = label);
        for height in [80., 32.] {
            visual.simulate_resize(gpui::size(gpui::px(800.), gpui::px(height)));
            visual.run_until_parked();
            draw(&mut visual);
            draw(&mut visual);
            let laid = visual
                .debug_bounds("tab-label-1")
                .unwrap_or_else(|| panic!("a {label:?} label lays at {height}px"))
                .size
                .height;
            if label == LONG_LABEL {
                long.push((height, laid));
            } else {
                short.push((height, laid));
            }
        }
    }
    assert_eq!(
        long, short,
        "a long title wraps: {long:?} against {short:?}"
    );
}

/// A long title leaves the close glyph its place (owner ruling
/// 2026-12-03): the truncating label shrinks inside the row, so the
/// glyph still stands the row's padding in from its right edge. Both
/// insets are that padding after the engine's rounding, so they are
/// read against each other, a device pixel apart at most: a style
/// constant compared with a laid box breaks at an odd scale factor.
#[gpui::test]
fn a_long_title_leaves_the_close_glyph_its_place(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    reframe(&mut visual, &host, |host| host.label = LONG_LABEL);
    let row = visual.debug_bounds("tab-row-1").expect("the row lays");
    let label = visual.debug_bounds("tab-label-1").expect("the label lays");
    let close = visual
        .debug_bounds("tab-close-1")
        .expect("the close glyph lays");
    let label_right = label.origin.x + label.size.width;
    assert!(
        label_right <= close.origin.x && label_right <= row.origin.x + row.size.width,
        "the label ends inside its row, ahead of the close glyph: {label:?} against {close:?} in {row:?}"
    );
    let glyph_inset = row.origin.x + row.size.width - (close.origin.x + close.size.width);
    let label_inset = label.origin.x - row.origin.x;
    assert!(
        glyph_inset <= label_inset + gpui::px(1.) && label_inset <= glyph_inset + gpui::px(1.),
        "the close glyph keeps its place at the row's right edge: {glyph_inset:?} in from the row's right, the label {label_inset:?} in from its left"
    );
}

/// A badge keeps its width beside a long title (owner ruling
/// 2026-12-03: the badge is among what must not change): the
/// truncating label gives the room, so the badge lays as wide beside
/// `LONG_LABEL`, where the row sits at its cap, as beside a short
/// title. Two laid widths against each other.
#[gpui::test]
fn a_badge_keeps_its_width_beside_a_long_title(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut short = Vec::new();
    let mut long = Vec::new();
    for label in ["Terminal", LONG_LABEL] {
        let decorations = vec![(
            1,
            TabDecoration {
                badge: Some("remote".to_owned()),
                class: None,
                tip: None,
            },
        )];
        let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, decorations, None);
        reframe(&mut visual, &host, |host| host.label = label);
        let width = visual
            .debug_bounds("tab-badge-1")
            .expect("the badge lays")
            .size
            .width;
        if label == LONG_LABEL {
            long.push(width);
        } else {
            short.push(width);
        }
    }
    assert_eq!(
        long, short,
        "the badge narrows beside a long title: {long:?} against {short:?}"
    );
}

/// Many tabs never push the corner off the strip and never squeeze a
/// row: the `+` and the gear lay inside the section at any tab count,
/// every row keeps the width its own title asks for (a title past the
/// cap lays at `MAX_BUTTON_WIDTH`, however many rows stand beside it),
/// and the row area is the part that gives, so its scroller has room
/// to travel.
#[gpui::test]
fn many_tabs_keep_the_corner_inside_and_never_squeeze_a_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), None);
    reframe(&mut visual, &host, |host| host.label = LONG_LABEL);
    let section = visual
        .debug_bounds("strip-section")
        .expect("the section lays");
    let section_right = section.origin.x + section.size.width;
    let plus_right = right_of(&mut visual, "strip-plus");
    let gear_right = right_of(&mut visual, "strip-gear");
    assert!(
        gear_right <= section_right && plus_right <= section_right,
        "the corner lays inside the section: + ends at {plus_right}, gear at {gear_right}, the section at {section_right}"
    );
    for tab in [1, 15, 30] {
        let width = visual
            .debug_bounds(row(tab))
            .unwrap_or_else(|| panic!("{} lays", row(tab)))
            .size
            .width;
        assert_eq!(
            width,
            gpui::px(MAX_BUTTON_WIDTH),
            "{} squeezes to {width:?}, under the cap {MAX_BUTTON_WIDTH}",
            row(tab)
        );
    }
    assert!(
        scroll.handle.max_offset().x > gpui::px(0.),
        "the row area scrolls, {}px of travel",
        scroll.handle.max_offset().x
    );
}

/// A new tab never re-sizes the rows already in the strip. A fleet
/// that fills the row area keeps every row's width when one more tab
/// lands, default titles and long ones alike, and the row area is
/// what gives: it scrolls.
#[gpui::test]
fn a_new_tab_leaves_every_row_at_its_width_and_scrolls(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    for (label, tabs) in [("Terminal", 5), (LONG_LABEL, 3)] {
        let (host, mut visual, scroll) = mount_section(cx, tabs, 0, 0, Vec::new(), None);
        reframe(&mut visual, &host, |host| host.label = label);
        let before = row_widths(&mut visual, tabs);
        reframe(&mut visual, &host, |host| host.tabs = tabs + 1);
        assert_eq!(
            row_widths(&mut visual, tabs),
            before,
            "{label:?}: a new tab re-sizes the rows already there"
        );
        assert!(
            scroll.handle.max_offset().x > gpui::px(0.),
            "{label:?}: the row area scrolls, {}px of travel",
            scroll.handle.max_offset().x
        );
    }
}

/// A docked chip never re-sizes a row either: the chips of a view
/// docked in the strip take their own room past the rows, so the row
/// area scrolls further and every row keeps its width.
#[gpui::test]
fn a_docked_chip_leaves_every_row_at_its_width(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, scroll) = mount_section(cx, 4, 0, 0, Vec::new(), None);
    reframe(&mut visual, &host, |host| host.label = LONG_LABEL);
    let before = row_widths(&mut visual, 4);
    let travel = scroll.handle.max_offset().x;
    reframe(&mut visual, &host, |host| host.docked = 2);
    assert_eq!(
        row_widths(&mut visual, 4),
        before,
        "a docked chip re-sizes the rows"
    );
    assert!(
        scroll.handle.max_offset().x > travel,
        "the chips lay past the rows: {travel} of travel before, {} after",
        scroll.handle.max_offset().x
    );
}

/// A narrower window follows the same rule as a new tab: every row
/// keeps its width, and the row area scrolls what no longer fits.
#[gpui::test]
fn a_narrower_window_leaves_every_row_at_its_width_and_scrolls(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    for (label, tabs, window) in [("Terminal", 5, 700.), (LONG_LABEL, 3, 660.)] {
        let (host, mut visual, scroll) = mount_section(cx, tabs, 0, 0, Vec::new(), None);
        reframe(&mut visual, &host, |host| host.label = label);
        let before = row_widths(&mut visual, tabs);
        visual.simulate_resize(gpui::size(gpui::px(window), gpui::px(80.)));
        visual.run_until_parked();
        draw(&mut visual);
        draw(&mut visual);
        assert_eq!(
            row_widths(&mut visual, tabs),
            before,
            "{label:?}: a narrower window re-sizes the rows"
        );
        assert!(
            scroll.handle.max_offset().x > gpui::px(0.),
            "{label:?}: the row area scrolls at {window}px, {}px of travel",
            scroll.handle.max_offset().x
        );
    }
}

/// A fleet that fits lays as it always did: every row whole inside
/// the row area, and nothing to scroll.
#[gpui::test]
fn a_fitting_fleet_lays_whole_with_nothing_to_scroll(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 5, 0, 0, Vec::new(), None);
    let viewport = scroll.handle.bounds();
    assert_eq!(
        scroll.handle.max_offset().x,
        gpui::px(0.),
        "nothing to scroll"
    );
    for tab in 1..=5 {
        let bounds = visual
            .debug_bounds(row(tab))
            .unwrap_or_else(|| panic!("{} lays", row(tab)));
        assert!(
            inside_viewport(bounds, viewport),
            "{} lays inside the row area: {bounds:?} in {viewport:?}",
            row(tab)
        );
    }
}

/// A plain wheel over the row area scrolls the rows by its lines, and
/// the corner stays where it was: the mouse wheel's vertical lines are
/// its only axis, and the row area takes them as travel.
#[gpui::test]
fn a_wheel_scrolls_the_rows_and_leaves_the_corner_standing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), None);
    // The strip's follow-up frame (its first reveal) lands first, as
    // it does before any pointer event at launch.
    draw(&mut visual);
    let first_row = left_of(&mut visual, "tab-row-1");
    let plus = left_of(&mut visual, "strip-plus");
    let at = center(&mut visual, "strip-rows");
    let wheel = |lines: f32| gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -lines)),
        ..Default::default()
    };
    visual.simulate_event(wheel(1.));
    visual.run_until_parked();
    draw(&mut visual);
    let one_line = scroll.handle.offset().x;
    assert!(
        one_line < gpui::px(0.),
        "one line of wheel travels the row area"
    );

    // Each further line travels the same distance.
    visual.simulate_event(wheel(3.));
    visual.run_until_parked();
    draw(&mut visual);
    let travelled = scroll.handle.offset().x;
    assert_eq!(travelled, 4. * one_line, "four lines, four travels");
    assert_eq!(
        left_of(&mut visual, "tab-row-1"),
        first_row + travelled,
        "the rows travelled with the scroll"
    );
    assert_eq!(
        left_of(&mut visual, "strip-plus"),
        plus,
        "the corner stayed"
    );
}

/// The active row comes into view when the activation moves to it,
/// the least travel that shows it whole; a frame with the same
/// activation moves nothing, so the user's own scrolling stands.
#[gpui::test]
fn the_active_row_scrolls_into_view_when_the_activation_moves(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), None);
    assert_eq!(
        scroll.handle.offset().x,
        gpui::px(0.),
        "the first row is in view from the start"
    );
    visual.update(|_, cx| {
        host.update(cx, |host, cx| {
            host.active = 29;
            cx.notify();
        });
    });
    draw(&mut visual);
    let viewport = scroll.handle.bounds();
    let last = visual.debug_bounds(row(30)).expect("the active row lays");
    assert!(
        inside_viewport(last, viewport),
        "the active row is whole inside the row area: {last:?} in {viewport:?}"
    );
    let revealed_to = scroll.handle.offset().x;
    assert!(revealed_to < gpui::px(0.), "the row area travelled");

    // The user scrolls back to the start: a frame with the same
    // activation leaves it there.
    scroll
        .handle
        .set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
    draw(&mut visual);
    draw(&mut visual);
    assert_eq!(
        scroll.handle.offset().x,
        gpui::px(0.),
        "no reveal without a change of the active row"
    );
}

/// The strip's first frame is no exception: an active row beyond the
/// viewport at launch — a session restored onto a far tab — comes into
/// view although the scroller cannot answer the ask before its first
/// paint. The ask waits for the follow-up frame the strip requests;
/// the repaint here stands in for it.
#[gpui::test]
fn the_first_frame_reveals_an_active_row_beyond_the_viewport(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 30, 29, 0, Vec::new(), None);
    draw(&mut visual);
    let viewport = scroll.handle.bounds();
    let last = visual.debug_bounds(row(30)).expect("the active row lays");
    assert!(
        inside_viewport(last, viewport),
        "the active row is whole inside the row area from the start: {last:?} in {viewport:?}"
    );
}

/// An open rename brings its row into view too: the renamed row
/// claims the full max width, and a row at the right edge would
/// otherwise grow out of the row area.
#[gpui::test]
fn an_open_rename_scrolls_its_row_into_view(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_, mut visual, scroll) = mount_section(cx, 30, 0, 0, Vec::new(), Some(30));
    draw(&mut visual);
    let viewport = scroll.handle.bounds();
    let renamed = visual.debug_bounds(row(30)).expect("the renamed row lays");
    assert_eq!(
        renamed.size.width,
        gpui::px(MAX_BUTTON_WIDTH),
        "the renamed row claims the full max width"
    );
    assert!(
        inside_viewport(renamed, viewport),
        "the renamed row is whole inside the row area: {renamed:?} in {viewport:?}"
    );
    assert!(scroll.handle.offset().x < gpui::px(0.));
}
