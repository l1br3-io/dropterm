use super::*;
use dropterm::core::slots::PanelContent;

fn view(id: &str) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: id.to_owned(),
        container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
        panel: None,
        plugin: None,
    }
}

fn key(view: &str, field: &str) -> FieldKey {
    FieldKey {
        view: view.to_owned(),
        field: field.to_owned(),
    }
}

/// A field row: its id, the script's `value` and `set` together
/// or neither, and no hint.
fn field(id: &str, value: Option<&str>, set: Option<u64>) -> PanelItem {
    PanelItem::Field(PanelField {
        field: id.to_owned(),
        placeholder: None,
        value: value.map(str::to_owned),
        set,
    })
}

/// One ask-and-reply round over a rail holding the given views:
/// the dirty pull's ask, then the reply landing fresh.
fn reply(rail: &mut PanelRail, views: &[&str], rows: Vec<PanelAnswerRow>) {
    rail.note_views(views.iter().map(|id| view(id)).collect());
    rail.note_dirty();
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("a dirty rail asks");
    rail.apply_reply(token, false, rows);
}

/// The answer that `view`'s rows are `rows`.
fn rows_of(view: &str, rows: Vec<PanelItem>) -> PanelAnswerRow {
    PanelAnswerRow {
        id: view.to_owned(),
        content: Some(PanelContent::Rows { rows }),
    }
}

fn change(view: &str, field: &str, text: &str, set: Option<u64>) -> FieldChange {
    FieldChange {
        key: key(view, field),
        text: text.to_owned(),
        set,
        placeholder: None,
    }
}

/// A first sight builds from the script's `value`, and from then
/// on a constant `set` never applies again: the typed text stands
/// across any number of replies.
#[test]
fn the_typed_text_stands_across_replies_carrying_a_constant_set() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    let first = vec![rows_of("search", vec![field("q", Some(""), Some(0))])];
    reply(&mut rail, &["search"], first.clone());
    let plan = ledger.plan(&rail.fields(), |_| false);
    assert_eq!(
        plan,
        FieldPlan {
            build: vec![change("search", "q", "", Some(0))],
            ..FieldPlan::default()
        },
        "a first sight builds from the script's value, its set riding the seed"
    );
    ledger.apply(&plan);
    ledger.note_typed(&key("search", "q"), "bra".to_owned());
    for _ in 0..3 {
        reply(&mut rail, &["search"], first.clone());
        let plan = ledger.plan(&rail.fields(), |_| true);
        assert_eq!(
            plan,
            FieldPlan::default(),
            "a constant set never applies again"
        );
    }
    // The typed text is what the ledger keeps: a parked input
    // rebuilds from it.
    assert_eq!(
        ledger.plan(&rail.fields(), |_| false).build,
        [change("search", "q", "bra", Some(0))],
        "the typed text stands"
    );
}

/// A changed `set` applies: the plan names the script's text and
/// the ledger takes it; the same answer again is quiet.
#[test]
fn a_changed_set_applies_and_the_ledger_takes_the_scripts_text() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![field("q", Some(""), Some(0))])],
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    ledger.note_typed(&key("search", "q"), "bra".to_owned());
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![field("q", Some("cha"), Some(1))])],
    );
    let plan = ledger.plan(&rail.fields(), |_| true);
    assert_eq!(
        plan,
        FieldPlan {
            apply: vec![change("search", "q", "cha", Some(1))],
            ..FieldPlan::default()
        },
        "a changed set applies the script's value"
    );
    ledger.apply(&plan);
    assert_eq!(
        ledger.plan(&rail.fields(), |_| false).build,
        [change("search", "q", "cha", Some(1))],
        "the ledger takes the script's text"
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true),
        FieldPlan::default(),
        "the same set again is quiet"
    );
}

/// A nil answer or a vanished view drops the field: the plan
/// names the key in `drop`, and the ledger forgets its text.
#[test]
fn a_nil_answer_or_a_vanished_view_drops_the_field() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    let built = vec![rows_of("search", vec![field("q", None, None)])];
    reply(&mut rail, &["search"], built.clone());
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    reply(
        &mut rail,
        &["search"],
        vec![PanelAnswerRow {
            id: "search".to_owned(),
            content: None,
        }],
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true),
        FieldPlan {
            drop: vec![key("search", "q")],
            ..FieldPlan::default()
        },
        "a nil answer drops the field"
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| true));
    assert_eq!(
        ledger.plan(&[], |_| true),
        FieldPlan::default(),
        "the ledger forgot the field: nothing is left to drop"
    );

    reply(&mut rail, &["search"], built);
    assert_eq!(
        ledger.plan(&rail.fields(), |_| false).build,
        [change("search", "q", "", None)],
        "the field is back as a first sight, seeded from the script"
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    rail.note_views(Vec::new());
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true).drop,
        [key("search", "q")],
        "a vanished view drops its fields"
    );
}

