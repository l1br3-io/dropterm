use super::*;
// --- the field row (panel-controls, CTL1) ---

#[test]
fn a_field_row_parses_with_all_four_keys() {
    let mut drops = Vec::new();
    let content = parse_panel_content(
        &json!({
            "rows": [{ "field": "q", "placeholder": "Filter…", "value": "cha", "set": 3 }],
        }),
        &mut drops,
    )
    .expect("a field row parses");
    assert!(drops.is_empty(), "a field row costs no line: {drops:?}");
    let PanelContent::Rows { rows } = content else {
        panic!("a rows table parses as Rows");
    };
    assert_eq!(
        rows,
        [PanelItem::Field(PanelField {
            field: "q".to_owned(),
            placeholder: Some("Filter…".to_owned()),
            value: Some("cha".to_owned()),
            set: Some(3),
        })]
    );
}

#[test]
fn a_field_between_text_rows_keeps_the_order() {
    // The hint and the two travelling keys may stand or drop out:
    // a bare `{ field = 'id' }` is a field.
    let content = parse_panel_content(
        &json!({
            "rows": [
                { "text": "above" },
                { "field": "q", "placeholder": "Filter…" },
                { "id": 4, "text": "below" },
                { "field": "go" },
            ],
        }),
        &mut Vec::new(),
    )
    .expect("parses");
    let PanelContent::Rows { rows } = content else {
        panic!("a rows table parses as Rows");
    };
    let entries: Vec<String> = rows
        .iter()
        .map(|item| match item {
            PanelItem::Row(row) => format!("row {:?}", row.id),
            PanelItem::Field(field) => format!("field {}", field.field),
            PanelItem::Chip(chip) => format!("chip {}", chip.chip),
        })
        .collect();
    assert_eq!(
        entries,
        ["row None", "field q", "row Some(4)", "field go"],
        "each entry lays where the answer had it"
    );
    let [PanelItem::Row(above), PanelItem::Field(q), ..] = rows.as_slice() else {
        panic!("the first two entries are a text row and a field");
    };
    assert_eq!(above.spans[0].text, "above", "a text row is unchanged");
    assert_eq!(q.placeholder.as_deref(), Some("Filter…"));
    assert_eq!(
        (q.value.as_deref(), q.set),
        (None, None),
        "the optional keys stand alone"
    );
}

#[test]
fn every_field_bad_shape_yields_its_typed_error() {
    let error = |row: serde_json::Value| {
        parse_panel_content(&json!({ "rows": [row] }), &mut Vec::new())
            .expect_err("a bad field row rejects the whole answer")
    };
    // `field` itself: a string, and not empty.
    assert_eq!(error(json!({ "field": 3 })), PanelError::WrongType("field"));
    assert_eq!(error(json!({ "field": "" })), PanelError::EmptyFieldId);
    // The two optional strings.
    assert_eq!(
        error(json!({ "field": "q", "placeholder": 3 })),
        PanelError::WrongType("placeholder")
    );
    assert_eq!(
        error(json!({ "field": "q", "value": 3, "set": 1 })),
        PanelError::WrongType("value")
    );
    // `set`: a non-negative whole number, nothing else.
    for bad in [json!(-1), json!(1.5), json!("1"), json!(true)] {
        assert_eq!(
            error(json!({ "field": "q", "value": "", "set": bad })),
            PanelError::WrongType("set"),
            "for set = {bad}"
        );
    }
    // A key of the other kind is unknown, and the removed styling
    // keys' leniency is a text row's: they were never a field's.
    assert_eq!(
        error(json!({ "field": "q", "text": "x" })),
        PanelError::UnknownKey("text".to_owned())
    );
    assert_eq!(
        error(json!({ "field": "q", "color": "green" })),
        PanelError::UnknownKey("color".to_owned())
    );
    // `value` and `set` travel together.
    assert_eq!(
        error(json!({ "field": "q", "value": "x" })),
        PanelError::LoneFieldKey("value")
    );
    assert_eq!(
        error(json!({ "field": "q", "set": 1 })),
        PanelError::LoneFieldKey("set")
    );
    // Two fields of one view sharing an id.
    assert_eq!(
        parse_panel_content(
            &json!({ "rows": [{ "field": "q" }, { "text": "x" }, { "field": "q" }] }),
            &mut Vec::new(),
        )
        .expect_err("two fields share an id"),
        PanelError::DuplicateFieldId("q".to_owned())
    );
}

