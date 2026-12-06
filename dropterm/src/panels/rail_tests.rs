use super::*;
use dropterm::core::slots::{PanelField, Span};

fn view(id: &str) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: id.to_owned(),
        container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
        panel: None,
        plugin: None,
    }
}

/// The sync arms the boot ask; the ask's token bumps once; an
/// empty registry never fires.
#[test]
fn the_boot_ask_fires_once_and_an_empty_registry_never() {
    let mut rail = PanelRail::default();
    assert!(
        rail.requery_due(std::time::Instant::now(), true, None)
            .is_none(),
        "no views, no ask"
    );
    rail.note_views(vec![view("tasks")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("the boot ask fires");
    assert_eq!(token, 1);
    assert!(
        rail.requery_due(std::time::Instant::now(), true, None)
            .is_none(),
        "the boot ask is spent; the interval has not elapsed"
    );
    assert_eq!(rail.due_views(), vec!["tasks".to_owned()]);
}

/// The stale-degrade: a fresh answer replaces, a nil hides this
/// round, an omitted id keeps its prior, and a stale or
/// superseded reply drops whole.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one token/stale walk over one rail: the guards' whole shape in sequence"
)]
fn replies_apply_under_token_and_stale_guards() {
    use dropterm::core::slots::{SlotContent, Span};
    let mut rail = PanelRail::default();
    rail.note_views(vec![view("tasks")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("the boot ask");
    // A stale reply drops whole — nothing stored.
    rail.apply_reply(
        token,
        true,
        vec![PanelAnswerRow {
            id: "tasks".to_owned(),
            content: Some(PanelContent::Slot(SlotContent::Text("stale".to_owned()))),
        }],
    );
    assert!(
        rail.sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .is_empty()
    );
    // A superseded token drops too.
    rail.apply_reply(
        token + 7,
        false,
        vec![PanelAnswerRow {
            id: "tasks".to_owned(),
            content: Some(PanelContent::Slot(SlotContent::Text(
                "superseded".to_owned(),
            ))),
        }],
    );
    assert!(
        rail.sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .is_empty()
    );
    // The matching fresh reply lands.
    rail.apply_reply(
        token,
        false,
        vec![PanelAnswerRow {
            id: "tasks".to_owned(),
            content: Some(PanelContent::Slot(SlotContent::Text(
                "three tasks".to_owned(),
            ))),
        }],
    );
    let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
    assert_eq!(laid.len(), 1);
    assert_eq!(laid[0].id, "tasks");
    assert_eq!(laid[0].rows.len(), 1);
    assert_eq!(text_row(&laid[0].rows[0]).runs[0].text, "three tasks");
    // The next trip hides it (nil): the section renders nothing.
    let next = rail.requery_due(
        std::time::Instant::now() + dropterm::core::status::SCRIPT_QUERY_INTERVAL,
        true,
        None,
    );
    assert!(next.is_some(), "the interval fires");
    rail.apply_reply(
        next.expect("the token"),
        false,
        vec![PanelAnswerRow {
            id: "tasks".to_owned(),
            content: None,
        }],
    );
    assert!(
        rail.sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .is_empty(),
        "a nil hides this round"
    );
    // A fresh styled answer lays one row per spans row, with the
    // positional press ids.
    let again = rail.requery_due(
        std::time::Instant::now() + 2 * dropterm::core::status::SCRIPT_QUERY_INTERVAL,
        true,
        None,
    );
    rail.apply_reply(
        again.expect("the token"),
        false,
        vec![PanelAnswerRow {
            id: "tasks".to_owned(),
            content: Some(PanelContent::Rows {
                rows: vec![
                    dropterm::core::slots::PanelItem::Row(dropterm::core::slots::PanelRow {
                        spans: vec![Span {
                            text: "one".to_owned(),
                            class: None,
                            id: None,
                            style: Vec::new(),
                        }],
                        id: Some(9),
                        class: None,
                        style: Vec::new(),
                    }),
                    dropterm::core::slots::PanelItem::Row(dropterm::core::slots::PanelRow {
                        spans: vec![Span {
                            text: "two".to_owned(),
                            class: None,
                            id: None,
                            style: Vec::new(),
                        }],
                        id: None,
                        class: None,
                        style: Vec::new(),
                    }),
                ],
            }),
        }],
    );
    let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let rows: Vec<_> = laid[0].rows.iter().map(text_row).collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].press_id, "9", "the script-named id rides");
    assert_eq!(rows[1].press_id, "1", "the positional index stands in");
    assert_eq!(rows[0].runs[0].text, "one");
}

