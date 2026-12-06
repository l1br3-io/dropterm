use super::*;
// --- a filled tab's class and fill (tab-rows spec; TR13, R10) ---

/// A content wearing the `remote` class and nothing else.
fn remote_class() -> RowContent {
    RowContent {
        class: Some("remote".to_owned()),
        wrap: false,
        items: Vec::new(),
    }
}

/// A `tab.<class>` rule's `background` resolves for the tab that wears
/// the class through its content (tab-rows spec, TR13), active or not,
/// and for no other tab.
#[test]
fn a_tab_class_background_resolves_for_the_tab_that_wears_it() {
    let fill = crate::band::parse_hex("#331122");
    let rows = vec![
        classed_row(1, true, Some(remote_class())),
        classed_row(2, false, Some(remote_class())),
        classed_row(3, false, None),
    ];
    let engine =
        engine_with_rules(&[("tab.remote", serde_json::json!({ "background": "#331122" }))]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].background, fill,
        "the active row's style carries the fill"
    );
    assert_eq!(
        styles[1].background, fill,
        "and the inactive row's carries it"
    );
    assert_eq!(
        styles[2].background, None,
        "and a row without the class carries none"
    );
}

/// A filled tab's class reaches its style node as the badge's does
/// (tab-rows spec, R10): a `tab.<class>` rule's color and weight reach
/// the filled tab alone.
#[test]
fn a_filled_tab_s_class_reaches_its_style_node() {
    let rows = vec![
        classed_row(1, false, Some(remote_class())),
        classed_row(2, false, None),
    ];
    let engine = engine_with_rules(&[(
        "tab.remote",
        serde_json::json!({ "color": "red", "font-weight": "bold" }),
    )]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].color,
        Some(hsla(200, 40, 40)),
        "the filled tab wears its class's rule"
    );
    assert_eq!(styles[0].weight, Some(gpui::FontWeight::BOLD));
    assert_eq!(
        styles[1].color, None,
        "and the tab beside it keeps today's look"
    );
}

/// A replaced tab wears its content's class and none of the badge
/// hook's (tab-rows spec, R9): the badge hook's class reaches the
/// style node only on a tab the app draws, where both classes ride
/// side by side (R10).
#[test]
fn a_replaced_tab_wears_the_content_s_class_and_none_of_the_badge_hook_s() {
    let badge = || TabDecoration {
        class: Some("ssh".to_owned()),
        ..full_decoration()
    };
    let mut rows = vec![
        classed_row(
            1,
            false,
            Some(RowContent {
                class: Some("remote".to_owned()),
                wrap: false,
                items: vec![row_text(hsla(0, 0, 0), "a row")],
            }),
        ),
        classed_row(2, false, Some(remote_class())),
    ];
    rows[0].decoration = Some(badge());
    rows[1].decoration = Some(badge());
    let engine = engine_with_rules(&[
        ("tab.ssh", serde_json::json!({ "color": "red" })),
        ("tab.remote", serde_json::json!({ "font-weight": "bold" })),
    ]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].color, None,
        "a replaced tab wears none of the badge hook's class"
    );
    assert_eq!(
        styles[0].weight,
        Some(gpui::FontWeight::BOLD),
        "and its content's class does reach it"
    );
    assert_eq!(
        styles[1].color,
        Some(hsla(200, 40, 40)),
        "an app-drawn tab wears the badge hook's class beside the content's"
    );
    assert_eq!(
        styles[1].weight,
        Some(gpui::FontWeight::BOLD),
        "with both rules on the one node"
    );
}

/// The active tab keeps its highlight over a class fill (tab-rows
/// spec, TR13): the fill shows on an inactive tab alone.
#[test]
fn an_active_tab_keeps_its_highlight_over_a_class_fill() {
    let pill = hsla(245, 245, 245);
    let fill = hsla(40, 200, 40);
    let style = TabStyle {
        color: None,
        weight: None,
        background: Some(fill),
        badge_color: None,
        badge_background: None,
    };
    assert_eq!(
        row_fill(true, style, pill),
        Some(pill),
        "the active row keeps its highlight"
    );
    assert_eq!(
        row_fill(false, style, pill),
        Some(fill),
        "an inactive row wears its class's fill"
    );
    assert_eq!(
        row_fill(
            false,
            TabStyle {
                background: None,
                ..style
            },
            pill
        ),
        None,
        "an inactive row without a fill paints none"
    );
}

