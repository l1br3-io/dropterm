use super::*;
// --- the room above the first row: the pane's top padding ---

/// The standing selection's first and last row, `None` with nothing
/// standing.
fn selected_rows(terminal: &Arc<Mutex<Terminal>>) -> Option<(i32, i32)> {
    let terminal = terminal.lock().expect("engine lock");
    let term = terminal.term.lock();
    term.selection
        .as_ref()
        .and_then(|selection| selection.to_range(&term))
        .map(|range| (range.start.line.0, range.end.line.0))
}

#[test]
fn the_viewport_is_the_pane_less_its_top_padding() {
    // A 900 by 400 pane keeps 4 px over its first row: the viewport
    // starts there and is that much shorter.
    let viewport = viewport_bounds(px_bounds(900., 400.));
    assert_eq!((viewport.origin.x, viewport.origin.y), (px(0.), px(4.)));
    assert_eq!(
        (viewport.size.width, viewport.size.height),
        (px(900.), px(396.))
    );
    // A pane shorter than the padding keeps an empty viewport, never
    // a negative one.
    assert_eq!(viewport_bounds(px_bounds(900., 2.)).size.height, px(0.));
}

#[gpui::test]
fn the_grid_starts_four_px_under_the_pane_s_top(cx: &mut gpui::TestAppContext) {
    // The padding in the pane's three geometries, which must agree
    // or the pointer, the engine, and the pixels drift apart: the
    // origin the pointer conversions start from, the room the engine
    // is sized to, and the first row's painted top, read off the
    // scene's cell-square quads. On a blank pane only the caret is
    // that square, painted twice: its block quad and its run's
    // background.
    cx.update(|cx| cx.background_executor().allow_parking());
    // No scrollbar strip: the engine's room is then the padding's
    // own arithmetic, with no second reservation in it.
    let mut config = request_config();
    config.scrollbar_visible = false;
    let (terminal, pane, _events, mut visual) = pane_over(cx, &["/bin/sleep", "60"], &config, 400.);
    let cx = &mut visual;
    paint_frame(cx);
    let (origin, size) = cx.update(|_, cx| {
        let pane = pane.read(cx);
        let origin = *pane.viewport_origin.lock().expect("pane origin");
        let size = pane.terminal.lock().expect("engine lock").size();
        (origin, size)
    });
    assert_eq!(
        (origin.x, origin.y),
        (px(0.), px(4.)),
        "the grid's window-space origin, where the pointer conversions start"
    );
    assert_eq!(
        (size.width, size.height),
        (900, 396),
        "the engine's room is the pane less the padding"
    );
    let square_tops: Vec<f32> = cx.update(|window, _| {
        let scale = window.scale_factor();
        let near = |got: f32, want: f32| (got - want * scale).abs() <= 0.75 * scale;
        window
            .rendered_scene()
            .quads
            .iter()
            .filter(|quad| {
                near(quad.bounds.size.width.as_f32(), size.cell_width)
                    && near(quad.bounds.size.height.as_f32(), size.cell_height)
            })
            .map(|quad| quad.bounds.origin.y.as_f32() / scale)
            .collect()
    });
    assert!(
        !square_tops.is_empty() && square_tops.iter().all(|top| (top - 4.).abs() <= 0.5),
        "the first row paints with its top at the grid's, under the padding: {square_tops:?}"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_press_a_cell_and_two_px_under_the_top_names_the_first_row(cx: &mut gpui::TestAppContext) {
    // The padding moves every row's band down by its width, and the
    // pointer conversion follows: a press a cell and 2 px under the
    // pane's top is 2 px past where the first row ended without the
    // padding, and names row 0. A press inside the padding itself
    // names row 0 as well: the cell arithmetic clamps a negative y to
    // the first row, as it clamps the room past the last row to it.
    cx.update(|cx| cx.background_executor().allow_parking());
    let (terminal, pane, _events, mut visual) =
        pane_over(cx, &["/bin/sleep", "60"], &request_config(), 400.);
    let cx = &mut visual;
    paint_frame(cx);
    let press = cx.update(|_, cx| {
        let size = pane.read(cx).terminal.lock().expect("engine lock").size();
        point(px(size.cell_width * 12.5), px(size.cell_height + 2.))
    });
    let drag = cx.read(|cx| over_cell(pane.read(cx), 3., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_rows(&terminal),
        Some((0, 3)),
        "the press names row 0, and the drag reaches row 3"
    );
    cx.simulate_mouse_up(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    std::mem::forget(terminal);
}
