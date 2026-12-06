use super::*;
// --- the drag that would not let go: the release off the pane, and
// the release that never arrived ---

/// The gesture pins' strip over the pane: the tab strip's stand-in.
/// A release on it lands inside the window and outside the pane's
/// hitbox — the shape the first row sits under in the drawer.
const STRIP_HEIGHT: f32 = 40.;

impl gpui::Render for GestureStage {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().w_full().flex_none().h(px(STRIP_HEIGHT)))
            .child(div().flex_1().min_h_0().child(self.pane.clone()))
    }
}

/// A quiet pane on the gesture stage — a silent pty (`sleep`), so the
/// engine's reader stays parked — drawn once so the pane's hitbox and
/// listeners stand. The window's context, the engine, and the pane
/// come back; the pins leak the engine on purpose (the tab pin's
/// teardown note).
fn staged_pane(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::VisualTestContext,
    Arc<Mutex<Terminal>>,
    Entity<TerminalPane>,
) {
    staged_pane_over(cx, "/bin/sleep", &["60"], None)
}

#[gpui::test]
fn a_release_inside_the_pane_ends_the_selection_drag(cx: &mut gpui::TestAppContext) {
    // The standing path through gpui's real dispatch — the control
    // for the two pins below it: press, drag, release over the grid
    // finalizes the selection, and a pointer with no button held
    // moves nothing after.
    let (mut cx, terminal, pane) = staged_pane(cx);
    let press = cx.read(|cx| over_cell(pane.read(cx), 0., 12., 0.75));
    let drag = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((13, 39)),
        "the drag stands unfinalized while the button holds"
    );

    cx.simulate_mouse_up(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "the release ends the drag with both boundary cells in"
    );

    let roam = cx.read(|cx| over_cell(pane.read(cx), 3., 60., 0.5));
    cx.simulate_mouse_move(roam, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "a pointer with no button never extends the selection"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_release_outside_the_pane_ends_the_selection_drag(cx: &mut gpui::TestAppContext) {
    // The owner's report: a drag across a row, the button held a
    // beat, released — and the highlight went on following the
    // pointer, as if Shift were held. gpui gates every div mouse
    // listener on the hitbox under the pointer, the pane's release
    // listener included, so a release landing off the pane — the tab
    // strip over the first row, the band under the last, the desktop
    // past the drawer's edge, every place a long drag ends — never
    // reached it, and the drag stood armed for each motion after.
    // The release is the drag's wherever it lands: off the hitbox,
    // the pane takes it in the capture phase.
    let (mut cx, terminal, pane) = staged_pane(cx);
    let press = cx.read(|cx| over_cell(pane.read(cx), 0., 12., 0.75));
    let drag = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((13, 39)),
        "the drag stands unfinalized while the button holds"
    );

    // The release lands on the strip: inside the window, off the pane.
    cx.simulate_mouse_up(
        point(drag.x, px(STRIP_HEIGHT / 2.)),
        gpui::MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "the off-pane release ends the drag through the release path, both boundary cells in"
    );

    // Back over the grid with no button held: nothing may move.
    let roam = cx.read(|cx| over_cell(pane.read(cx), 3., 60., 0.5));
    cx.simulate_mouse_move(roam, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "a pointer with no button never extends the selection"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_motion_with_no_button_held_ends_the_selection_drag(cx: &mut gpui::TestAppContext) {
    // The same stuck drag by the other door: no release reaches the
    // window at all. gpui's wayland client drops a button event that
    // follows a pointer leave, and any platform can lose one; the
    // pane had no second word on the drag. Every motion carries the
    // platform's own button state (`pressed_button`), so the drag
    // reconciles against it: a motion with no button held is the
    // release that never came.
    let (mut cx, terminal, pane) = staged_pane(cx);
    let press = cx.read(|cx| over_cell(pane.read(cx), 0., 12., 0.75));
    let drag = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((13, 39)),
        "the drag stands unfinalized while the button holds"
    );

    // No release arrives. The pointer moves on with no button held.
    let stray = cx.read(|cx| over_cell(pane.read(cx), 0., 30., 0.5));
    cx.simulate_mouse_move(stray, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "the buttonless motion ends the drag where the button was last seen held, \
         through the release path — the highlight does not follow it"
    );

    let roam = cx.read(|cx| over_cell(pane.read(cx), 3., 60., 0.5));
    cx.simulate_mouse_move(roam, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "nor any motion after"
    );
    std::mem::forget(terminal);
}

// --- the press a mouse-grabbing program hears: the cell it pointed
// at, converted once ---

#[gpui::test]
fn a_mouse_reporting_press_reports_the_cell_under_the_pointer(cx: &mut gpui::TestAppContext) {
    // The owner's opencode report: drag-select highlighting started
    // rows above the pointer. Every reported event converts window→pane
    // exactly once inside `report_pointer`; `on_press` converted first
    // and then handed the pane-local point in, so the press alone
    // landed a strip above the pointed cell (motion and release, one
    // conversion each, were right) — opencode anchors its drag
    // selection on the press cell, so its highlight and its
    // copy-on-select started above the pointer. The stage's 40 px
    // strip (two cells) makes a second subtraction name row 1 where
    // the pointer points at row 3.
    let sink =
        std::env::temp_dir().join(format!("dropterm-mouse-press-{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (mut cx, terminal, pane) = staged_pane_over(
        cx,
        "/bin/sh",
        &[
            "-c",
            &format!(
                "stty raw -echo 2>/dev/null; printf '\\033[?1002h\\033[?1006h'; exec cat > '{}'",
                sink.display()
            ),
        ],
        None,
    );
    paint_until(
        &mut cx,
        &terminal,
        |engine| engine.term.lock().mode().contains(TermMode::SGR_MOUSE),
        "the child never enabled SGR mouse reporting",
    );

    let press = cx.read(|cx| over_cell(pane.read(cx), 3., 12., 0.5));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());

    let reported = poll_witness_quiet(&sink);
    assert_eq!(
        reported, "\x1b[<0;13;4M",
        "the press must report the cell under the pointer (row 3, col 12 → SGR 13;4); \
         the double conversion names row 1 instead"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- the wheel's direction over the scrollback ---

/// GPUI hands a wheel's vertical delta with its sign intact: positive
/// is up, negative is down. Each platform delivers it with the user's
/// natural-scrolling choice already applied (libinput inside the
/// Wayland compositor, `AppKit`'s `scrollingDeltaY`, the Windows wheel
/// message), so the pane forwards the sign and never inverts it
/// itself: inverting here would undo the desktop's setting. A scroll
/// up travels into the history; a scroll down returns toward the
/// prompt. Both delta shapes carry the sign.
#[gpui::test]
fn a_wheel_scrolls_the_scrollback_in_the_delta_direction(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| cx.background_executor().allow_parking());
    let (terminal, _pane, _events, mut visual) = pane_over(
        cx,
        &["/bin/sh", "-c", "seq 1 80; exec sleep 60"],
        &request_config(),
        400.,
    );
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.term.lock().grid().history_size() >= 50
                && engine.visible_rows().iter().any(|row| row.contains("80"))
        },
        "the seq never built its scrollback",
    );
    // One frame past the last line, so the reader has no bytes left.
    paint_frame(cx);
    let back = || terminal.lock().expect("engine lock").scrolled_back_lines();
    assert_eq!(back(), 0, "a fresh pane sits at the bottom of its history");

    let over = gpui::point(gpui::px(450.), gpui::px(200.));
    let wheel = |delta: gpui::ScrollDelta| gpui::ScrollEvent {
        position: over,
        delta,
        ..Default::default()
    };

    // One wheel notch on Linux carries three lines.
    cx.simulate_event(wheel(gpui::ScrollDelta::Lines(gpui::point(0., 3.))));
    assert_eq!(
        back(),
        3,
        "a positive line delta scrolls up, into the history"
    );

    cx.simulate_event(wheel(gpui::ScrollDelta::Lines(gpui::point(0., -3.))));
    assert_eq!(
        back(),
        0,
        "a negative line delta scrolls down, back toward the prompt"
    );

    // A touchpad's continuous delta arrives in pixels: two cells up.
    let cell_height = terminal.lock().expect("engine lock").size().cell_height;
    cx.simulate_event(wheel(gpui::ScrollDelta::Pixels(gpui::point(
        gpui::px(0.),
        gpui::px(2. * cell_height),
    ))));
    assert_eq!(
        back(),
        2,
        "a positive pixel delta scrolls up, into the history"
    );

    std::mem::forget(terminal);
}
