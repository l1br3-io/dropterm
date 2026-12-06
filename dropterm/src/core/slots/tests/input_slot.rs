use super::*;
// --- the input and pick kinds (input-slot, IS1) ---

#[test]
fn an_input_dialog_parses_with_its_placeholder_and_request_id() {
    // The input-slot spec's own example.
    let mut drops = Vec::new();
    let spec = parse_dialog(
        &json!({
            "kind": "input",
            "title": "New branch",
            "body": [{ "text": "The branch will track origin/main." }],
            "placeholder": "feature/…",
            "request_id": "new-branch",
        }),
        &mut drops,
    )
    .expect("the spec's input example parses");
    assert!(drops.is_empty(), "{drops:?}");
    assert_eq!(spec.title, "New branch");
    assert_eq!(spec.body[0].text, "The branch will track origin/main.");
    assert_eq!(spec.request_id.as_deref(), Some("new-branch"));
    assert_eq!(
        spec.kind,
        DialogKind::Input {
            placeholder: Some("feature/…".to_owned()),
            value: None,
        }
    );
}

#[test]
fn an_input_dialog_seeds_its_field_from_value() {
    let spec = parse_dialog(
        &json!({ "kind": "input", "title": "Rename", "value": "main" }),
        &mut Vec::new(),
    )
    .expect("parses");
    assert_eq!(
        spec.kind,
        DialogKind::Input {
            placeholder: None,
            value: Some("main".to_owned()),
        }
    );
    assert_eq!(spec.request_id, None, "the request_id is optional");
}