/// An omitted view and a stale reply keep the field: neither
/// changes the rail's content, so the plan is quiet.
#[test]
fn an_omitted_view_and_a_stale_reply_keep_the_field() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    reply(
        &mut rail,
        &["search", "notes"],
        vec![
            rows_of("search", vec![field("q", None, None)]),
            rows_of("notes", vec![field("z", None, None)]),
        ],
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    // The next reply omits `search`: its content keeps.
    reply(
        &mut rail,
        &["search", "notes"],
        vec![rows_of("notes", vec![field("z", None, None)])],
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true),
        FieldPlan::default(),
        "an omitted view keeps its field"
    );
    // A stale reply is dropped whole, whatever it says.
    rail.note_dirty();
    let token = rail
        .requery_due(std::time::Instant::now(), true, None)
        .expect("a dirty rail asks");
    rail.apply_reply(
        token,
        true,
        vec![PanelAnswerRow {
            id: "search".to_owned(),
            content: None,
        }],
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true),
        FieldPlan::default(),
        "a stale reply keeps the field"
    );
    // The plan's teeth, shown in the same breath: a fresh nil
    // answer does drop the field.
    reply(
        &mut rail,
        &["search", "notes"],
        vec![
            PanelAnswerRow {
                id: "search".to_owned(),
                content: None,
            },
            rows_of("notes", vec![field("z", None, None)]),
        ],
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true).drop,
        [key("search", "q")],
        "so the quiet above was the omission and the staleness, not a plan that names nothing"
    );
}

/// The plan names exactly the keys the content names: a field the
/// content gains is built, one it lost is dropped, and a standing
/// one with an unchanged `set` is left alone. The content lists
/// views in registration order and a view's fields in row order.
#[test]
fn the_plan_names_exactly_the_keys_the_content_names() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    reply(
        &mut rail,
        &["notes", "search"],
        vec![
            rows_of("notes", vec![field("z", None, None)]),
            rows_of(
                "search",
                vec![field("old", None, None), field("q", None, None)],
            ),
        ],
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    reply(
        &mut rail,
        &["notes", "search"],
        vec![
            rows_of("notes", vec![field("z", None, None)]),
            rows_of(
                "search",
                vec![
                    field("go", None, None),
                    field("q", None, None),
                    PanelItem::Row(dropterm::core::slots::PanelRow {
                        spans: Vec::new(),
                        id: None,
                        class: None,
                        style: Vec::new(),
                    }),
                ],
            ),
        ],
    );
    let order: Vec<(&str, &str)> = rail
        .fields()
        .iter()
        .map(|entry| (entry.view, entry.field.field.as_str()))
        .collect();
    assert_eq!(
        order,
        [("notes", "z"), ("search", "go"), ("search", "q")],
        "views in registration order, a view's fields in row order"
    );
    let plan = ledger.plan(&rail.fields(), |_| true);
    assert_eq!(
        plan,
        FieldPlan {
            build: vec![change("search", "go", "", None)],
            drop: vec![key("search", "old")],
            ..FieldPlan::default()
        },
        "exactly the keys the content names: one gained, one lost, the rest left alone"
    );
}

/// A parked input rebuilds from the text the ledger kept, its
/// `set` unchanged; parked with a changed `set`, it rebuilds from
/// the script's value.
#[test]
fn a_parked_field_rebuilds_from_the_ledgers_text() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![field("q", Some(""), Some(0))])],
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    ledger.note_typed(&key("search", "q"), "bra".to_owned());
    assert_eq!(
        ledger.plan(&rail.fields(), |_| false),
        FieldPlan {
            build: vec![change("search", "q", "bra", Some(0))],
            ..FieldPlan::default()
        },
        "a parked input rebuilds from the ledger's text"
    );
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![field("q", Some("cha"), Some(1))])],
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| false),
        FieldPlan {
            build: vec![change("search", "q", "cha", Some(1))],
            ..FieldPlan::default()
        },
        "parked with a changed set, the script's value seeds it"
    );
}

/// A changed `set` and a changed hint in one answer are both in
/// the plan: the set's apply does not swallow the hint.
#[test]
fn a_changed_set_and_a_changed_hint_ride_one_answer() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![field("q", Some(""), Some(0))])],
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    reply(
        &mut rail,
        &["search"],
        vec![rows_of(
            "search",
            vec![PanelItem::Field(PanelField {
                field: "q".to_owned(),
                placeholder: Some("Filter…".to_owned()),
                value: Some("cha".to_owned()),
                set: Some(1),
            })],
        )],
    );
    let mut expected = FieldPlan {
        apply: vec![FieldChange {
            placeholder: Some("Filter…".to_owned()),
            ..change("search", "q", "cha", Some(1))
        }],
        ..FieldPlan::default()
    };
    expected
        .hint
        .push((key("search", "q"), Some("Filter…".to_owned())));
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true),
        expected,
        "the set applies and the hint follows"
    );
}

/// A changed hint is in the plan once, and the ledger remembers
/// it: the same hint again is quiet.
#[test]
fn a_changed_hint_is_in_the_plan_once() {
    let mut rail = PanelRail::default();
    let mut ledger = PanelFields::default();
    let hinted = PanelItem::Field(PanelField {
        field: "q".to_owned(),
        placeholder: Some("Filter…".to_owned()),
        value: None,
        set: None,
    });
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![field("q", None, None)])],
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| false));
    reply(
        &mut rail,
        &["search"],
        vec![rows_of("search", vec![hinted.clone()])],
    );
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true).hint,
        [(key("search", "q"), Some("Filter…".to_owned()))],
        "a changed hint is in the plan"
    );
    ledger.apply(&ledger.plan(&rail.fields(), |_| true));
    assert_eq!(
        ledger.plan(&rail.fields(), |_| true),
        FieldPlan::default(),
        "the same hint again is quiet"
    );
}
