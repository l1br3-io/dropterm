use super::*;
// --- declared panels: the `panels` key and its scan (panel-float, PF1) ---

/// The one declared panel a scan holds — for the pins whose
/// manifest declares exactly one row.
fn the_one_panel(scan: &PluginScan) -> &DeclaredPanel {
    assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
    assert_eq!(
        scan.plugins[0].panels.len(),
        1,
        "{:?}",
        scan.plugins[0].panels
    );
    &scan.plugins[0].panels[0]
}

#[test]
fn a_declared_panel_scans_with_its_title_and_its_act_and_an_absent_act_is_reveal() {
    // The three ways a manifest leaves the act unset — an absent
    // key, an explicit `null` — both read `reveal`, the default.
    let scan = scan_of(
        "panels-good",
        r#"{ "panels": [
                { "id": "review", "title": "Review", "on_summon": "float" },
                { "id": "inbox", "title": "Inbox" },
                { "id": "notes", "title": "Notes", "on_summon": "reveal" },
                { "id": "trace", "title": "Trace", "on_summon": null }
            ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(
        scan.plugins[0].panels,
        vec![
            DeclaredPanel {
                id: "review".to_owned(),
                title: "Review".to_owned(),
                on_summon: SummonAct::Float,
            },
            DeclaredPanel {
                id: "inbox".to_owned(),
                title: "Inbox".to_owned(),
                on_summon: SummonAct::Reveal,
            },
            DeclaredPanel {
                id: "notes".to_owned(),
                title: "Notes".to_owned(),
                on_summon: SummonAct::Reveal,
            },
            DeclaredPanel {
                id: "trace".to_owned(),
                title: "Trace".to_owned(),
                on_summon: SummonAct::Reveal,
            },
        ],
        "in declaration order"
    );
}

#[test]
fn a_manifest_without_the_panels_key_declares_none() {
    let scan = scan_of("panels-absent", r#"{ "name": "No panels" }"#);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert!(scan.plugins[0].panels.is_empty());
}

#[test]
fn a_panel_may_stand_under_its_own_plugins_id() {
    // The id space is flat: a plugin that declares a Panel under
    // its own id customizes its auto-Panel, at no line.
    let scan = scan_of(
        "panels-own-id",
        r#"{ "panels": [ { "id": "p", "title": "Tools", "on_summon": "float" } ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(the_one_panel(&scan).id, "p");
    assert_eq!(the_one_panel(&scan).on_summon, SummonAct::Float);
}

#[test]
fn each_bad_panel_row_costs_one_line_in_row_order() {
    // One row per fault, the first fault of the row's known keys.
    // A row refused for its own fault never reserves its id, so
    // the `build` after the bad act stands, and the one after
    // that is the duplicate.
    let scan = scan_of(
        "panels-faults",
        r#"{ "panels": [
                { "title": "Nameless" },
                { "id": 7, "title": "Numbered" },
                { "id": "Web Prod", "title": "Spaced" },
                { "id": "", "title": "Blank" },
                { "id": "orphan" },
                { "id": "numbered", "title": 7 },
                { "id": "untitled", "title": "" },
                { "id": "padded", "title": "   " },
                { "id": "build", "title": "Build", "on_summon": "hide" },
                { "id": "build", "title": "Build", "on_summon": 3 },
                { "id": "build", "title": "Build", "on_summon": "float" },
                { "id": "build", "title": "Build", "on_summon": "reveal" }
            ] }"#,
    );
    assert_eq!(the_one_panel(&scan).on_summon, SummonAct::Float);
    assert_eq!(
        scan.logs,
        vec![
            "p: a declared panel is missing its 'id'; skipping the panel".to_owned(),
            "p: a declared panel has an 'id' that is not a string; skipping the panel".to_owned(),
            "p: panel 'Web Prod' has an id that would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to 64 characters; \
                 skipping the panel"
                .to_owned(),
            "p: panel '' has an id that would not register: names are lowercase \
                 slugs (letters, digits, hyphens) up to 64 characters; skipping the panel"
                .to_owned(),
            "p: panel 'orphan' is missing its 'title'; skipping the panel".to_owned(),
            "p: panel 'numbered' is missing its 'title'; skipping the panel".to_owned(),
            "p: panel 'untitled' has an empty 'title'; skipping the panel".to_owned(),
            "p: panel 'padded' has an empty 'title'; skipping the panel".to_owned(),
            "p: panel 'build' has an 'on_summon' that is not 'reveal' or 'float'; \
                 skipping the panel"
                .to_owned(),
            "p: panel 'build' has an 'on_summon' that is not 'reveal' or 'float'; \
                 skipping the panel"
                .to_owned(),
            "p: panel 'build' declared twice; keeping the first".to_owned(),
        ]
    );
}

#[test]
fn a_panels_key_that_is_not_an_array_costs_one_line_and_the_plugin_stands() {
    for bad in [
        r#"{ "panels": { "id": "review", "title": "Review" } }"#,
        r#"{ "panels": "review" }"#,
    ] {
        let scan = scan_of("panels-not-array", bad);
        assert_eq!(scan.plugins.len(), 1, "for {bad}: {:?}", scan.plugins);
        assert!(scan.plugins[0].panels.is_empty(), "for {bad}");
        assert_eq!(
            scan.logs,
            vec!["p: ignoring the 'panels' key: it is not an array".to_owned()],
            "for {bad}"
        );
    }
}

#[test]
fn a_panel_row_that_is_not_an_object_costs_its_row() {
    let scan = scan_of(
        "panels-not-object",
        r#"{ "panels": [ "review", { "id": "inbox", "title": "Inbox" } ] }"#,
    );
    assert_eq!(the_one_panel(&scan).id, "inbox");
    assert_eq!(
        scan.logs,
        vec!["p: a declared panel is not an object; skipping the panel".to_owned()]
    );
}

#[test]
fn an_unknown_panel_key_logs_once_and_the_row_stands() {
    // The manifest's rule: an unknown key is logged and ignored,
    // so a later host may add a field without breaking this one.
    let scan = scan_of(
        "panels-unknown-key",
        r#"{ "panels": [
                { "id": "review", "title": "Review", "window": true, "colour": "red" }
            ] }"#,
    );
    assert_eq!(the_one_panel(&scan).id, "review");
    assert_eq!(
        scan.logs,
        vec![
            "p: ignoring unknown panel key 'colour'".to_owned(),
            "p: ignoring unknown panel key 'window'".to_owned(),
        ],
        "the keys in the map's order"
    );
}
// --- the Panels' docs pins (panel-float, PF9) ---