#[test]
fn a_pick_dialog_parses_its_items_in_declaration_order() {
    // The input-slot spec's own example, with the style hooks on
    // the second row: the class carries, the inline table parses
    // by the engine's one validator (a bad entry drops its line).
    let mut drops = Vec::new();
    let spec = parse_dialog(
        &json!({
            "kind": "pick",
            "title": "Deploy where?",
            "items": [
                { "id": "staging", "label": "Staging" },
                { "id": "prod", "label": "Production", "class": "danger",
                  "style": { "font-weight": "bold", "frob": "y" } },
            ],
            "request_id": "pick-target",
        }),
        &mut drops,
    )
    .expect("the spec's pick example parses");
    assert_eq!(spec.request_id.as_deref(), Some("pick-target"));
    let DialogKind::Pick { items } = &spec.kind else {
        panic!("a pick table parses as Pick");
    };
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, "staging");
    assert_eq!(items[0].label, "Staging");
    assert_eq!(items[0].class, None);
    assert_eq!(items[0].style, Vec::new());
    assert_eq!(items[1].id, "prod");
    assert_eq!(items[1].label, "Production");
    assert_eq!(items[1].class, Some("danger".to_owned()));
    assert_eq!(
        items[1].style,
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
fn a_button_dialog_takes_a_request_id_and_none_of_the_new_kinds_keys() {
    let spec = parse_dialog(
        &json!({
            "title": "Ping",
            "request_id": "ping-1",
            "buttons": [{ "id": "ok", "label": "OK" }],
        }),
        &mut Vec::new(),
    )
    .expect("the request_id is optional on the button kind too");
    assert_eq!(spec.request_id.as_deref(), Some("ping-1"));
    assert!(matches!(spec.kind, DialogKind::Buttons(buttons) if buttons.len() == 1));
    for key in ["placeholder", "value", "items"] {
        let mut table = json!({
            "title": "Ping",
            "buttons": [{ "id": "ok", "label": "OK" }],
        });
        table[key] = json!(1);
        assert_eq!(
            parse_dialog(&table, &mut Vec::new()).expect_err("a new kind's key rejects"),
            DialogError::UnknownKey(key.to_owned()),
            "'{key}' belongs to another kind"
        );
    }
}

#[test]
fn every_input_and_pick_bad_shape_yields_its_typed_error() {
    let rejected = |table: serde_json::Value| {
        parse_dialog(&table, &mut Vec::new()).expect_err("a bad shape rejects")
    };

    // The kind word: one outside the closed two, the button
    // kind's non-existent word, and a non-string.
    assert_eq!(
        rejected(json!({ "kind": "text", "title": "t" })),
        DialogError::BadDialogKind("text".to_owned())
    );
    assert_eq!(
        rejected(json!({
            "kind": "buttons", "title": "t",
            "buttons": [{ "id": "a", "label": "A" }],
        })),
        DialogError::BadDialogKind("buttons".to_owned())
    );
    assert_eq!(
        rejected(json!({ "kind": 3, "title": "t" })),
        DialogError::WrongType("kind")
    );

    // A key that belongs to another kind.
    assert_eq!(
        rejected(json!({
            "kind": "input", "title": "t",
            "buttons": [{ "id": "a", "label": "A" }],
        })),
        DialogError::UnknownKey("buttons".to_owned())
    );
    assert_eq!(
        rejected(json!({
            "kind": "pick", "title": "t", "items": [{ "id": "a", "label": "A" }],
            "buttons": [{ "id": "b", "label": "B" }],
        })),
        DialogError::UnknownKey("buttons".to_owned())
    );
    assert_eq!(
        rejected(json!({
            "kind": "pick", "title": "t", "items": [{ "id": "a", "label": "A" }],
            "placeholder": "hint",
        })),
        DialogError::UnknownKey("placeholder".to_owned())
    );
    assert_eq!(
        rejected(json!({ "kind": "input", "title": "t", "items": [] })),
        DialogError::UnknownKey("items".to_owned())
    );

    // The items list: missing, wrong-typed, a non-empty object.
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t" })),
        DialogError::WrongType("items")
    );
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t", "items": "staging" })),
        DialogError::WrongType("items")
    );
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t", "items": { "a": 1 } })),
        DialogError::WrongType("items")
    );

    // One item: not an object, an unknown key, the id and label rules.
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t", "items": ["staging"] })),
        DialogError::WrongType("item")
    );
    assert_eq!(
        rejected(json!({
            "kind": "pick", "title": "t",
            "items": [{ "id": "a", "label": "A", "bogus": 1 }],
        })),
        DialogError::UnknownKey("bogus".to_owned())
    );
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t", "items": [{ "label": "A" }] })),
        DialogError::WrongType("id")
    );
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t", "items": [{ "id": "a" }] })),
        DialogError::WrongType("label")
    );
    assert_eq!(
        rejected(json!({
            "kind": "pick", "title": "t",
            "items": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }],
        })),
        DialogError::DuplicateItem("a".to_owned())
    );
    assert_eq!(
        rejected(json!({ "kind": "pick", "title": "t", "items": [{ "id": "", "label": "A" }] })),
        DialogError::EmptyItemId
    );
    assert_eq!(
        rejected(json!({
            "kind": "pick", "title": "t",
            "items": [{ "id": "a", "label": "A", "class": ["danger"] }],
        })),
        DialogError::WrongType("class")
    );

    // The input's two options and the request_id, wrong-typed.
    assert_eq!(
        rejected(json!({ "kind": "input", "title": "t", "placeholder": 3 })),
        DialogError::WrongType("placeholder")
    );
    assert_eq!(
        rejected(json!({ "kind": "input", "title": "t", "value": ["main"] })),
        DialogError::WrongType("value")
    );
    assert_eq!(
        rejected(json!({
            "title": "t", "request_id": 7,
            "buttons": [{ "id": "a", "label": "A" }],
        })),
        DialogError::WrongType("request_id")
    );

    // An empty request_id is no correlation key.
    assert_eq!(
        rejected(json!({
            "title": "t", "request_id": "",
            "buttons": [{ "id": "a", "label": "A" }],
        })),
        DialogError::EmptyRequestId
    );
    assert_eq!(
        rejected(json!({ "kind": "input", "title": "t", "request_id": "" })),
        DialogError::EmptyRequestId
    );
}

