use super::*;
// --- the scrollbar (terminal-scrollbar spec) ---

#[test]
fn the_scrollbar_geometry_stands_on_the_ratios() {
    // The shared derivation's math: the strip starts at the grid's
    // right edge, the thumb band is the ratios mapped onto the pane,
    // and no scrollback resolves to nothing at all.
    let geometry =
        ScrollbarGeometry::resolve(592., 400., Some((0.25, 0.5))).expect("ratios resolve");
    assert_eq!(geometry.strip_x, 592.);
    assert_eq!(geometry.thumb_top, 100.);
    assert_eq!(geometry.thumb_height, 100.);
    assert_eq!(ScrollbarGeometry::resolve(592., 400., None), None);
}

#[test]
fn the_scrollbar_thumb_hit_tests_the_strip_over_the_band() {
    // The retired widget's rect: the strip's whole width over the
    // thumb's y range, so a hair-off press still grabbed.
    let geometry =
        ScrollbarGeometry::resolve(592., 400., Some((0.25, 0.5))).expect("ratios resolve");
    assert!(geometry.on_thumb(592., 100.));
    assert!(geometry.on_thumb(599.9, 199.9));
    assert!(!geometry.on_thumb(591.9, 150.), "left of the strip");
    assert!(!geometry.on_thumb(596., 200.), "below the band");
    assert!(geometry.in_strip(592.));
    assert!(!geometry.in_strip(591.9));
    assert_eq!(geometry.ratio_at(100.), 0.25);
    assert_eq!(geometry.ratio_at(400.), 1.);
}

#[test]
fn the_scrollbar_thumb_rects_expanded_and_pill() {
    // The two widths: hovered or dragged takes the strip whole, the
    // rest draws the centered half-width pill — the same band
    // either way.
    let geometry =
        ScrollbarGeometry::resolve(592., 400., Some((0.25, 0.5))).expect("ratios resolve");
    let expanded = geometry.thumb_rect(true);
    assert_eq!(
        (expanded.origin.x.as_f32(), expanded.size.width.as_f32()),
        (592., SCROLLBAR_WIDTH)
    );
    let pill = geometry.thumb_rect(false);
    assert_eq!(
        (pill.origin.x.as_f32(), pill.size.width.as_f32()),
        (594., SCROLLBAR_WIDTH / 2.)
    );
    assert_eq!(pill.origin.y, expanded.origin.y);
    assert_eq!(pill.size.height, expanded.size.height);
}

/// The scrollbar stories' seat: a pane under the Kit Root printing
/// more lines than a pane shows, its viewport scrolled back by its
/// own output — the thumb standing. The caller owes `allow_parking`,
/// the Kit's init, and the key bind (the harness's own debts).
fn thumb_standing(
    cx: &mut gpui::TestAppContext,
    config: &dropterm::core::config::DropTermConfig,
) -> (
    Arc<Mutex<Terminal>>,
    gpui::Entity<TerminalPane>,
    gpui::VisualTestContext,
) {
    let (terminal, pane, mut visual) = pane_under_kit_root(
        cx,
        config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            config,
            &[],
        ),
    );
    terminal
        .lock()
        .expect("engine lock")
        .input_no_scroll(b"printf 'line %s\\n' $(seq 1 120)\n".to_vec());
    paint_until(
        &mut visual,
        &terminal,
        |terminal| terminal.scrollbar().is_some(),
        "the shell printed its lines",
    );
    (terminal, pane, visual)
}

/// The pane's painted origin, the pointer events' window→pane input
/// (the paint's own truth, read straight off the pane).
fn pane_origin(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
) -> gpui::Point<Pixels> {
    visual.update(|_, cx| *pane.read(cx).viewport_origin.lock().expect("pane origin"))
}

/// A left press at the pane-local point, through the pane's own
/// handler (the window point is the painted origin plus the local).
fn press_at(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
    local: (f32, f32),
) {
    let origin = pane_origin(pane, visual);
    let at = point(
        px(origin.x.as_f32() + local.0),
        px(origin.y.as_f32() + local.1),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_press(gpui::MouseButton::Left, at, gpui::Modifiers::default(), cx);
        });
    });
}

