use super::*;
// --- the state store and its caps (plugin-storage STO1) ---

/// One store of a single plugin holding one key, the shape the
/// write tests hand back and forth.
fn one_key_state(plugin: &str, key: &str, value: serde_json::Value) -> StateValues {
    StateValues::from([(plugin.to_owned(), BTreeMap::from([(key.to_owned(), value)]))])
}

#[test]
fn missing_state_reads_empty_silently() {
    let dir = TempDir::new("state-missing");
    let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
    assert!(values.is_empty());
    assert!(logs.is_empty());
}

#[test]
fn malformed_state_reads_empty_with_one_line_naming_the_file() {
    let dir = TempDir::new("state-bad");
    dir.write(STATE_FILE_NAME, "{");
    let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
    assert!(values.is_empty());
    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(
        logs[0].starts_with("plugins-state.json is not valid JSON: "),
        "{logs:?}"
    );
}

#[test]
fn non_object_state_root_reads_empty_with_one_line_naming_the_file() {
    let dir = TempDir::new("state-array");
    dir.write(STATE_FILE_NAME, r#"["p"]"#);
    let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
    assert!(values.is_empty());
    assert_eq!(
        logs,
        vec!["plugins-state.json is not an object; starting empty".to_owned()]
    );
}

#[test]
fn wrong_shaped_state_entries_are_one_line_each_and_the_rest_loads() {
    let dir = TempDir::new("state-entry");
    dir.write(
        STATE_FILE_NAME,
        r#"{ "good": { "runs": 3, "last-run": { "at": 7, "ok": true } },
                "bad": 5, "worse": [] }"#,
    );
    let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
    assert_eq!(values.keys().collect::<Vec<_>>(), vec!["good"]);
    assert_eq!(values["good"]["runs"], json!(3));
    assert_eq!(values["good"]["last-run"], json!({ "at": 7, "ok": true }));
    assert_eq!(
        logs,
        vec![
            "plugins-state.json: dropping 'bad' entries (expected an object)".to_owned(),
            "plugins-state.json: dropping 'worse' entries (expected an object)".to_owned(),
        ]
    );
}

#[test]
fn state_round_trips_every_storable_type_and_writes_pretty() {
    let dir = TempDir::new("state-roundtrip");
    let path = dir.0.join(STATE_FILE_NAME);
    let plugin = BTreeMap::from([
        ("runs".to_owned(), json!(4)),
        ("ratio".to_owned(), json!(2.5)),
        ("ok".to_owned(), json!(true)),
        ("name".to_owned(), json!("x")),
        ("tags".to_owned(), json!(["a", 1])),
        (
            "last-run".to_owned(),
            json!({ "at": 1_735_000_000_i64, "ok": true }),
        ),
        ("nothing".to_owned(), json!({})),
    ]);
    let mut values = StateValues::new();
    values.insert("uptime-helpers".to_owned(), plugin);
    values.insert("quiet".to_owned(), BTreeMap::new());

    write_state(&path, &values).expect("write state");
    let text = fs::read_to_string(&path).expect("read the file back");
    assert!(
        text.starts_with(concat!(
            "{\n  \"quiet\": {},\n  \"uptime-helpers\": {\n",
            "    \"last-run\": {\n      \"at\": 1735000000,\n      \"ok\": true\n    },\n",
            "    \"name\": \"x\",\n    \"nothing\": {},\n",
        )),
        "pretty-printed, two-space indent, keys sorted: {text:?}"
    );
    let (read_back, logs) = read_state(&path);
    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(read_back, values);
}

#[test]
fn state_write_replaces_whole_and_leaves_no_temp_file() {
    let dir = TempDir::new("state-atomic");
    let path = dir.0.join(STATE_FILE_NAME);
    let first = one_key_state("p", "k", json!("first"));
    write_state(&path, &first).expect("first write");
    let second = one_key_state("q", "k", json!("second"));
    write_state(&path, &second).expect("second write");

    let (values, logs) = read_state(&path);
    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(values, second, "the rename replaced the file whole");
    let entries: Vec<String> = fs::read_dir(&dir.0)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("a UTF-8 name")
        })
        .collect();
    assert_eq!(
        entries,
        vec![STATE_FILE_NAME.to_owned()],
        "no temp file left behind"
    );
}

