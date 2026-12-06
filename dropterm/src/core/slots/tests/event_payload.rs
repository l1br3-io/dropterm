use super::*;
// --- the event payload ---

#[test]
fn the_slot_event_serializes_exactly_its_four_keys() {
    let event = SlotEvent {
        surface: "status".to_owned(),
        slot: "net".to_owned(),
        element_id: "toggle".to_owned(),
        kind: "press".to_owned(),
        request_id: None,
        value: None,
    };
    let value = serde_json::to_value(&event).expect("serializes");
    let keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["surface", "slot", "element_id", "kind"]);
    let back: SlotEvent = serde_json::from_value(value).expect("round-trips");
    assert_eq!(back, event);
}

#[test]
fn a_submit_event_serializes_exactly_its_six_keys() {
    let event = SlotEvent {
        surface: "dialog".to_owned(),
        slot: "dialog".to_owned(),
        element_id: String::new(),
        kind: "input:submit".to_owned(),
        request_id: Some("new-branch".to_owned()),
        value: Some("feature/x".to_owned()),
    };
    let value = serde_json::to_value(&event).expect("serializes");
    let keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "surface",
            "slot",
            "element_id",
            "kind",
            "request_id",
            "value"
        ]
    );
    let back: SlotEvent = serde_json::from_value(value).expect("round-trips");
    assert_eq!(back, event);
}

#[test]
fn a_pick_event_serializes_exactly_its_five_keys() {
    let event = SlotEvent {
        surface: "dialog".to_owned(),
        slot: "dialog".to_owned(),
        element_id: "prod".to_owned(),
        kind: "pick:select".to_owned(),
        request_id: Some("pick-target".to_owned()),
        value: None,
    };
    let value = serde_json::to_value(&event).expect("serializes");
    let keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        ["surface", "slot", "element_id", "kind", "request_id"]
    );
}

#[test]
fn a_submit_without_a_request_id_serializes_exactly_its_five_keys() {
    let event = SlotEvent {
        surface: "dialog".to_owned(),
        slot: "dialog".to_owned(),
        element_id: String::new(),
        kind: "input:submit".to_owned(),
        request_id: None,
        value: Some("feature/x".to_owned()),
    };
    let value = serde_json::to_value(&event).expect("serializes");
    let keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["surface", "slot", "element_id", "kind", "value"]);
}