/// The docs' example manifest, verbatim: a plugin declaring one
/// Panel it floats on summon.
const PANELS_EXAMPLE: &str = r#"{
  "name": "Review kit",
  "panels": [
    { "id": "review", "title": "Review", "on_summon": "float" }
  ]
}"#;

/// The `### Panels` subsection of docs/docs/plugin-manifest.md: the
/// manifest's, which stands before the section of the same name
/// that carries the behaviour.
fn panels_doc_section() -> String {
    let doc = plugins_doc();
    let rest = &doc[doc.find("### Panels\n").expect("the Panels subsection")..];
    rest.split_once("\n##")
        .map_or(rest, |(section, _)| section)
        .to_owned()
}

#[test]
fn the_docs_carry_the_panels_example_verbatim() {
    assert!(
        plugins_doc().contains(PANELS_EXAMPLE),
        "docs/docs/plugin-manifest.md's Panels example must carry the spec's JSON verbatim"
    );
}

#[test]
fn the_docs_panels_example_parses_exactly() {
    let scan = scan_of("docs-panels-example", PANELS_EXAMPLE);
    assert!(scan.logs.is_empty(), "at no line: {:?}", scan.logs);
    assert_eq!(
        scan.plugins[0].panels,
        vec![DeclaredPanel {
            id: "review".to_owned(),
            title: "Review".to_owned(),
            on_summon: SummonAct::Float,
        }],
        "one Panel, titled, floating on summon"
    );
}

#[test]
fn every_key_in_the_docs_panels_table_is_one_the_scan_reads() {
    // The key table is an author's whole vocabulary: three keys,
    // no more, and each one the scan reads - set to a wrong type
    // in an otherwise sound row, it costs the row its structural
    // line, never the "unknown key" line an ignored key draws.
    let keys: Vec<String> = doc_table(&panels_doc_section(), "| Key |")
        .iter()
        .map(|row| backticked(&row[0]).to_owned())
        .collect();
    assert_eq!(keys.len(), 3, "the keys the scan reads: {keys:?}");
    for key in &keys {
        let manifest =
            format!(r#"{{ "panels": [ {{ "id": "review", "title": "Review", "{key}": [] }} ] }}"#);
        let scan = scan_of("docs-panels-key-read", &manifest);
        assert!(
            !scan
                .logs
                .iter()
                .any(|line| line.contains("ignoring unknown panel key")),
            "the table lists '{key}' but the scan does not read it: {:?}",
            scan.logs
        );
    }
}

#[test]
fn every_documented_panel_fault_costs_exactly_the_documented_line() {
    // The log-line table is executable: each row's first cell is a
    // real `panels` value, and scanning it costs exactly the line
    // the middle cell quotes, leaving the rows the last cell says.
    for row in doc_table(&panels_doc_section(), "| A `panels` like this |") {
        let panels: serde_json::Value = serde_json::from_str(backticked(&row[0]))
            .expect("the cell holds a JSON value for `panels`");
        let manifest = serde_json::json!({ "panels": panels }).to_string();
        let scan = scan_of("docs-panels-fault-lines", &manifest);
        assert_eq!(
            scan.logs,
            vec![format!("p: {}", backticked(&row[1]))],
            "the documented line for {}",
            row[0]
        );
        let standing = usize::from(row[2] != "is skipped");
        assert_eq!(
            scan.plugins[0].panels.len(),
            standing,
            "the rows {} for {}",
            row[2],
            row[0]
        );
    }
}