#[test]
fn the_item_count_rule_bounds_a_pick_at_one_to_fifty() {
    assert_eq!(MAX_PICK_ITEMS, 50, "the picked cap stands");
    let pick = |count: usize| {
        json!({
            "kind": "pick",
            "title": "t",
            "items": (0..count)
                .map(|n| json!({ "id": format!("item-{n}"), "label": "row" }))
                .collect::<Vec<_>>(),
        })
    };
    assert!(
        parse_dialog(&pick(MAX_PICK_ITEMS), &mut Vec::new()).is_ok(),
        "exactly the cap parses"
    );
    assert_eq!(
        parse_dialog(&pick(MAX_PICK_ITEMS + 1), &mut Vec::new())
            .expect_err("one past the cap rejects"),
        DialogError::BadItemCount(MAX_PICK_ITEMS + 1)
    );
    // Zero, in both forms a script can write: the empty array and
    // Lua's empty table (see `parse_spans`).
    assert_eq!(
        parse_dialog(
            &json!({ "kind": "pick", "title": "t", "items": [] }),
            &mut Vec::new()
        )
        .expect_err("an empty array rejects"),
        DialogError::BadItemCount(0)
    );
    assert_eq!(
        parse_dialog(
            &json!({ "kind": "pick", "title": "t", "items": {} }),
            &mut Vec::new()
        )
        .expect_err("the Lua empty table rejects"),
        DialogError::BadItemCount(0)
    );
}

#[test]
fn the_request_id_rule_bounds_it_at_sixty_four_characters() {
    assert_eq!(MAX_REQUEST_ID_CHARS, 64, "the house id length stands");
    let button = |request_id: String| {
        json!({
            "title": "t", "request_id": request_id,
            "buttons": [{ "id": "ok", "label": "OK" }],
        })
    };
    assert!(
        parse_dialog(&button("r".repeat(MAX_REQUEST_ID_CHARS)), &mut Vec::new()).is_ok(),
        "exactly the cap parses"
    );
    assert_eq!(
        parse_dialog(
            &button("r".repeat(MAX_REQUEST_ID_CHARS + 1)),
            &mut Vec::new()
        )
        .expect_err("one past the cap rejects"),
        DialogError::LongRequestId(MAX_REQUEST_ID_CHARS + 1)
    );
    // The cap counts characters, not bytes.
    assert!(
        parse_dialog(&button("é".repeat(MAX_REQUEST_ID_CHARS)), &mut Vec::new()).is_ok(),
        "sixty-four multibyte characters parse"
    );
}

#[test]
fn an_input_and_a_pick_spec_round_trip_through_serde() {
    for table in [
        json!({
            "kind": "input", "title": "New branch", "placeholder": "feature/…",
            "value": "main", "request_id": "new-branch",
        }),
        json!({
            "kind": "pick", "title": "Deploy where?",
            "items": [{ "id": "prod", "label": "Production", "class": "danger" }],
        }),
    ] {
        let spec = parse_dialog(&table, &mut Vec::new()).expect("parses");
        let back: DialogSpec =
            serde_json::from_slice(&serde_json::to_vec(&spec).expect("serializes"))
                .expect("round-trips");
        assert_eq!(back, spec, "for {table}");
    }
}

#[test]
fn an_absent_request_id_serializes_absent_not_null() {
    let spec = parse_dialog(
        &json!({ "title": "Ping", "buttons": [{ "id": "ok", "label": "OK" }] }),
        &mut Vec::new(),
    )
    .expect("parses");
    let bytes = serde_json::to_vec(&spec).expect("serializes");
    assert!(
        !String::from_utf8_lossy(&bytes).contains("request_id"),
        "an unset key is absent, never a null: {}",
        String::from_utf8_lossy(&bytes)
    );
}

// --- the input and pick kinds' docs pins (input-slot, IS4) ---

