use super::*;
// --- the byte-compat pin ---

#[test]
fn a_string_answer_serializes_to_todays_exact_bytes() {
    // Today's `text: String` crossed as a bare JSON string; the
    // untagged Text variant must produce the identical bytes or
    // every future serializer of the widened field breaks the
    // wire.
    let bytes = serde_json::to_vec(&SlotContent::Text("cwd is /home/u/src".to_owned()))
        .expect("a text answer serializes");
    assert_eq!(
        bytes,
        b"\"cwd is /home/u/src\"".as_slice(),
        "the string shape serializes as a bare string, today's exact bytes"
    );
}

#[test]
fn a_string_answer_round_trips_through_serde() {
    let content = SlotContent::Text("branch ok".to_owned());
    let bytes = serde_json::to_vec(&content).expect("serializes");
    let back: SlotContent = serde_json::from_slice(&bytes).expect("the bare string parses back");
    assert_eq!(back, content);
}

#[test]
fn a_styled_answer_round_trips_through_serde() {
    let content = SlotContent::Styled {
        spans: vec![
            Span {
                text: " 1.2 MB/s".to_owned(),
                class: None,
                id: None,
                style: vec![
                    Declaration::Color(SlotColor::parse("accent").expect("a token parses")),
                    Declaration::Icon("arrow-down".to_owned()),
                ],
            },
            Span {
                text: "↑".to_owned(),
                class: None,
                id: None,
                style: vec![Declaration::Color(
                    SlotColor::parse("#1f9e7b").expect("a hex parses"),
                )],
            },
        ],
    };
    let bytes = serde_json::to_vec(&content).expect("serializes");
    let back: SlotContent = serde_json::from_slice(&bytes).expect("the styled shape parses back");
    assert_eq!(back, content);
}

#[test]
fn absent_span_keys_serialize_absent_not_null() {
    // The Lua vocabulary's shape: an unset color/icon is an
    // absent key, never a null — the handler-facing shape the
    // docs pin.
    let bytes = serde_json::to_vec(&Span {
        text: "x".to_owned(),
        class: None,
        id: None,
        style: Vec::new(),
    })
    .expect("a bare span serializes");
    assert_eq!(bytes, br#"{"text":"x"}"#.as_slice());
}

// --- SlotColor ---

#[test]
fn a_theme_token_and_a_hex_color_both_parse() {
    assert_eq!(
        SlotColor::parse("accent").expect("a token parses"),
        SlotColor::Token("accent".to_owned())
    );
    assert_eq!(
        SlotColor::parse("#1f9e7b").expect("a hex parses"),
        SlotColor::Hex("#1f9e7b".to_owned())
    );
}

#[test]
fn a_malformed_hex_is_rejected() {
    // Only `#`-prefixed strings carry a syntax rule: exactly
    // `#rrggbb`. Anything else is a theme token, carried verbatim
    // — an unknown token degrades at the painter, like an
    // unknown icon name.
    for raw in ["#gg", "#12", "#12345", "#1234567", "#"] {
        let error = SlotColor::parse(raw).expect_err("a malformed color rejects");
        assert_eq!(error, SlotError::BadColor(raw.to_owned()));
    }
}

#[test]
fn a_color_round_trips_as_its_raw_string() {
    for raw in ["accent", "#1f9e7b"] {
        let color = SlotColor::parse(raw).expect("parses");
        let bytes = serde_json::to_vec(&color).expect("serializes");
        assert_eq!(
            bytes,
            format!("\"{raw}\"").into_bytes().as_slice(),
            "the color crosses as its own string"
        );
    }
}

// --- the closed keyset ---

#[test]
fn an_unknown_span_key_yields_unknown_key() {
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": "x", "bogus": 1 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("an unknown span key rejects");
    assert_eq!(error, SlotError::UnknownKey("bogus".to_owned()));
}

#[test]
fn an_unknown_content_key_yields_unknown_key() {
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": "x" }],
            "bogus": true,
        }),
        &mut Vec::new(),
    )
    .expect_err("an unknown content key rejects");
    assert_eq!(error, SlotError::UnknownKey("bogus".to_owned()));
}

#[test]
fn a_non_string_text_yields_wrong_type() {
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": 3 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("a numeric text rejects");
    assert_eq!(error, SlotError::WrongType("text"));
}