/// The press routing: a registered view's row press yields the
/// exact slot-event payload; a reloaded-away view's press yields
/// nothing — the shell's one line.
#[test]
fn the_press_event_names_the_registered_view_and_drops_the_gone() {
    let mut rail = PanelRail::default();
    assert!(
        rail.press_event("tasks", "0").is_none(),
        "an unregistered view's press is None"
    );
    rail.note_views(vec![view("tasks")]);
    let event = rail.press_event("tasks", "3").expect("registered");
    assert_eq!(
        event,
        dropterm::core::slots::SlotEvent {
            surface: "panel".to_owned(),
            slot: "tasks".to_owned(),
            element_id: "3".to_owned(),
            kind: "press".to_owned(),
            request_id: None,
            value: None,
        },
        "the payload's four keys, exactly"
    );
    rail.note_views(vec![view("git")]);
    assert!(
        rail.press_event("tasks", "3").is_none(),
        "the reload swept the seat — the press is the shell's line"
    );
}

/// A vanished view's section sweeps at the sync; the survivors
/// keep their priors across the gap.
#[test]
fn a_vanished_view_sweeps_and_survivors_keep_their_priors() {
    use dropterm::core::slots::{PanelContent, SlotContent};
    let mut rail = PanelRail::default();
    rail.note_views(vec![view("a"), view("b")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("asks");
    rail.apply_reply(
        token,
        false,
        vec![
            PanelAnswerRow {
                id: "a".to_owned(),
                content: Some(PanelContent::Slot(SlotContent::Text("a's".to_owned()))),
            },
            PanelAnswerRow {
                id: "b".to_owned(),
                content: Some(PanelContent::Slot(SlotContent::Text("b's".to_owned()))),
            },
        ],
    );
    rail.note_views(vec![view("a")]);
    let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
    assert_eq!(laid.len(), 1, "b's section swept with its seat");
    assert_eq!(laid[0].id, "a");
    assert_eq!(
        text_row(&laid[0].rows[0]).runs[0].text,
        "a's",
        "the survivor keeps"
    );
}

/// The text row an entry holds: every entry of these pins'
/// answers is one.
fn text_row(item: &LaidItem) -> &LaidRow {
    match item {
        LaidItem::Row(row) => row,
        LaidItem::Field(_) | LaidItem::Chip(_) => panic!("the entry is a text row"),
    }
}

// --- the field entries in the lay (panel-controls, CTL1) ---

/// A text row of one span, with the id the script named or none.
fn text_item(text: &str, id: Option<u32>) -> PanelItem {
    PanelItem::Row(dropterm::core::slots::PanelRow {
        spans: vec![Span {
            text: text.to_owned(),
            class: None,
            id: None,
            style: Vec::new(),
        }],
        id,
        class: None,
        style: Vec::new(),
    })
}

/// A field row as a bare answer carries it.
fn field_item(id: &str, placeholder: &str) -> PanelItem {
    PanelItem::Field(PanelField {
        field: id.to_owned(),
        placeholder: Some(placeholder.to_owned()),
        value: None,
        set: None,
    })
}

/// The lay keeps a field where the answer had it, as its own
/// entry with no press id, and the positional press ids count it:
/// a view with no field numbers its rows exactly as before.
#[test]
fn the_lay_keeps_a_field_where_the_answer_had_it_and_counts_it_in_the_press_ids() {
    let mut rail = PanelRail::default();
    rail.note_views(vec![view("search")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("the boot ask");
    rail.apply_reply(
        token,
        false,
        vec![PanelAnswerRow {
            id: "search".to_owned(),
            content: Some(PanelContent::Rows {
                rows: vec![
                    field_item("q", "Filter…"),
                    text_item("alpha", None),
                    field_item("go", "Jump to a number"),
                    text_item("bravo", None),
                ],
            }),
        }],
    );
    let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let [section] = laid.as_slice() else {
        panic!("one section: {laid:?}");
    };
    assert_eq!(
        section.rows.len(),
        4,
        "one entry per answer row, in its order"
    );
    let [q, alpha, go, bravo] = section.rows.as_slice() else {
        panic!("four entries: {:?}", section.rows);
    };
    assert_eq!(
        q,
        &LaidItem::Field(PanelField {
            field: "q".to_owned(),
            placeholder: Some("Filter…".to_owned()),
            value: None,
            set: None,
        }),
        "the field lays as the answer gave it: no runs, no press id"
    );
    assert_eq!(
        go,
        &LaidItem::Field(PanelField {
            field: "go".to_owned(),
            placeholder: Some("Jump to a number".to_owned()),
            value: None,
            set: None,
        })
    );
    let (LaidItem::Row(alpha), LaidItem::Row(bravo)) = (alpha, bravo) else {
        panic!("the second and fourth entries are text rows");
    };
    assert_eq!(
        (alpha.press_id.as_str(), bravo.press_id.as_str()),
        ("1", "3"),
        "each field takes a place in the positional ids, so a text row after a field \
             numbers as the entry it is"
    );
    assert_eq!(alpha.runs[0].text, "alpha");
    assert_eq!(bravo.runs[0].text, "bravo");
}

// --- the chip entries in the lay (panel-bands, PB1) ---

/// A chip row as a bare answer carries it: its text, no spans.
fn chip_item(id: &str, text: &str) -> PanelItem {
    PanelItem::Chip(dropterm::core::slots::PanelChip {
        chip: id.to_owned(),
        text: Some(text.to_owned()),
        spans: None,
        badge: None,
        tip: None,
        class: None,
        copy: None,
        action: None,
    })
}

/// The laid chip's id and label, or `None` for any other entry.
fn chip_of(item: &LaidItem) -> Option<(&str, &str)> {
    match item {
        LaidItem::Chip(chip) => Some((chip.chip.as_str(), chip.text.as_deref()?)),
        _ => None,
    }
}

/// The lay keeps a chip where the answer had it, as its own entry
/// with no press id, and the positional press ids count it: a
/// chip takes a place, the field's rule.
#[test]
fn the_lay_keeps_a_chip_where_the_answer_had_it_and_counts_it_in_the_press_ids() {
    let mut rail = PanelRail::default();
    rail.note_views(vec![view("chips")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("the boot ask");
    rail.apply_reply(
        token,
        false,
        vec![PanelAnswerRow {
            id: "chips".to_owned(),
            content: Some(PanelContent::Rows {
                rows: vec![
                    chip_item("clock", "12:30"),
                    text_item("alpha", None),
                    chip_item("cwd", "~"),
                    text_item("bravo", None),
                ],
            }),
        }],
    );
    let laid = rail.sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let [section] = laid.as_slice() else {
        panic!("one section: {laid:?}");
    };
    assert_eq!(
        section.rows.len(),
        4,
        "one entry per answer row, in its order"
    );
    let [clock, alpha, cwd, bravo] = section.rows.as_slice() else {
        panic!("four entries: {:?}", section.rows);
    };
    assert_eq!(
        (chip_of(clock), chip_of(cwd)),
        (Some(("clock", "12:30")), Some(("cwd", "~"))),
        "each chip lays as the answer gave it: no runs, no press id"
    );
    let (LaidItem::Row(alpha), LaidItem::Row(bravo)) = (alpha, bravo) else {
        panic!("the second and fourth entries are text rows");
    };
    assert_eq!(
        (alpha.press_id.as_str(), bravo.press_id.as_str()),
        ("1", "3"),
        "each chip takes a place in the positional ids, so a text row after a chip \
             numbers as the entry it is"
    );
    assert_eq!(alpha.runs[0].text, "alpha");
    assert_eq!(bravo.runs[0].text, "bravo");
}

/// A chip is no field to the field walk and to Tab: the walk names
/// the fields alone, Tab steps over a chip, and a chip's id is no
/// field's.
#[test]
fn a_chip_is_no_field_to_the_walk_and_to_tab() {
    let mut rail = PanelRail::default();
    rail.note_views(vec![view("search")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("the boot ask");
    rail.apply_reply(
        token,
        false,
        vec![PanelAnswerRow {
            id: "search".to_owned(),
            content: Some(PanelContent::Rows {
                rows: vec![
                    field_item("q", "Filter…"),
                    chip_item("clock", "12:30"),
                    field_item("go", "Jump to a number"),
                ],
            }),
        }],
    );
    let walked: Vec<(&str, &str)> = rail
        .fields()
        .iter()
        .map(|field| (field.view, field.field.field.as_str()))
        .collect();
    assert_eq!(walked, [("search", "q"), ("search", "go")]);
    assert_eq!(rail.tab_neighbour("search", "q", false), Some("go"));
    assert_eq!(rail.tab_neighbour("search", "go", true), Some("q"));
    assert_eq!(
        rail.tab_neighbour("search", "clock", false),
        None,
        "a chip's id is no field's"
    );
}

// --- the registry's two readers (panel-bands, PB4) ---

/// A registered view seated in `container`.
fn seated_view(id: &str, container: &str) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: id.to_owned(),
        container: container.to_owned(),
        panel: None,
        plugin: None,
    }
}

/// The registry carries every registered view, the rail's and the
/// bands': the two readers split them, and the ask still names
/// every view, one trip for all.
#[test]
fn the_split_readers_name_their_own_rows_and_the_ask_names_both() {
    let mut rail = PanelRail::default();
    rail.note_views(vec![
        view("rail-a"),
        seated_view("in-band", "chips"),
        view("rail-b"),
        seated_view("strip", "tab-strip"),
    ]);
    let ids = |views: Vec<PanelViewRow>| {
        views
            .into_iter()
            .map(|view| view.id)
            .collect::<Vec<String>>()
    };
    assert_eq!(ids(rail.rail_views()), ["rail-a", "rail-b"]);
    let in_band = |band: &str| -> Vec<String> {
        rail.band_views(band)
            .into_iter()
            .map(|view| view.id.clone())
            .collect()
    };
    assert_eq!(in_band("chips"), ["in-band"]);
    assert_eq!(in_band("tab-strip"), ["strip"]);
    assert!(in_band("nowhere").is_empty());
    assert_eq!(
        rail.due_views(),
        ["rail-a", "in-band", "rail-b", "strip"],
        "the ask names both, in registration order"
    );
}

// --- the ask's two inputs (panel-bands, PB5) ---

/// The interval and the floor, for the pins' clocks.
const INTERVAL: std::time::Duration = dropterm::core::status::SCRIPT_QUERY_INTERVAL;
const FLOOR: std::time::Duration = MIRROR_ASK_FLOOR;

/// The status mirror with `scrolled_back` lines.
fn mirror(scrolled_back: u32) -> serde_json::Value {
    serde_json::json!({ "scrolled_back": scrolled_back })
}

/// A rail over one view seated in `container`, its boot ask spent
/// at `t0` carrying `mirror`.
fn asked_rail(
    container: &str,
    t0: std::time::Instant,
    mirror: Option<&serde_json::Value>,
) -> PanelRail {
    let mut rail = PanelRail::default();
    rail.note_views(vec![seated_view("v", container)]);
    rail.requery_due(t0, true, mirror).expect("the boot ask");
    rail
}

#[test]
fn hidden_nothing_fires_but_the_boot_ask_once() {
    let t0 = std::time::Instant::now();
    let mut rail = PanelRail::default();
    rail.note_views(vec![seated_view("v", "chips")]);
    assert_eq!(
        rail.requery_due(t0, false, Some(&mirror(0))),
        Some(1),
        "the boot ask fires once at launch, so the first summon paints"
    );
    assert!(
        rail.requery_due(t0, false, Some(&mirror(9))).is_none(),
        "not a mirror change"
    );
    rail.note_dirty();
    assert!(
        rail.requery_due(t0, false, None).is_none(),
        "not a dirty pull"
    );
    assert!(
        rail.requery_due(t0 + 2 * INTERVAL, false, None).is_none(),
        "not the interval"
    );
    assert_eq!(
        rail.requery_due(t0 + 2 * INTERVAL, true, None),
        Some(2),
        "shown, the pull that waited fires"
    );
}

#[test]
fn a_show_arms_one_ask_and_it_spends() {
    let t0 = std::time::Instant::now();
    let mut rail = asked_rail("right-rail", t0, None);
    assert!(
        rail.requery_due(t0, true, None).is_none(),
        "shown by itself asks nothing: the turn arms the ask"
    );
    rail.note_shown();
    assert_eq!(rail.requery_due(t0, true, None), Some(2), "the show's ask");
    assert!(rail.requery_due(t0, true, None).is_none(), "spent");
}

#[test]
fn a_changed_mirror_asks_once_the_floor_has_passed_and_never_inside_it() {
    let t0 = std::time::Instant::now();
    let mut rail = asked_rail("chips", t0, Some(&mirror(0)));
    assert!(
        rail.requery_due(t0 + FLOOR / 2, true, Some(&mirror(9)))
            .is_none(),
        "inside the floor"
    );
    assert_eq!(
        rail.requery_due(t0 + FLOOR, true, Some(&mirror(9))),
        Some(2),
        "the floor passed and the mirror changed"
    );
    assert!(
        rail.requery_due(t0 + 3 * FLOOR, true, Some(&mirror(9)))
            .is_none(),
        "an unchanged mirror fires nothing"
    );
    assert_eq!(
        rail.requery_due(t0 + FLOOR + INTERVAL, true, Some(&mirror(9))),
        Some(3),
        "the interval fires with no change"
    );
}

#[test]
fn a_registry_of_rail_views_alone_never_asks_on_the_mirror() {
    let t0 = std::time::Instant::now();
    let mut rail = asked_rail("right-rail", t0, Some(&mirror(0)));
    assert!(
        rail.requery_due(t0 + 3 * FLOOR, true, Some(&mirror(9)))
            .is_none(),
        "no band view watches the mirror"
    );
    assert_eq!(
        rail.requery_due(t0 + INTERVAL, true, Some(&mirror(9))),
        Some(2),
        "the interval still fires"
    );
}

#[test]
fn a_registry_of_left_rail_views_alone_never_asks_on_the_mirror() {
    // The left rail is a rail (left-rail spec): its views are asked
    // on the rail's cadence, and no mirror change re-asks them.
    let t0 = std::time::Instant::now();
    let mut rail = asked_rail("left-rail", t0, Some(&mirror(0)));
    assert!(
        rail.requery_due(t0 + 3 * FLOOR, true, Some(&mirror(9)))
            .is_none(),
        "no rail view watches the mirror, on either rail"
    );
    assert_eq!(
        rail.requery_due(t0 + INTERVAL, true, Some(&mirror(9))),
        Some(2),
        "the interval still fires"
    );
}

#[test]
fn views_on_lists_each_rail_s_rows_and_rail_views_is_the_right_s() {
    // One registry, one row list (left-rail spec): the per-rail
    // read hands each rail its own rows, in registration order,
    // and a band's view reaches neither.
    let mut rail = PanelRail::default();
    rail.note_views(vec![
        view("tasks"),
        seated_view("notes", "left-rail"),
        view("git"),
        seated_view("chips", "chips"),
    ]);
    let ids =
        |rows: Vec<PanelViewRow>| -> Vec<String> { rows.into_iter().map(|row| row.id).collect() };
    assert_eq!(
        ids(rail.views_on(dropterm::core::lua_host::PanelSeat::RightRail)),
        ["tasks", "git"],
        "the right rail's rows"
    );
    assert_eq!(
        ids(rail.views_on(dropterm::core::lua_host::PanelSeat::LeftRail)),
        ["notes"],
        "the left rail's rows"
    );
    assert_eq!(
        rail.rail_views(),
        rail.views_on(dropterm::core::lua_host::PanelSeat::RightRail)
    );
}

#[test]
fn hidden_a_changed_mirror_asks_nothing_and_the_show_carries_the_new_mirror() {
    let t0 = std::time::Instant::now();
    let mut rail = asked_rail("chips", t0, Some(&mirror(0)));
    assert!(
        rail.requery_due(t0 + 3 * INTERVAL, false, Some(&mirror(9)))
            .is_none(),
        "hidden, the mirror's change waits"
    );
    rail.note_shown();
    assert_eq!(
        rail.requery_due(t0 + 3 * INTERVAL, true, Some(&mirror(9))),
        Some(2),
        "one ask at the show"
    );
    assert!(
        rail.requery_due(t0 + 3 * INTERVAL + FLOOR, true, Some(&mirror(9)))
            .is_none(),
        "the mirror that ask carried is the baseline"
    );
}

// --- the chip fit (panel-bands, PB6) ---

/// One chip's widths: `natural` as written, half of it elided.
fn width_of(natural: f32) -> ChipWidth {
    ChipWidth {
        natural,
        elided: natural / 2.0,
    }
}

/// The fit over chips whose widths are given in order, no gap:
/// each row as `(index, elided)`.
fn fit(width: f32, rows: usize, widths: &[f32]) -> Vec<Vec<(usize, bool)>> {
    fit_chips(width, rows, 0.0, widths, |&natural| width_of(natural))
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|place| (place.index, place.elided))
                .collect()
        })
        .collect()
}

#[test]
fn chips_lay_in_order_and_wrap_onto_further_rows() {
    assert_eq!(
        fit(100.0, 2, &[30.0, 30.0, 30.0, 30.0]),
        [vec![(0, false), (1, false), (2, false)], vec![(3, false)]],
        "a row fills until the next chip does not fit, then wraps"
    );
    assert_eq!(
        fit(100.0, 1, &[30.0, 30.0, 30.0]),
        [vec![(0, false), (1, false), (2, false)]],
        "one row at the default height"
    );
}

/// The fit behind leading chips that drop first (panel-bands
/// decision 8): on overflow they give their seats in order, before
/// the fit's own end drops, so the chips after them stand.
#[test]
fn the_leading_chips_that_drop_first_give_their_seats_in_order_before_the_end_drops() {
    let widths: [f32; 4] = [30.0; 4];
    let leading = |width: f32, drops_first: usize| {
        fit_chips_leading(
            width,
            1,
            0.0,
            &widths,
            |&natural| width_of(natural),
            drops_first,
        )
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|place| (place.index, place.elided))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>()
    };
    // Four chips of 30 px in a 100 px row: the fourth does not
    // fit, and one elision frees too little to seat it.
    assert_eq!(
        fit(100.0, 1, &[30.0, 30.0, 30.0, 30.0]),
        [vec![(0, false), (1, false), (2, false)]],
        "plain, the fourth drops"
    );
    assert_eq!(
        leading(100.0, 0),
        [vec![(0, false), (1, false), (2, false)]],
        "with none counted, the first chip is a chip like any other"
    );
    assert_eq!(
        leading(100.0, 1),
        [vec![(1, false), (2, false), (3, false)]],
        "one counted: it gives its seat, and the other three stand"
    );
    assert_eq!(
        leading(100.0, 2),
        [vec![(1, false), (2, false), (3, false)]],
        "two counted: the first gives its seat, and that seats the rest"
    );
    // With room for every chip the leaders stand.
    assert_eq!(
        leading(130.0, 2),
        [vec![(0, false), (1, false), (2, false), (3, false)]]
    );
    // When the rest overflow too, the end drops after the leaders.
    assert_eq!(leading(70.0, 1), [vec![(1, false), (2, false)]]);
    assert_eq!(
        leading(60.0, 2),
        [vec![(2, false), (3, false)]],
        "both leaders give their seats in turn, and the end two stand"
    );
    // A row too narrow for the first chip alone: the next chip
    // takes its seat, elided.
    assert_eq!(leading(20.0, 1), [vec![(1, true)]]);
}

#[test]
fn on_an_overflowing_row_the_longest_elides_first() {
    assert_eq!(
        fit(100.0, 1, &[40.0, 30.0, 20.0, 30.0]),
        [vec![(0, true), (1, false), (2, false), (3, false)]],
        "the longest chip on the row gives its text half to seat the next"
    );
}

#[test]
fn an_overflowing_chip_no_elision_seats_drops_and_costs_no_space() {
    assert_eq!(
        fit(100.0, 1, &[40.0, 30.0, 20.0, 70.0, 10.0]),
        [vec![(0, false), (1, false), (2, false), (4, false)]],
        "the 70 px chip drops, nothing elides for it, and the 10 px chip after takes the room"
    );
    assert_eq!(
        fit(100.0, 1, &[40.0, 30.0, 20.0, 60.0]),
        [vec![(0, false), (1, false), (2, false)]],
        "one elision is the remedy; when it does not seat the chip, the chip drops and the row stands as it was"
    );
}

#[test]
fn the_overflowing_chip_itself_elides_when_it_is_the_longest() {
    assert_eq!(
        fit(100.0, 1, &[200.0]),
        [vec![(0, true)]],
        "a chip wider than the band alone elides to its half"
    );
    assert_eq!(
        fit(100.0, 1, &[40.0, 30.0, 45.0]),
        [vec![(0, false), (1, false), (2, true)]],
        "the longest is the one at the door: it elides, and the row does not"
    );
    assert!(
        fit(10.0, 1, &[30.0, 30.0]).is_empty(),
        "nothing fits, nothing lays"
    );
}

#[test]
fn the_gap_counts_and_the_rows_follow_the_height() {
    let widths = [30.0, 30.0, 30.0, 30.0];
    let laid = fit_chips(100.0, 1, 5.0, &widths, |&natural| width_of(natural));
    assert_eq!(
        laid,
        [vec![
            ChipPlace {
                index: 0,
                elided: false
            },
            ChipPlace {
                index: 1,
                elided: false
            },
            ChipPlace {
                index: 2,
                elided: false
            },
        ]],
        "three chips and two gaps fill 100 px; the fourth would need elision it cannot afford alone"
    );
    assert_eq!(band_rows(28), 1);
    assert_eq!(band_rows(56), 2);
    assert_eq!(band_rows(100), 3);
    assert_eq!(band_rows(20), 1, "the floor's band still lays one row");
}

#[test]
fn a_chip_too_wide_for_any_row_wraps_elided_onto_the_next_row() {
    // Two rows, and a chip wider than the band itself: it takes
    // the next row elided, and never squeezes the row before it.
    assert_eq!(
        fit(100.0, 2, &[30.0, 140.0, 20.0]),
        [vec![(0, false)], vec![(1, true), (2, false)]],
        "the wide chip wraps elided and the row before it stands whole"
    );
    // One row: no row to wrap to, so the last row's own remedy
    // seats it, elided beside the first.
    assert_eq!(fit(100.0, 1, &[30.0, 140.0]), [vec![(0, false), (1, true)]]);
}

/// Tab's order and wrap (panel-controls): a view's fields in row
/// order, next and previous, wrapping at both ends; a lone field
/// is its own neighbour; an unknown id, or a view without content,
/// names none.
#[test]
fn tab_moves_through_a_views_fields_in_row_order_and_wraps() {
    let mut rail = PanelRail::default();
    rail.note_views(vec![view("search"), view("notes")]);
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("the boot ask");
    rail.apply_reply(
        token,
        false,
        vec![PanelAnswerRow {
            id: "search".to_owned(),
            content: Some(PanelContent::Rows {
                rows: vec![
                    field_item("q", "Filter…"),
                    text_item("alpha", None),
                    field_item("go", "Jump"),
                    text_item("bravo", None),
                    field_item("z", "Last"),
                ],
            }),
        }],
    );
    assert!(
        rail.has_content("search") && !rail.has_content("notes"),
        "a view that answered has content; a view that never did has none"
    );
    assert_eq!(
        rail.tab_neighbour("search", "q", false),
        Some("go"),
        "the next field in row order, the text rows skipped"
    );
    assert_eq!(rail.tab_neighbour("search", "go", false), Some("z"));
    assert_eq!(
        rail.tab_neighbour("search", "z", false),
        Some("q"),
        "the list wraps at its end"
    );
    assert_eq!(
        rail.tab_neighbour("search", "q", true),
        Some("z"),
        "and backwards at its start"
    );
    assert_eq!(rail.tab_neighbour("search", "go", true), Some("q"));
    assert_eq!(
        rail.tab_neighbour("search", "nope", false),
        None,
        "an id the view does not hold"
    );
    assert_eq!(
        rail.tab_neighbour("notes", "q", false),
        None,
        "a view with no content"
    );
}