/// A filled tab's text wears the tab's own color and weight unless a
/// span sets its own (tab-rows spec, R10): so an inactive tab's rows
/// dim like its siblings' titles, and a `tab.<class>` rule's `color`
/// and `weight` reach a replaced tab.
#[test]
fn a_span_that_sets_no_color_or_weight_takes_the_tab_s_own() {
    use dropterm::core::style_engine::FontWeight;
    let tab = TabText {
        color: hsla(10, 20, 30),
        weight: Some(gpui::FontWeight::BOLD),
    };
    let bare = RowText {
        runs: Vec::new(),
        color: None,
        background: None,
    };
    let span = |color: Option<gpui::Hsla>, weight| RowRun {
        text: "a".to_owned(),
        color,
        background: None,
        weight,
        slant: None,
        decoration: None,
    };
    assert_eq!(
        run_paint(&span(None, None), &bare, &tab),
        (tab.color, Some(gpui::FontWeight::BOLD)),
        "a span that sets neither takes the tab's own"
    );
    assert_eq!(
        run_paint(
            &span(Some(hsla(200, 40, 40)), Some(FontWeight::Normal)),
            &bare,
            &tab
        ),
        (hsla(200, 40, 40), Some(gpui::FontWeight::NORMAL)),
        "a span that sets its own keeps it"
    );
    let classed = RowText {
        runs: Vec::new(),
        color: Some(hsla(40, 200, 40)),
        background: None,
    };
    assert_eq!(
        run_paint(&span(None, None), &classed, &tab).0,
        hsla(40, 200, 40),
        "the row node's color stands under the tab's own"
    );
}

/// The line count a wrapping tab gets (TR12): the row's height over a
/// line's, floored, and never under one line, whatever the heights.
#[test]
fn lines_that_fit_never_lays_under_one_line() {
    let line = 22.65;
    assert_eq!(
        lines_that_fit(26., line),
        1,
        "the default lane lays one line"
    );
    assert_eq!(
        lines_that_fit(46., line),
        2,
        "a 52 px band's lane, the height the docs name, lays two"
    );
    assert_eq!(lines_that_fit(54., line), 2, "and a taller one two as well");
    assert_eq!(lines_that_fit(0., line), 1, "no height at all is one line");
    assert_eq!(lines_that_fit(-5., line), 1, "and so is a negative one");
    assert_eq!(
        lines_that_fit(f32::NAN, line),
        1,
        "and a height that is not a number"
    );
}

/// A decorated tab wears its badge inside its row, and no other tab
/// wears one.
#[gpui::test]
fn a_decorated_tab_wears_its_badge_and_no_other_tab_does(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let decoration = TabDecoration {
        badge: Some("remote".to_owned()),
        class: None,
        tip: None,
    };
    let mut visual = open_section_with(cx, 2, 0, vec![(2, decoration)]);
    assert!(
        paints(&mut visual, "tab-badge-2"),
        "the decorated tab wears its badge"
    );
    assert!(!paints(&mut visual, "tab-badge-1"), "and no other tab does");
    let row_left = left_of(&mut visual, "tab-row-2");
    let badge_left = left_of(&mut visual, "tab-badge-2");
    let badge_right = right_of(&mut visual, "tab-badge-2");
    let row_right = right_of(&mut visual, "tab-row-2");
    assert!(
        row_left < badge_left && badge_right <= row_right,
        "the badge lays inside its row: {row_left} {badge_left} {badge_right} {row_right}"
    );
}

/// A decorated tab's hover tip stands over its row once the pointer
/// rests there, and only the decorated tab has one.
#[gpui::test]
fn a_decorated_tab_s_tip_stands_on_hover(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let decoration = TabDecoration {
        badge: None,
        class: None,
        tip: Some("A remote shell".to_owned()),
    };
    let mut visual = open_section_with(cx, 2, 0, vec![(1, decoration)]);
    assert!(
        visual.debug_bounds("tab-tip-1").is_none(),
        "no tip before the hover"
    );
    let at = center(&mut visual, "tab-row-1");
    visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    draw(&mut visual);
    assert!(
        visual.debug_bounds("tab-tip-1").is_some(),
        "the hover tip stands"
    );
    assert!(
        visual.debug_bounds("tab-tip-2").is_none(),
        "and only the decorated tab has one"
    );
}

