use super::*;
// --- the panel vocabulary (panel-slot, PS1) ---

/// The text row an entry holds: every entry of these pins'
/// answers is one.
fn text_row(item: &PanelItem) -> &PanelRow {
    match item {
        PanelItem::Row(row) => row,
        PanelItem::Field(_) | PanelItem::Chip(_) => panic!("the entry is a text row"),
    }
}

#[test]
fn a_rows_answer_parses_both_row_forms() {
    // The spec example's form: span keys directly on the row.
    // The removed styling keys cost one line each and are
    // ignored (style-engine SE2).
    let mut drops = Vec::new();
    let content = parse_panel_content(
        &json!({
            "kind": "panel",
            "rows": [
                { "text": "ship the spec review" },
                { "text": "walk the dialog", "color": "green", "icon": "◉" },
            ],
        }),
        &mut drops,
    )
    .expect("the spec's example parses");
    let PanelContent::Rows { rows } = content else {
        panic!("a rows table parses as Rows");
    };
    let rows: Vec<_> = rows.iter().map(text_row).collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].spans.len(), 1);
    assert_eq!(rows[0].spans[0].text, "ship the spec review");
    assert_eq!(rows[0].id, None, "positional ids are the stood default");
    assert_eq!(
        drops,
        vec![
            "ignoring the removed styling key 'color' on a row; \
                 the 'style' hook replaces it"
                .to_owned(),
            "ignoring the removed styling key 'icon' on a row; \
                 the 'style' hook replaces it"
                .to_owned(),
        ]
    );

    // The richer form: a spans array per row, with the optional
    // id key.
    let mut drops = Vec::new();
    let content = parse_panel_content(
        &json!({
            "rows": [
                { "id": 7, "class": "task done",
                  "spans": [{ "text": "a" }, { "text": "b" }] },
            ],
        }),
        &mut drops,
    )
    .expect("the spans-array form parses");
    let PanelContent::Rows { rows } = content else {
        panic!("rows");
    };
    let rows: Vec<_> = rows.iter().map(text_row).collect();
    assert_eq!(rows[0].id, Some(7));
    assert_eq!(rows[0].class, Some("task done".to_owned()));
    assert_eq!(rows[0].spans.len(), 2);
    assert!(drops.is_empty(), "{drops:?}");
}

#[test]
fn a_row_style_table_parses_by_the_shared_validator() {
    // The row's inline `style` table parses by the engine's one
    // validator; a bad entry drops its one line, the rest stands.
    let mut drops = Vec::new();
    let content = parse_panel_content(
        &json!({
            "rows": [
                { "text": "x", "style": { "font-weight": "bold", "frob": "y" } },
            ],
        }),
        &mut drops,
    )
    .expect("parses");
    let PanelContent::Rows { rows } = content else {
        panic!("rows");
    };
    let rows: Vec<_> = rows.iter().map(text_row).collect();
    assert_eq!(
        rows[0].style,
        vec![Declaration::Weight(
            crate::core::style_engine::FontWeight::Bold
        )]
    );
    assert_eq!(
        drops,
        vec!["ignoring unknown style property 'frob'".to_owned()]
    );
}

#[test]
fn a_slot_answer_parses_as_the_panel_content() {
    // The additive successor's first arm: flat content stays.
    for raw in [
        json!("plain"),
        json!({ "kind": "styled", "spans": [{ "text": "x" }] }),
    ] {
        let content = parse_panel_content(&raw, &mut Vec::new()).expect("the slot shape parses");
        assert!(matches!(content, PanelContent::Slot(_)), "for {raw}");
    }
}

#[test]
fn every_panel_bad_shape_yields_its_typed_error() {
    // An unknown key on the rows table and on a row.
    let error = parse_panel_content(&json!({ "rows": [], "bogus": 1 }), &mut Vec::new())
        .expect_err("unknown rows-table key");
    assert_eq!(error, PanelError::UnknownKey("bogus".to_owned()));
    let error = parse_panel_content(
        &json!({
            "rows": [{ "text": "x", "bogus": 1 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("unknown row key");
    assert_eq!(error, PanelError::UnknownKey("bogus".to_owned()));

    // A row with neither span keys nor a spans array.
    let error = parse_panel_content(&json!({ "rows": [{ "id": 3 }] }), &mut Vec::new())
        .expect_err("an empty row");
    assert_eq!(error, PanelError::WrongType("row"));

    // Duplicate row ids.
    let error = parse_panel_content(
        &json!({
            "rows": [{ "id": 3, "text": "a" }, { "id": 3, "text": "b" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("duplicate ids");
    assert_eq!(error, PanelError::DuplicateRowId(3));

    // A non-numeric id.
    let error = parse_panel_content(
        &json!({
            "rows": [{ "id": "x", "text": "a" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("non-numeric id");
    assert_eq!(error, PanelError::WrongType("id"));

    // A row span failing the slot rules.
    let error = parse_panel_content(
        &json!({
            "rows": [{ "text": 3 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("non-string text");
    assert_eq!(error, PanelError::Body(SlotError::WrongType("text")));

    // Neither content shape: the slot arm's error, wrapped (the
    // panel answer's body failure is one surface).
    assert_eq!(
        parse_panel_content(&json!(42), &mut Vec::new()).expect_err("non-content"),
        PanelError::Body(SlotError::WrongType("content"))
    );
}

#[test]
fn a_panel_content_round_trips_through_serde() {
    let content = parse_panel_content(
        &json!({
            "kind": "panel",
            "rows": [{ "id": 2, "text": "row" }],
        }),
        &mut Vec::new(),
    )
    .expect("parses");
    let back: PanelContent =
        serde_json::from_slice(&serde_json::to_vec(&content).expect("serializes"))
            .expect("round-trips");
    assert_eq!(back, content);
}