/// A left-button motion to the pane-local point, through the pane's
/// own handler.
fn motion_to(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
    local: (f32, f32),
) {
    let origin = pane_origin(pane, visual);
    let at = point(
        px(origin.x.as_f32() + local.0),
        px(origin.y.as_f32() + local.1),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_motion(
                at,
                Some(gpui::MouseButton::Left),
                gpui::Modifiers::default(),
                cx,
            );
        });
    });
}

/// A bare hover to the pane-local point, through the pane's own
/// handler: no button held, the pointer's free-motion word.
fn hover_at(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
    local: (f32, f32),
) {
    let origin = pane_origin(pane, visual);
    let at = point(
        px(origin.x.as_f32() + local.0),
        px(origin.y.as_f32() + local.1),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_motion(at, None, gpui::Modifiers::default(), cx);
        });
    });
}

#[gpui::test]
fn the_strip_narrows_the_grid_and_leaves_it_when_off(cx: &mut gpui::TestAppContext) {
    // The reservation (terminal-scrollbar spec): while the setting
    // stands the grid renders pane-minus-strip; with it off the pane
    // is byte-identical to the pre-scrollbar shape.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, _pane, mut visual) = pane_under_kit_root(
        cx,
        &config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        ),
    );
    paint_frame(&mut visual);
    assert_eq!(
        terminal.lock().expect("engine lock").size().width,
        592,
        "the strip is the grid's reservation at the harness's 600 px window"
    );

    let mut off = request_config();
    off.scrollbar_visible = false;
    let (off_terminal, _off_pane, mut off_visual) = pane_under_kit_root(
        cx,
        &off,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &off,
            &[],
        ),
    );
    paint_frame(&mut off_visual);
    assert_eq!(
        off_terminal.lock().expect("engine lock").size().width,
        600,
        "no strip, no reservation"
    );
    std::mem::forget(terminal);
    std::mem::forget(off_terminal);
}

