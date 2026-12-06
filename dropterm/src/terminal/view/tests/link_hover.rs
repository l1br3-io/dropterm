use super::*;
// --- the hovered link (link-hover spec) ---

#[gpui::test]
fn the_pointer_arriving_at_a_link_sends_one_hover_and_nothing_on_the_next_cell_of_the_same_link(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://example.com/a?b=1\r\n");
    paint_frame(&mut cx);
    let arrive = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(arrive, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let signal = signals.try_recv().expect("one hover for the arrival");
    let PaneSignal::LinkHover(id, link) = signal else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(id, TabId(0));
    let hit = link.expect("the arrival carries the hit");
    assert_eq!(hit.kind, LinkKind::Spotted);
    assert_eq!(hit.url, "https://example.com/a?b=1");

    let next_cell = cx.read(|cx| over_cell(pane.read(cx), 0., 9., 0.5));
    cx.simulate_mouse_move(next_cell, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        signals.try_recv().is_err(),
        "the same link's next cell is no hit change: nothing sends"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn moving_to_a_different_link_sends_the_new_link(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\nhttps://two.example\r\n");
    paint_frame(&mut cx);
    let first = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(first, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the first link's arrival")
    else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(link.expect("a hit").url, "https://one.example");

    let second = cx.read(|cx| over_cell(pane.read(cx), 1., 2., 0.5));
    cx.simulate_mouse_move(second, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the second link's arrival")
    else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(link.expect("a hit").url, "https://two.example");
    std::mem::forget(terminal);
}

#[gpui::test]
fn leaving_every_link_sends_the_leave_and_leaving_the_pane_clears_the_hover(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(signals.try_recv().is_ok(), "the arrival stands");

    // Off the link to plain text: the leave, exactly once.
    let plain = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.5));
    cx.simulate_mouse_move(plain, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the leave") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_none(), "plain text is no link");
    assert!(signals.try_recv().is_err(), "one leave, not two");

    // The pane exit's word, driven on the pane itself: gpui's
    // `MouseExitEvent` is the platform's pointer-left-the-window
    // event, which a simulated within-window move never produces —
    // the handler, not the dispatch, is what the pin owns. The exit
    // with no hover standing sends nothing.
    cx.update(|_window, cx| pane.update(cx, TerminalPane::on_pointer_exit));
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).hovered.is_none()),
        "the pane's hover stands clear outside"
    );
    assert!(
        signals.try_recv().is_err(),
        "a leave with no hover sends nothing"
    );

    // Back on, then out again: the exit is the leave's word.
    let back = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(back, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(signals.try_recv().is_ok(), "the second arrival stands");
    cx.update(|_window, cx| pane.update(cx, TerminalPane::on_pointer_exit));
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the pane exit's leave") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_none(), "leaving the pane leaves the link");
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_scrolled_or_rewritten_screen_recomputes_the_hovered_link(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the arrival stands") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_some(), "the hover stands on the link");

    // Thirty new lines: the link scrolls off the top. The next
    // frame's recompute must retire the hover — the underline never
    // outlives its link.
    feed_pane(&terminal, &b"\r\n".repeat(30));
    paint_frame(&mut cx);
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).hovered.is_none()),
        "the scrolled-off link's hover is gone"
    );
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the recompute's leave") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_none(), "the scroll sends the leave");
    std::mem::forget(terminal);
}

#[gpui::test]
fn hover_with_mouse_reporting_on_forwards_nothing_to_the_child(cx: &mut gpui::TestAppContext) {
    // The reporting child records its stdin; a hover that forwarded
    // anything — a press, a drag, a release, a motion — would land
    // in the witness. The pointer carries no button through the
    // whole pin, so nothing may arrive.
    let sink =
        std::env::temp_dir().join(format!("dropterm-hover-report-{}.bin", std::process::id()));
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
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane
            .read(cx)
            .hovered
            .as_ref()
            .is_some_and(|hover| hover.hit.url == "https://one.example")),
        "the hover tracks under a reporting program too"
    );
    // A beat for any wrongly forwarded byte to land, then the
    // silence pin.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let witness = std::fs::read_to_string(&sink).unwrap_or_default();
    assert_eq!(witness, "", "hover never forwards anything to the child");
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_selection_drag_does_not_track_the_hover(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\nhttps://two.example\r\n");
    paint_frame(&mut cx);
    // The drag runs over plain rows, both links out of its path.
    let press = cx.read(|cx| over_cell(pane.read(cx), 3., 2., 0.5));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    let drag = cx.read(|cx| over_cell(pane.read(cx), 4., 20., 0.5));
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        signals.try_recv().is_err(),
        "a drag motion never tracks the hover"
    );
    cx.simulate_mouse_up(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert!(signals.try_recv().is_err(), "nor does the release");

    // The gesture over, the first free motion tracks again.
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals
        .try_recv()
        .expect("the hover resumes after the gesture")
    else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(link.expect("a hit").url, "https://one.example");
    std::mem::forget(terminal);
}

// --- the hovered link's tooltip ask (link-hover spec, criteria 5-6) ---
//
// The window's own tooltip and cursor are the headless harness's
// blind spot (no read exists); what the pins own is the decision the
// pane hands the canvas: the text, the anchor, the none.

#[gpui::test]
fn a_hovered_link_yields_its_tooltip_text_and_an_anchor_under_its_row(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, terminal, pane, _signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let (text, anchor) = cx
        .read(|cx| pane.read(cx).tooltip_request())
        .expect("a hovered link asks for a tooltip");
    assert_eq!(text, "https://one.example");
    // The anchor rides the pointer's x and the hovered row's bottom
    // edge, in window coordinates — the tooltip opens under the
    // link's own row.
    let (origin, cell_height) = cx.read(|cx| {
        let pane = pane.read(cx);
        (
            *pane.viewport_origin.lock().expect("pane origin"),
            pane.terminal
                .lock()
                .expect("engine lock")
                .size()
                .cell_height,
        )
    });
    assert_eq!(anchor.x, on.x);
    assert_eq!(anchor.y, origin.y + gpui::px(cell_height));
    std::mem::forget(terminal);
}

#[gpui::test]
fn no_hovered_link_yields_no_tooltip_request(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, _signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"plain words only\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).tooltip_request()).is_none(),
        "plain text asks for no tooltip"
    );
    // A hovered link that the pointer then leaves stops asking.
    // The second feed lands under the first line, so the link sits
    // on row 1 and row 0 stays plain.
    feed_pane(&terminal, b"https://one.example\r\n\r\n");
    paint_frame(&mut cx);
    let link = cx.read(|cx| over_cell(pane.read(cx), 1., 5., 0.5));
    cx.simulate_mouse_move(link, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).tooltip_request()).is_some(),
        "the stage's own fact: the link hovers"
    );
    let plain = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(plain, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).tooltip_request()).is_none(),
        "the leave stops the ask"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_hovered_tagged_link_yields_the_tagged_address(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, _signals) = staged_pane_with_signals(cx);
    feed_pane(
        &terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\\r\n",
    );
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let (text, _anchor) = cx
        .read(|cx| pane.read(cx).tooltip_request())
        .expect("a hovered tagged link asks for a tooltip");
    assert_eq!(
        text, "https://example.org",
        "the tooltip shows the tagged address, never the label"
    );
    std::mem::forget(terminal);
}
