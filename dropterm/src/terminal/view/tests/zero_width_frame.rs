use super::*;
// --- the toggle corruption's guard: the zero-width frame ---

#[test]
fn the_unconfigured_zero_width_frame_makes_no_resize_request() {
    // Every freshly opened window (the surface, the keyboard-hold
    // swap) maps its first frame before the compositor's
    // configure lands: a zero-width grant with the height carried
    // over. Resizing the engine there drives the shell through a
    // one-column grid (SIGWINCH) — bash repaints its prompt
    // wrapped, the fragments survive the configure frame's
    // resize-back, and every hide/show toggle piles another
    // layer onto the grid (the prompt smeared across rows). The
    // guard: a zero-width grant makes no request, so the
    // configure frame resizes once. The sub-cell floor and the
    // real request keep their old answers.
    assert_eq!(resize_px(px_bounds(0., 749.), 8.4, 20., 0.), None);
    assert_eq!(
        resize_px(px_bounds(9., 679.), 8.4, 20., 0.),
        Some((9, 679)),
        "the sub-cell width still floors to one cell (the first walk's oscillation)"
    );
    assert_eq!(
        resize_px(px_bounds(2558., 679.), 8.4, 20., 0.),
        Some((2558, 679))
    );
}

#[test]
fn the_scrollbar_strip_is_the_grids_reservation() {
    // The strip's width (terminal-scrollbar spec): while the setting
    // stands the grid's request is the pane minus the strip, so text
    // never hides under the thumb; while it does not, the request is
    // byte-identical to the unreserved one. The reservation never
    // invents a request of its own: a pane that is nothing but strip
    // (and the sub-cell floor under it) asks for nothing, the
    // zero-width rule.
    assert_eq!(
        resize_px(px_bounds(2558., 679.), 8.4, 20., SCROLLBAR_WIDTH),
        Some((2550, 679))
    );
    assert_eq!(
        resize_px(px_bounds(9., 679.), 8.4, 20., SCROLLBAR_WIDTH),
        Some((9, 679)),
        "the one-cell floor lifts a strip-eaten width back to one cell"
    );
    assert_eq!(
        resize_px(px_bounds(6., 679.), 8.4, 20., SCROLLBAR_WIDTH),
        None,
        "a pane narrower than its own strip makes no request"
    );
}
