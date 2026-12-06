use super::*;
// --- the event path (the headless proof, slot-contract SL3) ---

/// The documented payload crosses the existing emit arm: a
/// registered `dropterm.on('slot-event', …)` handler receives
/// exactly the four documented keys, no extras, values intact —
/// proven in Lua, where the key count is observable. The first
/// producer is `dialog-slot`; this task ships the contract's
/// proof, nothing UI-side, no new inbound host arm.
#[test]
fn the_slot_event_crosses_the_bus_with_exactly_its_documented_payload() {
    let dir = TempDir::new("slot-event");
    fs::create_dir_all(dir.0.join("listener")).expect("the plugin dir");
    fs::write(
        dir.0.join("listener").join("plugin.lua"),
        format!("{PORT}\n{LISTENER}"),
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    let event = SlotEvent {
        surface: "status".to_owned(),
        slot: "net".to_owned(),
        element_id: "toggle".to_owned(),
        kind: "press".to_owned(),
        request_id: None,
        value: None,
    };
    // The existing LuaHostHandle::emit arm — the event-hooks
    // precedent, no new inbound host command.
    host.handle().emit(
        SLOT_EVENT,
        serde_json::to_value(&event).expect("the payload serializes"),
    );
    let lines = log_until(
        &host,
        |line| line.contains("slot-event payload"),
        Duration::from_secs(5),
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("slot-event payload exact")),
        "the handler must receive exactly the four documented keys with their values: {lines:?}"
    );
}

/// The input and pick words' fixture: one `slot-event` listener
/// that prints each payload's kind and its sorted key list, so
/// the Rust side asserts the count and the names in Lua, where
/// both are observable.
const KEY_LIST_LISTENER: &str = "\
d.on('slot-event', function(p)
  local keys = {}
  for key in pairs(p) do keys[#keys + 1] = key end
  table.sort(keys)
  print(p.kind .. ' carries ' .. table.concat(keys, ' '))
end)";

#[test]
fn the_input_and_pick_words_cross_the_bus_with_their_documented_keys() {
    let dir = TempDir::new("dialog-kinds");
    fs::create_dir_all(dir.0.join("listener")).expect("the plugin dir");
    fs::write(
        dir.0.join("listener").join("plugin.lua"),
        format!("{PORT}\n{KEY_LIST_LISTENER}"),
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    let dialog_event = |kind: &str, request_id: Option<&str>, value: Option<&str>| SlotEvent {
        surface: "dialog".to_owned(),
        slot: "dialog".to_owned(),
        element_id: String::new(),
        kind: kind.to_owned(),
        request_id: request_id.map(str::to_owned),
        value: value.map(str::to_owned),
    };
    let events = [
        dialog_event("input:submit", Some("new-branch"), Some("feature/x")),
        dialog_event("input:dismiss", Some("new-branch"), None),
        dialog_event("pick:select", Some("pick-target"), None),
        dialog_event("pick:dismiss", Some("pick-target"), None),
        dialog_event("input:submit", None, Some("feature/x")),
        dialog_event("pick:select", None, None),
        dialog_event("press", None, None),
    ];
    for event in &events {
        host.handle().emit(
            SLOT_EVENT,
            serde_json::to_value(event).expect("the payload serializes"),
        );
    }
    // The host thread dispatches in order, so the last word ends
    // the run: `press` is the only event carrying that kind.
    let lines = log_until(
        &host,
        |line| line.contains("press carries"),
        Duration::from_secs(5),
    );
    let carried: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.split_once(" carries ").map(|(_, keys)| keys))
        .collect();
    assert_eq!(
        carried,
        [
            "element_id kind request_id slot surface value",
            "element_id kind request_id slot surface",
            "element_id kind request_id slot surface",
            "element_id kind request_id slot surface",
            "element_id kind slot surface value",
            "element_id kind slot surface",
            "element_id kind slot surface",
        ],
        "each word carries exactly its documented keys, in dispatch order"
    );
}

// --- the vocabulary pin (the every_config_key_is_documented
// pattern, slot-contract SL4) ---

/// Where the bands page's words start in [`DOCUMENTED_KEYS`]: the
/// words before it are documented in the typed-answers section,
/// the words from it in the bands page, each in its own page.
const BANDS_PAGE_KEYS_FROM: usize = 58;

/// The pages the slot vocabulary is documented on, concatenated:
/// typed answers, the dialogs, the panel views, the panels, the
/// output channels, state, progress, and the clipboard.
fn slot_docs() -> String {
    let mut docs = String::new();
    docs.push_str(typed_answers_section());
    docs.push_str(dialogs_section());
    docs.push_str(panel_views_section());
    docs.push_str(panels_section());
    docs.push_str(output_section());
    docs.push_str(state_section());
    docs.push_str(progress_section());
    docs.push_str(clipboard_section());
    docs
}

#[test]
fn every_slot_vocabulary_key_is_documented() {
    let (typed_answers, bands) = DOCUMENTED_KEYS.split_at(BANDS_PAGE_KEYS_FROM);
    assert_eq!(
        undocumented_in(&slot_docs(), typed_answers),
        None,
        "a vocabulary key ships undocumented in the slot pages' sections"
    );
    assert_eq!(
        undocumented_in(bands_page(), bands),
        None,
        "a chip, band, or tabs word ships undocumented in docs/docs/bands.md"
    );
}

/// The dialog spec's Lua example, verbatim — the dialog-slot
/// spec's own shape, the docs teaching what the port parses.
const DIALOG_EXAMPLE: &str = "dropterm.dialog({
  title = 'Build finished',
  body  = { { text = 'release build done in 12.4s',
             style = { color = 'green' } } },
  buttons = {
    { id = 'restart', label = 'Restart', class = 'accent' },
    { id = 'dismiss', label = 'Dismiss' },
  },
})";

/// The panel spec's Lua example, verbatim — the panel-slot
/// spec's own shape, the docs teaching what the port parses.
const PANEL_EXAMPLE: &str = "dropterm.panel_view('tasks', {
  container = 'right-rail',
  title = 'Tasks',
}, function(ctx)
  return { kind = 'panel', rows = {
    { text = 'ship the spec review' },
    { text = 'walk the dialog', class = 'task done',
      style = { color = 'green', icon = '◉' } },
  } }
end)";

#[test]
fn the_docs_carry_the_panel_example_verbatim() {
    assert!(
        panel_views_section().contains(PANEL_EXAMPLE),
        "the panel spec's Lua example must appear verbatim in the docs"
    );
}

#[test]
fn the_docs_carry_the_dialog_example_verbatim() {
    assert!(
        dialogs_section().contains(DIALOG_EXAMPLE),
        "the dialog spec's Lua example must appear verbatim in the docs"
    );
}
