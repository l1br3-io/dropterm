use super::*;
// --- the dialog vocabulary (dialog-slot, DS1) ---

#[test]
fn a_dialog_spec_parses_with_its_defaults() {
    // The hook model (style-engine SE2): the primary action is
    // the `accent` class; the shipped `accent` flag costs one
    // line and is ignored.
    let mut drops = Vec::new();
    let spec = parse_dialog(
        &json!({
            "title": "Build finished",
            "body": [{ "text": "done in 12.4s", "style": { "color": "green" } }],
            "buttons": [
                { "id": "restart", "label": "Restart", "accent": true, "class": "accent" },
                { "id": "dismiss", "label": "Dismiss" },
            ],
        }),
        &mut drops,
    )
    .expect("the spec's example parses");
    assert_eq!(spec.title, "Build finished");
    assert_eq!(spec.body.len(), 1);
    assert_eq!(spec.body[0].text, "done in 12.4s");
    assert_eq!(
        spec.body[0].style,
        vec![Declaration::Color(SlotColor::Token("green".to_owned()))]
    );
    let DialogKind::Buttons(buttons) = &spec.kind else {
        panic!("a table with no kind word is the button dialog");
    };
    assert_eq!(buttons.len(), 2);
    assert_eq!(
        buttons[0].class,
        Some("accent".to_owned()),
        "the accent class parses"
    );
    assert!(buttons[1].class.is_none());
    assert_eq!(
        drops,
        vec![
            "ignoring the removed styling key 'accent' on a button; \
                 the 'accent' class replaces it"
                .to_owned()
        ]
    );
}

#[test]
fn a_dialog_without_a_body_parses_empty() {
    // The minimal dialog: a title and one button. The body key is
    // optional; absent parses empty.
    let spec = parse_dialog(
        &json!({
            "title": "Ping",
            "buttons": [{ "id": "ok", "label": "OK" }],
        }),
        &mut Vec::new(),
    )
    .expect("parses");
    assert!(spec.body.is_empty());
    let DialogKind::Buttons(buttons) = &spec.kind else {
        panic!("a table with no kind word is the button dialog");
    };
    assert_eq!(buttons.len(), 1);
}

#[test]
fn every_dialog_bad_shape_yields_its_typed_error() {
    // 0 buttons and 4 buttons.
    let error = parse_dialog(
        &json!({
            "title": "t", "buttons": [],
        }),
        &mut Vec::new(),
    )
    .expect_err("zero buttons");
    assert_eq!(error, DialogError::BadButtonCount(0));
    let error = parse_dialog(
        &json!({
            "title": "t",
            "buttons": [
                { "id": "a", "label": "A" }, { "id": "b", "label": "B" },
                { "id": "c", "label": "C" }, { "id": "d", "label": "D" },
            ],
        }),
        &mut Vec::new(),
    )
    .expect_err("four buttons");
    assert_eq!(error, DialogError::BadButtonCount(4));

    // An unknown key on the dialog table and on a button.
    let error = parse_dialog(
        &json!({
            "title": "t", "bogus": 1,
            "buttons": [{ "id": "a", "label": "A" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("unknown dialog key");
    assert_eq!(error, DialogError::UnknownKey("bogus".to_owned()));
    let error = parse_dialog(
        &json!({
            "title": "t",
            "buttons": [{ "id": "a", "label": "A", "bogus": 1 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("unknown button key");
    assert_eq!(error, DialogError::UnknownKey("bogus".to_owned()));

    // A non-string label and a missing title.
    let error = parse_dialog(
        &json!({
            "title": "t",
            "buttons": [{ "id": "a", "label": 3 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("non-string label");
    assert_eq!(error, DialogError::WrongType("label"));

    // Duplicate and empty button ids.
    let error = parse_dialog(
        &json!({
            "title": "t",
            "buttons": [
                { "id": "a", "label": "A" }, { "id": "a", "label": "B" },
            ],
        }),
        &mut Vec::new(),
    )
    .expect_err("duplicate ids");
    assert_eq!(error, DialogError::DuplicateButton("a".to_owned()));
    let error = parse_dialog(
        &json!({
            "title": "t",
            "buttons": [{ "id": "", "label": "A" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("empty id");
    assert_eq!(error, DialogError::EmptyButtonId);

    // A body span failing the slot contract's own rules.
    let error = parse_dialog(
        &json!({
            "title": "t",
            "body": [{ "text": "x", "bogus": 1 }],
            "buttons": [{ "id": "a", "label": "A" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("bad body span");
    assert_eq!(
        error,
        DialogError::Body(SlotError::UnknownKey("bogus".to_owned()))
    );

    // A non-object and a missing title.
    assert_eq!(
        parse_dialog(&json!(42), &mut Vec::new()).expect_err("non-object"),
        DialogError::WrongType("dialog")
    );
    assert_eq!(
        parse_dialog(
            &json!({ "buttons": [{ "id": "a", "label": "A" }] }),
            &mut Vec::new()
        )
        .expect_err("missing title"),
        DialogError::WrongType("title")
    );
}

#[test]
fn a_dialog_spec_round_trips_through_serde() {
    let spec = parse_dialog(
        &json!({
            "title": "t",
            "body": [{ "text": "b", "style": { "icon": "↓" } }],
            "buttons": [{ "id": "ok", "label": "OK", "class": "accent" }],
        }),
        &mut Vec::new(),
    )
    .expect("parses");
    let back: DialogSpec = serde_json::from_slice(&serde_json::to_vec(&spec).expect("serializes"))
        .expect("round-trips");
    assert_eq!(back, spec);
}