#[test]
fn a_wrong_shaped_hook_yields_wrong_type() {
    // The hooks' own shapes are strict: a non-string class, id,
    // or non-table style is the standing type error. The removed
    // styling keys have no shape rule — they drop with one line.
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": "x", "class": ["warn"] }],
        }),
        &mut Vec::new(),
    )
    .expect_err("a non-string class rejects");
    assert_eq!(error, SlotError::WrongType("class"));
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": "x", "id": 7 }],
        }),
        &mut Vec::new(),
    )
    .expect_err("a non-string id rejects");
    assert_eq!(error, SlotError::WrongType("id"));
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": "x", "style": "bold" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("a non-table style rejects");
    assert_eq!(error, SlotError::WrongType("style"));
    // The removed keys: one line each, the rest renders.
    let mut drops = Vec::new();
    let content = parse_content(
        &json!({
            "kind": "styled",
            "spans": [{ "text": "x", "color": ["accent"], "icon": { "name": "x" } }],
        }),
        &mut drops,
    )
    .expect("the removed keys never reject");
    assert!(drops.len() == 2, "{drops:?}");
    assert!(matches!(content, SlotContent::Styled { .. }));
}

#[test]
fn a_span_that_is_not_an_object_yields_wrong_type() {
    let error = parse_content(
        &json!({
            "kind": "styled",
            "spans": ["plain"],
        }),
        &mut Vec::new(),
    )
    .expect_err("a non-object span rejects");
    assert_eq!(error, SlotError::WrongType("span"));
}

#[test]
fn a_missing_or_wrong_shaped_spans_array_yields_wrong_type() {
    let error = parse_content(&json!({ "kind": "styled" }), &mut Vec::new())
        .expect_err("a missing spans key rejects");
    assert_eq!(error, SlotError::MissingSpans);
    let error = parse_content(&json!({ "spans": "x" }), &mut Vec::new())
        .expect_err("a non-array spans rejects");
    assert_eq!(error, SlotError::WrongType("spans"));
}

#[test]
fn a_non_string_non_object_content_yields_wrong_type() {
    for raw in [json!(42), json!(true), json!([1, 2])] {
        let error = parse_content(&raw, &mut Vec::new()).expect_err("a non-content shape rejects");
        assert_eq!(error, SlotError::WrongType("content"), "for {raw}");
    }
}

// --- the semantic rules ---

#[test]
fn empty_spans_yield_empty_spans() {
    let error =
        validate(&SlotContent::Styled { spans: vec![] }).expect_err("an empty spans list rejects");
    assert_eq!(error, SlotError::EmptySpans);
    let error =
        parse_content(&json!({ "spans": [] }), &mut Vec::new()).expect_err("and at the parse");
    assert_eq!(error, SlotError::EmptySpans);
    // Lua's empty table serializes as an empty object — the only
    // empty list a script can write — so it parses as the empty
    // list and lands on the same rule.
    let error =
        parse_content(&json!({ "spans": {} }), &mut Vec::new()).expect_err("the Lua empty table");
    assert_eq!(error, SlotError::EmptySpans);
}

#[test]
fn too_many_spans_yield_too_many_spans() {
    assert_eq!(MAX_SPANS_PER_ANSWER, 16, "the picked budget stands");
    let spans: Vec<Span> = (0..MAX_SPANS_PER_ANSWER as u64)
        .map(|n| Span {
            text: n.to_string(),
            class: None,
            id: None,
            style: Vec::new(),
        })
        .collect();
    assert!(
        validate(&SlotContent::Styled {
            spans: spans.clone()
        })
        .is_ok(),
        "exactly the budget validates"
    );
    let error = validate(&SlotContent::Styled {
        spans: spans
            .into_iter()
            .chain(std::iter::once(Span {
                text: "over".to_owned(),
                class: None,
                id: None,
                style: Vec::new(),
            }))
            .collect(),
    })
    .expect_err("one past the budget rejects");
    assert_eq!(error, SlotError::TooManySpans);
}

#[test]
fn a_bad_hex_on_a_hand_built_span_yields_bad_color() {
    // Hex is a validated form, but the enum's payloads stay
    // constructible — validate is the gate that catches a hand
    // built bad literal.
    let content = SlotContent::Styled {
        spans: vec![Span {
            text: "x".to_owned(),
            class: None,
            id: None,
            style: vec![Declaration::Color(SlotColor::Hex("#gg".to_owned()))],
        }],
    };
    let error = validate(&content).expect_err("a bad hex rejects");
    assert_eq!(error, SlotError::BadColor("#gg".to_owned()));
}