#[test]
fn a_rows_answer_carrying_a_field_round_trips_through_serde() {
    let content = parse_panel_content(
        &json!({
            "rows": [
                { "field": "q", "placeholder": "Filter…" },
                { "id": 2, "text": "row" },
                { "field": "go", "value": "7", "set": 2 },
            ],
        }),
        &mut Vec::new(),
    )
    .expect("parses");
    let back: PanelContent =
        serde_json::from_slice(&serde_json::to_vec(&content).expect("serializes"))
            .expect("round-trips");
    assert_eq!(back, content);
}

// --- the field's docs pins (panel-controls, CTL5) ---

/// The panel-controls spec's Lua example, verbatim: a filter whose
/// field row comes first and whose handler keeps each change and
/// pulls a refresh.
const FIELD_EXAMPLE: &str = "\
local items = { 'alpha', 'bravo', 'charlie' }
local query, set = '', 0
dropterm.panel_view('search', {
  container = 'right-rail',
  title = 'Search',
}, function()
  local rows = {
    { field = 'q', placeholder = 'Filter…', value = query, set = set },
  }
  for _, item in ipairs(items) do
    if item:sub(1, #query) == query then
      rows[#rows + 1] = { text = item }
    end
  end
  return { rows = rows }
end)
dropterm.on('slot-event', function(p)
  if p.slot == 'search' and p.kind == 'input:change' then
    query = p.value
    dropterm.emit('status-refresh')
  end
end)";

#[test]
fn the_docs_carry_the_field_example_verbatim() {
    assert!(
        panel_views_section().contains(FIELD_EXAMPLE),
        "the panel-controls spec's field example must appear verbatim in the docs"
    );
}

/// The next panel answer for `token`: its rows. Panics naming the
/// ask if none lands before the deadline.
fn wait_panel_answer(host: &LuaHost, token: u64) -> Vec<crate::core::lua_host::PanelAnswerRow> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match host.try_event() {
            Some(HostEvent::PanelAnswer {
                token: asked,
                values,
                ..
            }) if asked == token => return values,
            Some(_) => {}
            None => {
                assert!(
                    Instant::now() < deadline,
                    "the panel answer for ask {token} never landed"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

/// One laid entry as a line: `field <id>` or `row <text>`.
fn entry_line(item: &PanelItem) -> String {
    match item {
        PanelItem::Field(field) => format!("field {}", field.field),
        PanelItem::Row(row) => format!(
            "row {}",
            row.spans
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>()
        ),
        PanelItem::Chip(chip) => format!("chip {}", chip.text.as_deref().unwrap_or_default()),
    }
}

/// Run the field example's Lua as a plugin script and drive it as
/// the shell does: one ask, a change of `br` and the refresh it
/// pulls, one more ask. Returns what each ask answered, one line
/// per entry.
fn field_example_answers() -> Vec<Vec<String>> {
    let dir = TempDir::new("field-example");
    fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
    fs::write(
        dir.0.join("example").join("plugin.lua"),
        format!("dropterm = require('dropterm')\n{FIELD_EXAMPLE}"),
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    // Any work item loads the script; the example registers its
    // view and its handler as it loads.
    host.handle().emit(SLOT_EVENT, json!({}));
    wait_event(&host, |event| {
        matches!(event, HostEvent::PanelViewsSync { views }
                if views.iter().any(|view| view.id == "search"))
    });
    let mut asks = Vec::new();
    for (token, change) in [(1, None), (2, Some("br"))] {
        if let Some(text) = change {
            host.panel_input("search", "q", text, false);
            wait_event(&host, |event| matches!(event, HostEvent::SegmentsDirty));
        }
        host.send(crate::core::lua_host::HostCommand::PanelAsk {
            token,
            views: vec!["search".to_owned()],
            mirror: serde_json::Value::Null,
        });
        let values = wait_panel_answer(&host, token);
        let lines: Vec<String> = values
            .iter()
            .filter_map(|row| match &row.content {
                Some(PanelContent::Rows { rows }) => {
                    Some(rows.iter().map(entry_line).collect::<Vec<_>>())
                }
                _ => None,
            })
            .flatten()
            .collect();
        asks.push(lines);
    }
    asks
}

/// The docs' field example is a working filter on this host: the
/// first ask answers the field and the three rows, a change of
/// `br` reaches the owning handler and pulls a refresh, and the
/// next ask answers `bravo` alone.
#[test]
fn the_docs_field_example_filters_through_its_field() {
    assert_eq!(
        field_example_answers(),
        [
            vec![
                "field q".to_owned(),
                "row alpha".to_owned(),
                "row bravo".to_owned(),
                "row charlie".to_owned(),
            ],
            vec!["field q".to_owned(), "row bravo".to_owned()],
        ],
        "the ask's answer carries the field, and the change narrows the rows"
    );
}
