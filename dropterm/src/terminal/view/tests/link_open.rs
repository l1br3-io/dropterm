use super::*;
// --- the link modifier (link-open Task 1) ---

#[test]
fn a_held_modifier_is_read_from_the_matching_gpui_flag() {
    // The name-to-flag mapping `chord` applies (input.rs), read the
    // other way: Ctrl is the control flag, Super the platform flag.
    let mut held = gpui::Modifiers::default();
    assert!(!modifier_held(ModifierName::Ctrl, held));
    held.control = true;
    assert!(modifier_held(ModifierName::Ctrl, held));
    assert!(!modifier_held(ModifierName::Super, held));
    held.control = false;
    held.platform = true;
    assert!(modifier_held(ModifierName::Super, held));
    assert!(!modifier_held(ModifierName::Ctrl, held));
    held.shift = true;
    assert!(modifier_held(ModifierName::Shift, held));
    held.alt = true;
    assert!(modifier_held(ModifierName::Alt, held));
}

// --- the link gesture (link-open spec) ---

/// The gesture's pins, one module: the chunk's own `just test
/// link_gesture` reaches exactly these (their names are the chunk's,
/// and none of them carries the filter).
mod link_gesture {
    use super::*;

    /// The link modifier held, as a mouse event's modifiers — built
    /// from the one constant through `chord`, so the pins hold on
    /// every platform.
    fn link_modifiers() -> gpui::Modifiers {
        input::chord(&[dropterm::core::keybinds::LINK_MODIFIER], "").modifiers
    }

    /// The staged pane with its shell channel: one link on the first
    /// row, plain text under it, a second link under that. The menu
    /// site's pins borrow it (`link_rows`).
    pub(super) fn staged_link_pane(
        cx: &mut gpui::TestAppContext,
    ) -> (
        gpui::VisualTestContext,
        Arc<Mutex<Terminal>>,
        Entity<TerminalPane>,
        std::sync::mpsc::Receiver<PaneSignal>,
    ) {
        let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
        feed_pane(
            &terminal,
            b"https://one.example\r\nplain text row\r\nhttps://two.example\r\n",
        );
        paint_frame(&mut cx);
        (cx, terminal, pane, signals)
    }

    /// Every open the pane handed up so far, whatever else rode the
    /// channel beside them (a hover may precede a press).
    fn open_links(signals: &std::sync::mpsc::Receiver<PaneSignal>) -> Vec<(TabId, LinkHit)> {
        let mut opens = Vec::new();
        while let Ok(PaneSignal::OpenLink(id, hit)) = signals.try_recv() {
            opens.push((id, hit));
        }
        opens
    }