#[test]
fn a_bad_kind_yields_bad_kind() {
    let error = parse_content(
        &json!({
            "kind": "fancy",
            "spans": [{ "text": "x" }],
        }),
        &mut Vec::new(),
    )
    .expect_err("an unknown kind rejects");
    assert_eq!(error, SlotError::BadKind("fancy".to_owned()));
}

// --- the valid shapes ---

#[test]
fn the_both_shapes_validate() {
    assert_eq!(
        validate(&SlotContent::Text("fine".to_owned())),
        Ok(()),
        "a text answer is always valid"
    );
    assert_eq!(
        validate(&SlotContent::Styled {
            spans: vec![Span {
                text: " 1.2 MB/s".to_owned(),
                class: None,
                id: None,
                style: vec![
                    Declaration::Color(SlotColor::parse("accent").expect("parses")),
                    Declaration::Icon("arrow-down".to_owned()),
                ],
            }]
        }),
        Ok(()),
        "a well-formed styled answer validates"
    );
}

#[test]
fn a_bare_string_parses_as_a_text_answer() {
    assert_eq!(
        parse_content(&json!("cwd is /home/u/src"), &mut Vec::new()).expect("parses"),
        SlotContent::Text("cwd is /home/u/src".to_owned())
    );
}

#[test]
fn a_styled_payload_parses_to_the_typed_content() {
    // The hook model (style-engine SE2): the span's styling rides
    // `class`/`id`/`style` — the engine's validator parsed the
    // inline table at the boundary.
    let mut drops = Vec::new();
    let content = parse_content(
        &json!({
            "kind": "styled",
            "spans": [
                { "text": " 1.2 MB/s", "class": "net metric", "id": "rx",
                  "style": { "font-weight": "bold", "color": "accent" } },
            ],
        }),
        &mut drops,
    )
    .expect("the spec's example parses");
    assert!(drops.is_empty(), "{drops:?}");
    assert_eq!(
        content,
        SlotContent::Styled {
            spans: vec![Span {
                text: " 1.2 MB/s".to_owned(),
                class: Some("net metric".to_owned()),
                id: Some("rx".to_owned()),
                style: vec![
                    Declaration::Weight(crate::core::style_engine::FontWeight::Bold),
                    Declaration::Color(SlotColor::Token("accent".to_owned())),
                ],
            }]
        }
    );
}

#[test]
fn a_span_carrying_a_removed_styling_key_costs_one_line_and_the_rest_renders() {
    // The break (style-engine spec): `color`/`icon` on a span are
    // removed keys — one line each, the key ignored, the rest of
    // the span renders.
    let mut drops = Vec::new();
    let content = parse_content(
        &json!({
            "kind": "styled",
            "spans": [
                { "text": " 1.2 MB/s", "color": "accent", "icon": "arrow-down" },
            ],
        }),
        &mut drops,
    )
    .expect("the span parses by its hooks alone");
    let SlotContent::Styled { spans } = content else {
        panic!("parses");
    };
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].text, " 1.2 MB/s");
    assert_eq!(
        spans[0].style,
        Vec::new(),
        "the removed keys leave no style"
    );
    assert_eq!(
        drops,
        vec![
            "ignoring the removed styling key 'color' on a span; \
                 the 'style' hook replaces it"
                .to_owned(),
            "ignoring the removed styling key 'icon' on a span; \
                 the 'style' hook replaces it"
                .to_owned(),
        ]
    );
}

// --- the render's flatten (the band's byte-compat pin) ---

#[test]
fn plain_text_concatenates_the_span_texts_and_keeps_a_text_whole() {
    assert_eq!(
        SlotContent::Text("cwd is /home/u/src".to_owned()).plain_text(),
        "cwd is /home/u/src",
        "a text answer is its own text"
    );
    assert_eq!(
        SlotContent::Styled {
            spans: vec![
                Span {
                    text: "▼".to_owned(),
                    class: None,
                    id: None,
                    style: vec![
                        Declaration::Color(SlotColor::Token("accent".to_owned())),
                        Declaration::Icon("arrow-down".to_owned()),
                    ],
                },
                Span {
                    text: " 1.2 MB/s".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                },
            ],
        }
        .plain_text(),
        "▼ 1.2 MB/s",
        "the span texts concatenate in order; icons and colors wait for the painter"
    );
}