// --- a filled tab (tab-rows spec; TR1, TR5, TR6, TR10) ---

/// A tab row's chip for the strip host, built the way the shell's own
/// chips are: one plain run in the strip's foreground, under the tab's
/// address.
fn row_chip(tab: u32, fg: gpui::Hsla, id: &str, text: &str) -> crate::band::ChipVm {
    crate::band::ChipVm {
        key: crate::band::ChipKey {
            seat: crate::band::ChipSeat::Tab(tab),
            chip: id.to_owned(),
        },
        runs: vec![crate::band::StyledRun {
            text: text.to_owned(),
            color: fg,
            background: None,
            weight: None,
            slant: None,
            decoration: None,
        }],
        badge: None,
        tip: None,
        fill: gpui::Hsla { a: 0.1, ..fg },
        text: fg,
        outline: gpui::Hsla { a: 0.25, ..fg },
        click: crate::band::ChipClick::Press,
    }
}

/// A tab row's text row for the strip host: one plain run per span,
/// each in the strip's foreground.
fn row_spans(fg: gpui::Hsla, spans: &[&str]) -> RowItem {
    RowItem::Text(RowText {
        runs: spans
            .iter()
            .map(|text| RowRun {
                text: (*text).to_owned(),
                color: Some(fg),
                background: None,
                weight: None,
                slant: None,
                decoration: None,
            })
            .collect(),
        color: None,
        background: None,
    })
}

/// A tab row's text row for the strip host: one plain run.
fn row_text(fg: gpui::Hsla, text: &str) -> RowItem {
    row_spans(fg, &[text])
}

/// The filled content the strip pins lay: a chip, then a text row.
fn filled_items(fg: gpui::Hsla, tab: u32, text: &str) -> Vec<RowItem> {
    vec![
        RowItem::Chip(row_chip(tab, fg, "run", "▶")),
        row_text(fg, text),
    ]
}

/// A replaced tab lays its marks, then its rows, then the close glyph,
/// and lays no label and no badge: the rows replace the app's own
/// title (TR5, R9). A tab beside it is the app's own.
#[gpui::test]
fn a_replaced_tab_lays_its_marks_then_its_rows_then_the_close_glyph(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.pinned = vec![1];
        host.marked = vec![(1, Attention::Bell)];
        // The badge hook answered for this tab too: a replaced tab
        // wears none of it.
        host.decorations = vec![(1, full_decoration())];
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: filled_items(fg, 1, "the name"),
            },
        )];
    });
    let marks = visual.debug_bounds("tab-marks-1").expect("the marks lay");
    let chip = visual
        .debug_bounds("tab-chip-1-run")
        .expect("the chip lays");
    let text = visual
        .debug_bounds("tab-text-1-0")
        .expect("the text row lays");
    let close = visual
        .debug_bounds("tab-close-1")
        .expect("the close glyph lays");
    assert!(
        marks.origin.x + marks.size.width <= chip.origin.x
            && chip.origin.x + chip.size.width <= text.origin.x
            && text.origin.x + text.size.width <= close.origin.x,
        "the marks, then the rows, then the close glyph, left to right: {marks:?} {chip:?} {text:?} {close:?}"
    );
    assert!(
        !paints(&mut visual, "tab-label-1"),
        "a replaced tab lays no label"
    );
    assert!(
        !paints(&mut visual, "tab-badge-1"),
        "and wears no badge, though the badge hook answered for it"
    );
    assert!(
        paints(&mut visual, "tab-label-2"),
        "a tab beside it is the app's own"
    );
}