    /// The reporting child's witness file, fresh: `cat` behind SGR
    /// mouse tracking records its stdin there.
    fn reporting_sink(tag: &str) -> std::path::PathBuf {
        let sink = std::env::temp_dir().join(format!(
            "dropterm-link-gesture-{tag}-{}.bin",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&sink);
        sink
    }

    /// The staged pane over the reporting child, one link on the
    /// first row and plain text under it.
    fn staged_reporting_link_pane(
        cx: &mut gpui::TestAppContext,
        sink: &std::path::Path,
    ) -> (
        gpui::VisualTestContext,
        Arc<Mutex<Terminal>>,
        Entity<TerminalPane>,
    ) {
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
        feed_pane(&terminal, b"https://one.example\r\nplain text row\r\n");
        paint_frame(&mut cx);
        (cx, terminal, pane)
    }

    #[gpui::test]
    fn a_ctrl_click_on_a_link_sends_open_link_once(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "the press alone opens nothing"
        );
        assert!(
            cx.read(|cx| pane.read(cx).link_gesture.is_some()),
            "the press holds the link until its release"
        );
        cx.simulate_mouse_up(on, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        let opens = open_links(&signals);
        assert_eq!(
            opens.len(),
            1,
            "the release on the link the press took opens it once"
        );
        assert_eq!(opens[0].0, TabId(0));
        assert_eq!(opens[0].1.url, "https://one.example");
        assert_eq!(opens[0].1.kind, LinkKind::Spotted);
        assert!(
            cx.read(|cx| pane.read(cx).link_gesture.is_none()),
            "the gesture ends with its release"
        );
        assert_eq!(selected_columns(&terminal), None, "no selection stands");
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_release_on_plain_text_after_a_link_press_sends_nothing_and_selects_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        let plain = cx.read(|cx| over_cell(pane.read(cx), 1., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_move(plain, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(plain, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "a release off the link opens nothing"
        );
        assert_eq!(selected_columns(&terminal), None, "and selects nothing");
        assert!(
            !cx.read(|cx| pane.read(cx).dragging),
            "the gesture never armed a drag"
        );
        assert!(cx.read(|cx| pane.read(cx).link_gesture.is_none()));
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_release_on_a_different_link_sends_nothing(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let first = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        let second = cx.read(|cx| over_cell(pane.read(cx), 2., 2., 0.5));
        cx.simulate_mouse_down(first, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(second, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "the press and the release must name the same link"
        );
        assert_eq!(
            selected_columns(&terminal),
            None,
            "nothing is selected either"
        );
        // The gesture is spent: a plain click on the pressed link
        // afterwards is nobody's open.
        cx.simulate_mouse_down(first, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(first, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(open_links(&signals).is_empty(), "a plain press never opens");
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_press_with_the_modifier_over_plain_text_still_selects(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let start = cx.read(|cx| over_cell(pane.read(cx), 1., 0., 0.75));
        let end = cx.read(|cx| over_cell(pane.read(cx), 1., 4., 0.25));
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert_eq!(
            selected_columns(&terminal),
            Some((0, 4)),
            "a modifier press over plain text drags a selection, as today"
        );
        assert!(open_links(&signals).is_empty());
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_press_without_the_modifier_on_a_link_still_selects(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let start = cx.read(|cx| over_cell(pane.read(cx), 0., 0., 0.75));
        let end = cx.read(|cx| over_cell(pane.read(cx), 0., 8., 0.25));
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            selected_columns(&terminal),
            Some((0, 8)),
            "a plain press on a link drags a selection, as today"
        );
        assert!(open_links(&signals).is_empty(), "and never opens");
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_double_ctrl_click_on_a_link_sends_open_link_once(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        for _ in 0..2 {
            cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
            cx.simulate_mouse_up(on, gpui::MouseButton::Left, link_modifiers());
            cx.run_until_parked();
        }
        let opens = open_links(&signals);
        assert_eq!(opens.len(), 1, "a double Ctrl+click opens once: {opens:?}");
        assert_eq!(opens[0].1.url, "https://one.example");
        assert_eq!(
            selected_columns(&terminal),
            None,
            "and the second press selects nothing"
        );
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_link_press_whose_release_never_came_opens_nothing_later(cx: &mut gpui::TestAppContext) {
        // The drag's own lost-release rule (a free motion after a
        // press ends it), read for the gesture: a release that never
        // reached the pane must not turn the next plain click on the
        // same link into an open.
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        // No release: the pointer comes back holding nothing.
        cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            cx.read(|cx| pane.read(cx).link_gesture.is_none()),
            "a free motion ends a gesture whose release never came"
        );
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(on, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "the plain click after a lost release opens nothing"
        );
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn with_mouse_reporting_on_a_ctrl_click_on_a_link_forwards_nothing_to_the_child(
        cx: &mut gpui::TestAppContext,
    ) {
        // The reporting child records its stdin: a press, a drag or a
        // release that reached it would land in the witness. The link
        // gesture is the pane's own, start to end.
        let sink = reporting_sink("on-link");
        let (mut cx, terminal, pane) = staged_reporting_link_pane(cx, &sink);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        let along = cx.read(|cx| over_cell(pane.read(cx), 0., 6., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_move(along, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(along, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            !cx.read(|cx| pane.read(cx).reporting_gesture),
            "the pane's own gesture never latches the reporting one"
        );
        // A beat for any wrongly forwarded byte to land, then the
        // silence pin.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let witness = std::fs::read_to_string(&sink).unwrap_or_default();
        assert_eq!(witness, "", "nothing of a link gesture reaches the child");
        std::mem::forget(terminal);
        let _ = std::fs::remove_file(&sink);
    }

    #[gpui::test]
    fn with_mouse_reporting_on_a_ctrl_click_off_a_link_is_forwarded_as_today(
        cx: &mut gpui::TestAppContext,
    ) {
        let sink = reporting_sink("off-link");
        let (mut cx, terminal, pane) = staged_reporting_link_pane(cx, &sink);
        let plain = cx.read(|cx| over_cell(pane.read(cx), 1., 2., 0.5));
        cx.simulate_mouse_down(plain, gpui::MouseButton::Left, link_modifiers());
        let reported = poll_witness_quiet(&sink);
        // Row 1, col 2 is SGR `3;2`, and the control flag rides
        // wherever the link modifier is Ctrl.
        let control = if link_modifiers().control { 16 } else { 0 };
        assert_eq!(
            reported,
            format!("\x1b[<{control};3;2M"),
            "a modifier press off a link is the child's press, as today"
        );
        std::mem::forget(terminal);
        let _ = std::fs::remove_file(&sink);
    }

    #[gpui::test]
    fn with_mouse_reporting_on_a_plain_click_is_still_the_childs(cx: &mut gpui::TestAppContext) {
        let sink = reporting_sink("plain");
        let (mut cx, terminal, pane) = staged_reporting_link_pane(cx, &sink);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, gpui::Modifiers::default());
        let reported = poll_witness_quiet(&sink);
        // Row 0, col 2 is SGR `3;1`.
        assert_eq!(
            reported, "\x1b[<0;3;1M",
            "a plain click on a link is the child's, as today"
        );
        std::mem::forget(terminal);
        let _ = std::fs::remove_file(&sink);
    }
}

// --- the menu's site over a link (link-open Task 5) ---

/// The pin the chunk's `just test link_rows` reaches on the pane's
/// side (beyond the chunk's five: the site's new field has no pin of
/// its own there), alone in a module so the filter selects exactly it.
mod link_rows {
    use super::link_gesture::staged_link_pane;
    use super::*;

    /// The site a menu open reads over a link carries the link under
    /// the clicked cell, and none over plain text.
    #[gpui::test]
    fn menu_site_carries_the_link_under_the_clicked_cell(cx: &mut gpui::TestAppContext) {
        let (cx, terminal, pane, _signals) = staged_link_pane(cx);
        let link_over = |row: f32| {
            cx.read(|cx| {
                let position = over_cell(pane.read(cx), row, 3., 0.5);
                pane.read(cx).menu_site(position).link
            })
        };
        let one = link_over(0.).expect("the first row is a link");
        assert_eq!(one.url, "https://one.example");
        assert_eq!(link_over(1.), None, "plain text carries no link");
        assert_eq!(
            link_over(2.).map(|hit| hit.url).as_deref(),
            Some("https://two.example"),
            "the second link, under the plain row"
        );
        // The engine outlives the pin (the tab pin's teardown note).
        std::mem::forget(terminal);
    }
}