#[test]
fn a_state_write_that_cannot_start_leaves_the_target_untouched() {
    let dir = TempDir::new("state-torn");
    let path = dir.0.join(STATE_FILE_NAME);
    let first = one_key_state("p", "k", json!("first"));
    write_state(&path, &first).expect("first write");
    // The temp path occupied by a directory: the write fails before
    // any byte of the target moves.
    fs::create_dir_all(dir.0.join(format!("{STATE_FILE_NAME}.tmp")))
        .expect("the temp path as a dir");
    let second = one_key_state("p", "k", json!("second"));

    assert!(
        write_state(&path, &second).is_err(),
        "the temp file cannot be written over a directory"
    );
    let (values, logs) = read_state(&path);
    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(values, first, "a failed write never touches the target");
}

#[test]
fn the_state_caps_are_the_ruled_numbers() {
    assert_eq!(MAX_STATE_KEYS_PER_PLUGIN, 256);
    assert_eq!(MAX_STATE_KEY_BYTES, 128);
    assert_eq!(MAX_STATE_VALUE_BYTES, 64 * 1024);
}

#[test]
fn a_state_key_of_128_bytes_passes_and_one_byte_more_refuses() {
    let fits = "k".repeat(MAX_STATE_KEY_BYTES);
    assert_eq!(state_cap_broken(&fits, &json!(1), 1), None);
    assert_eq!(
        state_cap_broken(&"k".repeat(MAX_STATE_KEY_BYTES + 1), &json!(1), 1),
        Some(StateCap::KeyBytes)
    );
    // Bytes, not characters: two-byte letters count double.
    assert_eq!(state_cap_broken(&"é".repeat(64), &json!(1), 1), None);
    assert_eq!(
        state_cap_broken(&"é".repeat(65), &json!(1), 1),
        Some(StateCap::KeyBytes)
    );
}

#[test]
fn a_state_value_of_64_kib_passes_and_one_byte_more_refuses() {
    // A JSON string of n plain characters serializes to n + 2 bytes.
    let fits = json!("x".repeat(MAX_STATE_VALUE_BYTES - 2));
    assert_eq!(state_cap_broken("k", &fits, 1), None);
    let over = json!("x".repeat(MAX_STATE_VALUE_BYTES - 1));
    assert_eq!(state_cap_broken("k", &over, 1), Some(StateCap::ValueBytes));
}

#[test]
fn a_plugins_256th_key_passes_and_a_257th_refuses() {
    assert_eq!(
        state_cap_broken("k", &json!(1), MAX_STATE_KEYS_PER_PLUGIN),
        None
    );
    assert_eq!(
        state_cap_broken("k", &json!(1), MAX_STATE_KEYS_PER_PLUGIN + 1),
        Some(StateCap::KeyCount)
    );
}

#[test]
fn a_broken_cap_is_reported_alone_in_key_value_count_order() {
    // Every cap broken at once still costs its one line: the first
    // in check order.
    assert_eq!(
        state_cap_broken(
            &"k".repeat(MAX_STATE_KEY_BYTES + 1),
            &json!("x".repeat(MAX_STATE_VALUE_BYTES)),
            MAX_STATE_KEYS_PER_PLUGIN + 1,
        ),
        Some(StateCap::KeyBytes)
    );
    assert_eq!(
        state_cap_broken(
            "k",
            &json!("x".repeat(MAX_STATE_VALUE_BYTES)),
            MAX_STATE_KEYS_PER_PLUGIN + 1,
        ),
        Some(StateCap::ValueBytes)
    );
}

#[test]
fn each_cap_names_itself_for_its_log_line() {
    assert_eq!(StateCap::KeyBytes.to_string(), "a key is at most 128 bytes");
    assert_eq!(
        StateCap::ValueBytes.to_string(),
        "a value is at most 65536 bytes of JSON"
    );
    assert_eq!(
        StateCap::KeyCount.to_string(),
        "a plugin keeps at most 256 keys"
    );
}