/// A filled tab keeps the width band (TR10, R13): it lies within
/// [`MIN_BUTTON_WIDTH`]..=[`MAX_BUTTON_WIDTH`] by what it holds, short
/// or long, and its neighbours keep their widths when its content
/// changes.
#[gpui::test]
fn a_replaced_tab_keeps_the_width_band_and_never_squeezes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 3, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    let before = row_widths(&mut visual, 3);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            2,
            RowContent {
                class: None,
                wrap: false,
                items: vec![RowItem::Chip(row_chip(2, fg, "run", "▶"))],
            },
        )];
    });
    let short = row_widths(&mut visual, 3);
    assert!(
        paints(&mut visual, "tab-chip-2-run"),
        "the filled tab lays its chip"
    );
    assert!(
        gpui::px(MIN_BUTTON_WIDTH) <= short[1] && short[1] <= gpui::px(MAX_BUTTON_WIDTH),
        "a short content lies inside the band: {:?}",
        short[1]
    );
    assert_eq!(
        (&short[0], &short[2]),
        (&before[0], &before[2]),
        "its neighbours keep their widths"
    );
    let long: Vec<RowItem> = std::iter::once(row_text(fg, LONG_LABEL))
        .chain((0..8).map(|k| RowItem::Chip(row_chip(2, fg, &format!("chip-{k}"), "▶"))))
        .collect();
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            2,
            RowContent {
                class: None,
                wrap: false,
                items: long,
            },
        )];
    });
    let full = row_widths(&mut visual, 3);
    assert!(
        paints(&mut visual, "tab-chip-2-chip-7"),
        "every row of the content lays"
    );
    assert_eq!(
        full[1],
        gpui::px(MAX_BUTTON_WIDTH),
        "a full row sits at the cap, which clips what does not fit"
    );
    assert_eq!(
        (&full[0], &full[2]),
        (&before[0], &before[2]),
        "and still no neighbour moves"
    );
}

/// A replaced tab's hover tip is its name (TR6): the tab lays no title
/// of its own, so the name stands over the row once the pointer rests
/// there.
#[gpui::test]
fn a_replaced_tab_s_hover_tip_is_its_name(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: filled_items(fg, 1, "⇄"),
            },
        )];
    });
    assert!(
        visual.debug_bounds("tab-tip-1").is_none(),
        "no tip before the hover"
    );
    let at = center(&mut visual, "tab-row-1");
    visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    draw(&mut visual);
    assert!(
        visual.debug_bounds("tab-tip-1").is_some(),
        "the tab's name stands as the hover tip"
    );
    assert!(
        visual.debug_bounds("tab-tip-2").is_none(),
        "and only the replaced tab has one"
    );
}

/// The rename box takes a replaced tab's row and hands it back (R8):
/// while the rename is open the row claims the full max width and lays
/// neither its chip nor its text row; closed, the chip lays again.
#[gpui::test]
fn the_rename_box_takes_a_replaced_tab_and_hands_it_back(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), Some(1));
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: filled_items(fg, 1, "the name"),
            },
        )];
    });
    let row = visual.debug_bounds("tab-row-1").expect("the row lays");
    assert_eq!(
        row.size.width,
        gpui::px(MAX_BUTTON_WIDTH),
        "the renamed row claims the full max width"
    );
    assert!(
        !paints(&mut visual, "tab-chip-1-run") && !paints(&mut visual, "tab-text-1-0"),
        "the rename box takes the content's place"
    );
    reframe(&mut visual, &host, |host| host.rename = None);
    assert!(
        paints(&mut visual, "tab-chip-1-run") && paints(&mut visual, "tab-text-1-0"),
        "and hands the row back once it closes"
    );
}

/// A filled tab's text row of two spans lays on one line, its spans
/// side by side (tab-rows spec, R4): as tall as a one-span row, never
/// one line per span.
#[gpui::test]
fn a_text_row_of_two_spans_lays_on_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (host, mut visual, _scroll) = mount_section(cx, 2, 0, 0, Vec::new(), None);
    let (_, fg) = strip_pair(None);
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: vec![row_text(fg, "two spans")],
            },
        )];
    });
    let one = visual
        .debug_bounds("tab-text-1-0")
        .expect("the one-span row lays")
        .size
        .height;
    reframe(&mut visual, &host, |host| {
        host.content = vec![(
            1,
            RowContent {
                class: None,
                wrap: false,
                items: vec![row_spans(fg, &["two ", "spans"])],
            },
        )];
    });
    let two = visual
        .debug_bounds("tab-text-1-0")
        .expect("the two-span row lays")
        .size
        .height;
    assert_eq!(
        two, one,
        "a row of two spans is as tall as one span's: {two:?} against {one:?}"
    );
}