/// The input-slot spec's Lua example, verbatim.
const INPUT_EXAMPLE: &str = "\
dropterm.dialog({
  kind = 'input',
  title = 'New branch',
  body = { { text = 'The branch will track origin/main.' } },
  placeholder = 'feature/…',
  request_id = 'new-branch',
})
dropterm.on('slot-event', function(p)
  if p.request_id == 'new-branch' and p.kind == 'input:submit' then
    print('creating branch ' .. p.value)
  end
end)";

/// The input-slot spec's pick example, verbatim.
const PICK_EXAMPLE: &str = "\
dropterm.dialog({
  kind = 'pick',
  title = 'Deploy where?',
  items = {
    { id = 'staging', label = 'Staging' },
    { id = 'prod', label = 'Production', class = 'danger' },
  },
  request_id = 'pick-target',
})
dropterm.on('slot-event', function(p)
  if p.kind == 'pick:select' and p.element_id == 'prod' then
    print('deploying to production')
  end
end)";

#[test]
fn the_docs_carry_the_input_example_verbatim() {
    assert!(
        dialogs_section().contains(INPUT_EXAMPLE),
        "the input-slot spec's Lua example must appear verbatim in the docs"
    );
}

#[test]
fn the_docs_carry_the_pick_example_verbatim() {
    assert!(
        dialogs_section().contains(PICK_EXAMPLE),
        "the input-slot spec's pick example must appear verbatim in the docs"
    );
}

/// Run a docs example's Lua as a plugin script and return the
/// dialog it opens: the docs must teach a shape the port accepts,
/// not merely one that reads well.
fn dialog_opened_by(example: &str) -> DialogSpec {
    let dir = TempDir::new("docs-example");
    fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
    fs::write(
        dir.0.join("example").join("plugin.lua"),
        format!("dropterm = require('dropterm')\n{example}"),
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    // Any work item loads the scripts; the example's top-level
    // call opens its dialog as it loads.
    host.handle().emit(SLOT_EVENT, serde_json::json!({}));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match host.try_event() {
            Some(HostEvent::OpenDialog { spec }) => return spec,
            Some(_) => {}
            None => {
                assert!(
                    Instant::now() < deadline,
                    "the example opens no dialog: {example}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

#[test]
fn the_docs_input_example_opens_the_dialog_it_shows() {
    let spec = dialog_opened_by(INPUT_EXAMPLE);
    assert_eq!(spec.title, "New branch");
    assert_eq!(spec.body[0].text, "The branch will track origin/main.");
    assert_eq!(spec.request_id.as_deref(), Some("new-branch"));
    assert_eq!(
        spec.kind,
        DialogKind::Input {
            placeholder: Some("feature/…".to_owned()),
            value: None,
        }
    );
}

#[test]
fn the_docs_pick_example_opens_the_dialog_it_shows() {
    use crate::core::slots::DialogItem;
    let spec = dialog_opened_by(PICK_EXAMPLE);
    assert_eq!(spec.title, "Deploy where?");
    assert_eq!(spec.request_id.as_deref(), Some("pick-target"));
    assert_eq!(
        spec.kind,
        DialogKind::Pick {
            items: vec![
                DialogItem {
                    id: "staging".to_owned(),
                    label: "Staging".to_owned(),
                    class: None,
                    style: Vec::new(),
                },
                DialogItem {
                    id: "prod".to_owned(),
                    label: "Production".to_owned(),
                    class: Some("danger".to_owned()),
                    style: Vec::new(),
                },
            ],
        }
    );
}

#[test]
fn the_pin_catches_an_undocumented_key() {
    // The pin's own teeth, demonstrated once on a fixture: a
    // section carrying every key but `icon` fails the same
    // checker the real docs pass.
    let mut fixture = String::new();
    for key in DOCUMENTED_KEYS {
        if key != "icon" {
            let _ = writeln!(fixture, "`{key}` row");
        }
    }
    assert_eq!(
        undocumented_in(&fixture, &DOCUMENTED_KEYS),
        Some("icon"),
        "the checker must find a key the fixture omits"
    );
}
