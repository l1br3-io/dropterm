use super::*;
// --- the drag model (tab-drag-preview): pure over the rows' painted spans ---

/// Five rows of 100 px with the strip's 4 px gap, as painted in a
/// flow: each span is a row's x-range.
fn five_spans() -> Vec<(f32, f32)> {
    (0..5)
        .scan(0., |left, _| {
            let span = (*left, *left + 100.);
            *left += 104.;
            Some(span)
        })
        .collect()
}

#[test]
fn a_preview_starts_on_the_lifted_row_s_own_slot() {
    // A row lifts and nothing has moved yet: the slot is its own
    // index, and no row slides under it.
    let preview = DragPreview::lift(TabId(2), 1, 340., 30.);
    assert_eq!(preview.dragged, TabId(2));
    assert_eq!(preview.to, 1, "the slot is the row's own index at the lift");
    for index in 0..5 {
        assert_eq!(preview.shift(index), Shift::None);
    }
}

#[test]
fn landing_index_counts_the_rows_whose_center_lies_left_of_the_pointer() {
    // The slot follows the row midpoints (the five centers sit at 50,
    // 154, 258, 362 and 466): a row swaps with the slot once per
    // crossing of its center, so the pointer resting in a row's left
    // half leaves the slot before it and in its right half moves it
    // past.
    let spans = five_spans();
    assert_eq!(landing_index(&spans, 50.0), 0, "on a center: not past it");
    assert_eq!(landing_index(&spans, 51.0), 1);
    assert_eq!(landing_index(&spans, 150.0), 1);
    assert_eq!(landing_index(&spans, 158.0), 2);
    // The gaps and both ends of the strip.
    assert_eq!(landing_index(&spans, 102.0), 1, "in the first gap");
    assert_eq!(landing_index(&spans, -20.0), 0, "left of every row");
    assert_eq!(landing_index(&spans, 900.0), 5, "right of every row");
    assert_eq!(landing_index(&[], 40.0), 0, "no rows: the first slot");
}

#[test]
fn landing_index_holds_while_the_pointer_rests_in_the_open_slot() {
    // The lifted row (100 px) left the flow at index 1 and the slot
    // stands at index 3: rows 1 to 3 sit one slot (104 px) left of
    // their flow places, and the free slot lies between row 3's shifted
    // place and row 4's. A pointer in that slot counts the three rows
    // left of it, which is the slot's own index: nothing moves while
    // the pointer rests there.
    let shifted = vec![(0.0, 100.0), (104.0, 204.0), (208.0, 308.0), (416.0, 516.0)];
    assert_eq!(landing_index(&shifted, 360.0), 3, "in the slot: it holds");
    assert_eq!(landing_index(&shifted, 312.0), 3, "at the slot's left edge");
    // Past row 4's center the slot moves on: that row slides left.
    assert_eq!(landing_index(&shifted, 470.0), 4);
}

#[test]
fn row_shift_moves_one_slot_toward_the_lifted_row_s_own_slot() {
    // Lifted at 1 toward a slot at 3: the rows between slide left,
    // into the lifted row's own place.
    assert_eq!(row_shift(1, 3, 0), Shift::None);
    assert_eq!(row_shift(1, 3, 1), Shift::None, "the lifted row itself");
    assert_eq!(row_shift(1, 3, 2), Shift::Left);
    assert_eq!(row_shift(1, 3, 3), Shift::Left);
    assert_eq!(row_shift(1, 3, 4), Shift::None);
    // Lifted at 3 toward a slot at 1: the rows between slide right.
    assert_eq!(row_shift(3, 1, 0), Shift::None);
    assert_eq!(row_shift(3, 1, 1), Shift::Right);
    assert_eq!(row_shift(3, 1, 2), Shift::Right);
    assert_eq!(row_shift(3, 1, 3), Shift::None);
    assert_eq!(row_shift(3, 1, 4), Shift::None);
    // A drag that never left its own slot moves nothing.
    for index in 0..5 {
        assert_eq!(row_shift(2, 2, index), Shift::None);
    }
}

#[test]
fn slot_px_is_the_lifted_row_s_width_plus_the_row_gap() {
    // A displaced row travels one slot: the lifted row's width plus
    // one gap, which leaves the lifted row a gap on each side of its
    // landing.
    assert_eq!(slot_px(100.0), 104.0);
    assert_eq!(slot_px(0.0), BUTTON_GAP);
}