#[gpui::test]
fn a_thumb_drag_moves_the_viewport_and_a_release_disarms(cx: &mut gpui::TestAppContext) {
    // The drag story (terminal-scrollbar spec): a thumb press arms
    // (and the strip's hover lights), a motion travels the ratios
    // through `scroll_to`, a release disarms and the viewport holds.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = thumb_standing(cx, &config);
    let (strip_x, thumb_top) = {
        let terminal = terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (start, _end) = terminal.scrollbar().expect("the thumb stands");
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px are far below 2^24: exact in f32"
        )]
        let width = size.width as f32;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a ratio maps onto surface px: exact in f32"
        )]
        let top = start * size.height as f32;
        (width, top)
    };
    press_at(&pane, &mut visual, (strip_x + 4., thumb_top + 2.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(pane.scrollbar_drag.is_some(), "the thumb press arms");
        assert!(
            pane.scrollbar_hovered,
            "the strip's hover lights with the press"
        );
    });
    let before = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();

    // The drag up: the viewport follows the pointer's travel.
    motion_to(
        &pane,
        &mut visual,
        (strip_x + 4., (thumb_top - 150.).max(0.)),
    );
    let after = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();
    assert!(
        after > before,
        "the drag up scrolled the viewport back: {before} -> {after}"
    );
    visual.update(|_, cx| {
        assert!(
            pane.read(cx).scrollbar_drag.is_some(),
            "the drag stands through the motion"
        );
    });

    // The release disarms, the viewport holds where the drag left it.
    let origin = pane_origin(&pane, &mut visual);
    let held_at = point(
        px(origin.x.as_f32() + strip_x + 4.),
        px(origin.y.as_f32() + (thumb_top - 150.).max(0.)),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_release(
                gpui::MouseButton::Left,
                held_at,
                gpui::Modifiers::default(),
                cx,
            );
        });
    });
    visual.update(|_, cx| {
        assert!(
            pane.read(cx).scrollbar_drag.is_none(),
            "the release disarms"
        );
    });
    assert_eq!(
        terminal
            .lock()
            .expect("engine lock")
            .term
            .lock()
            .grid()
            .display_offset(),
        after,
        "the release holds the viewport"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_hover_over_the_strip_lights_it_without_indexing_past_the_grid(cx: &mut gpui::TestAppContext) {
    // The right-edge crash (terminal-scrollbar spec): the strip is
    // reserved past the grid's last column, so a motion there floored
    // to column `columns` — `link_under_point`'s `grid[point]`
    // panicked before the hover's own flag ever moved. The clamp
    // keeps the lookup inside the last cell, so the corner hovers.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = thumb_standing(cx, &config);
    let (strip_x, pane_height, thumb_mid) = {
        let terminal = terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (start, end) = terminal.scrollbar().expect("the thumb stands");
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px are far below 2^24: exact in f32"
        )]
        let (width, height) = (size.width as f32, size.height as f32);
        let mid = start * height + (end - start) * height / 2.;
        (width, height, mid)
    };
    // The top-right and bottom-right corners: both sit past the grid's
    // last column, the bottom one past its last row too. The top
    // corner is track, the bottom one the thumb itself.
    hover_at(&pane, &mut visual, (strip_x + 4., 1.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(
            pane.scrollbar_hovered,
            "the top-right corner lights the strip"
        );
        assert!(
            !pane.scrollbar_thumb_hovered,
            "the track is not the thumb's grab"
        );
    });
    hover_at(&pane, &mut visual, (strip_x + 4., pane_height - 1.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(
            pane.scrollbar_hovered,
            "the bottom-right corner lights the strip"
        );
        assert!(
            pane.scrollbar_thumb_hovered,
            "the bottom-right corner sits on the thumb's band"
        );
    });
    // The thumb's own band carries the grab.
    hover_at(&pane, &mut visual, (strip_x + 4., thumb_mid));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(pane.scrollbar_hovered, "the thumb's hover stands");
        assert!(
            pane.scrollbar_thumb_hovered,
            "the thumb's band feeds the grab cursor"
        );
    });
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_track_press_jumps_then_drags(cx: &mut gpui::TestAppContext) {
    // The track story (terminal-scrollbar spec): a press off the
    // thumb jumps first — the viewport landing at the press's ratio —
    // and arms the same drag from the jumped ratios.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = thumb_standing(cx, &config);
    let (strip_x, pane_height) = {
        let terminal = terminal.lock().expect("engine lock");
        let size = terminal.size();
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px are far below 2^24: exact in f32"
        )]
        let (width, height) = (size.width as f32, size.height as f32);
        (width, height)
    };
    press_at(&pane, &mut visual, (strip_x + 4., 5.));
    let jumped = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();
    assert!(
        jumped > 0,
        "the track press jumped the viewport off the bottom: {jumped}"
    );
    visual.update(|_, cx| {
        assert!(
            pane.read(cx).scrollbar_drag.is_some(),
            "the jump arms the drag"
        );
    });

    // The armed drag answers the next motion like a thumb drag.
    motion_to(&pane, &mut visual, (strip_x + 4., pane_height - 5.));
    let settled = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();
    assert!(
        settled < jumped,
        "dragging down returned the viewport toward the bottom: {jumped} -> {settled}"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_press_on_the_thumbless_strip_selects_nothing(cx: &mut gpui::TestAppContext) {
    // The strip's claim (terminal-scrollbar spec): a press past the
    // grid's width never reaches the selection — thumb or not. A
    // fresh pane has no thumb; the press lands nowhere and the grid
    // keeps its clean selection.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = pane_under_kit_root(
        cx,
        &config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        ),
    );
    paint_frame(&mut visual);
    #[expect(
        clippy::cast_precision_loss,
        reason = "surface px are far below 2^24: exact in f32"
    )]
    let strip_x = terminal.lock().expect("engine lock").size().width as f32;
    press_at(&pane, &mut visual, (strip_x + 4., 50.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(pane.scrollbar_drag.is_none(), "no thumb, no drag");
        assert!(!pane.scrollbar_hovered, "no thumb, no hover");
    });
    assert!(
        terminal
            .lock()
            .expect("engine lock")
            .term
            .lock()
            .selection
            .is_none(),
        "the strip is chrome, never text"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn with_the_setting_off_the_same_press_is_the_grids(cx: &mut gpui::TestAppContext) {
    // The off pin (terminal-scrollbar spec): with the setting off the
    // strip does not exist — the same x is a grid press again, and
    // today's selection behavior stands byte-identical.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = request_config();
    config.scrollbar_visible = false;
    let (terminal, pane, mut visual) = pane_under_kit_root(
        cx,
        &config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        ),
    );
    paint_frame(&mut visual);
    press_at(&pane, &mut visual, (596., 50.));
    assert!(
        terminal
            .lock()
            .expect("engine lock")
            .term
            .lock()
            .selection
            .is_some(),
        "no strip, the press is the grid's"
    );
    std::mem::forget(terminal);
}
