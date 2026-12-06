use super::*;
// --- declared menu rows: the `menu` key and its scan
// (context-menu-rows, CM1) ---

/// The spec's example manifest, verbatim (the Objective's; from
/// CM5 on docs/docs/plugin-manifest.md's "Menu rows" carries the same text): one
/// plugin putting one declared command on the menu.
const MENU_EXAMPLE: &str = r#"{
  "name": "Case helpers",
  "commands": [
    { "id": "upper", "description": "Paste the selection in upper case" }
  ],
  "menu": [
    { "label": "Upper case", "command": "upper", "when": "selection" }
  ]
}"#;

/// The scan's fault table, the rows that skip one entry for one
/// fault of its own keys: each a whole `menu` array over a manifest
/// declaring `upper` and `lower`, and the line it costs (after
/// `p: `). The repeat row and the unknown-key row ride the pins
/// that own their rules.
const MENU_ROW_FAULTS: [(&str, &str); 8] = [
    (
        r#"[{ "command": "upper" }]"#,
        "a menu row is missing its 'label'; skipping the row",
    ),
    (
        r#"[{ "label": 5, "command": "upper" }]"#,
        "a menu row has a 'label' that is not a string; skipping the row",
    ),
    (
        r#"[{ "label": "  ", "command": "upper" }]"#,
        "a menu row has a blank 'label'; skipping the row",
    ),
    (
        r#"[{ "label": "Upper" }]"#,
        "menu row 'Upper' is missing its 'command'; skipping the row",
    ),
    (
        r#"[{ "label": "Upper", "command": 7 }]"#,
        "menu row 'Upper' has a 'command' that is not a string; skipping the row",
    ),
    (
        r#"[{ "label": "Upper", "command": "nope" }]"#,
        "menu row 'Upper' names command 'nope' the manifest does not declare; \
             skipping the row",
    ),
    (
        r#"[{ "label": "Upper", "command": "upper", "when": "selction" }]"#,
        "menu row 'Upper' has a 'when' that is not 'selection' or 'word'; \
             skipping the row",
    ),
    (
        r#"[{ "label": "Upper", "command": "upper", "when": 1 }]"#,
        "menu row 'Upper' has a 'when' that is not 'selection' or 'word'; \
             skipping the row",
    ),
];

/// A plugin dir `p` declaring the commands `upper` and `lower`
/// and the `menu` array `menu`, scanned.
fn menu_scan(tag: &str, menu: &str) -> PluginScan {
    let manifest = format!(
        r#"{{ "commands": [
                {{ "id": "upper", "description": "Up" }},
                {{ "id": "lower", "description": "Down" }}
            ], "menu": {menu} }}"#
    );
    scan_of(tag, &manifest)
}

#[test]
fn the_specs_example_parses_into_its_menu_rows() {
    // The spec's example is what a plugin author copies: it scans
    // into its one row with no line, and the commands still read.
    let scan = scan_of("menu-example", MENU_EXAMPLE);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let plugin = &scan.plugins[0];
    assert_eq!(plugin.display_name.as_deref(), Some("Case helpers"));
    assert_eq!(
        plugin.commands,
        vec![DeclaredCommand {
            id: "upper".to_owned(),
            description: "Paste the selection in upper case".to_owned(),
        }]
    );
    assert_eq!(
        plugin.menu,
        vec![DeclaredMenuRow {
            label: "Upper case".to_owned(),
            command: "upper".to_owned(),
            condition: MenuWhen::Selection,
        }]
    );
}

#[test]
fn a_menu_row_fault_costs_exactly_one_line_and_its_row() {
    // One entry, one fault: each costs exactly its line, and the
    // plugin stands with no row.
    for (menu, line) in MENU_ROW_FAULTS {
        let scan = menu_scan("menu-fault", menu);
        assert_eq!(scan.logs, vec![format!("p: {line}")], "for {menu}");
        assert_eq!(scan.plugins.len(), 1, "the plugin stands for {menu}");
        assert!(scan.plugins[0].menu.is_empty(), "for {menu}");
    }
    // Several faults on one row cost the first line only, in the
    // table's order: a label's fault before a command's.
    for (menu, line) in [
        (
            r#"[{ "command": 7 }]"#,
            "a menu row is missing its 'label'; skipping the row",
        ),
        (
            r#"[{ "label": 5, "command": 7 }]"#,
            "a menu row has a 'label' that is not a string; skipping the row",
        ),
        (
            r#"[{ "label": "  ", "command": "nope" }]"#,
            "a menu row has a blank 'label'; skipping the row",
        ),
    ] {
        let scan = menu_scan("menu-faults-first", menu);
        assert_eq!(scan.logs, vec![format!("p: {line}")], "for {menu}");
        assert!(scan.plugins[0].menu.is_empty(), "for {menu}");
    }
    // A row refused for its own fault reserves nothing: the same
    // command on the row after it stands.
    let scan = menu_scan(
        "menu-fault-reserves-nothing",
        r#"[{ "label": "Bad", "command": "upper", "when": "selction" },
                { "label": "Good", "command": "upper" }]"#,
    );
    assert_eq!(
        scan.logs,
        vec![
            "p: menu row 'Bad' has a 'when' that is not 'selection' or 'word'; \
                 skipping the row"
                .to_owned()
        ]
    );
    assert_eq!(menu_addresses(&scan), [("Good", "upper")]);
}

#[test]
fn a_menu_row_with_several_faults_costs_the_first_line_only() {
    // Two rows of one plugin may not share a command: the later row
    // costs its line and the first stands. A row that repeats a
    // command and carries a bad `when` costs the repeat line alone,
    // since the table lists the repeat before the `when` faults.
    let repeat = "menu row 'Again' repeats command 'upper'; skipping the row";
    for again in [
        r#"{ "label": "Again", "command": "upper" }"#,
        r#"{ "label": "Again", "command": "upper", "when": "selction" }"#,
        r#"{ "label": "Again", "command": "upper", "when": 1 }"#,
    ] {
        let menu = format!(r#"[{{ "label": "Upper", "command": "upper" }}, {again}]"#);
        let scan = menu_scan("menu-repeat", &menu);
        assert_eq!(scan.logs, vec![format!("p: {repeat}")], "for {menu}");
        assert_eq!(menu_addresses(&scan), [("Upper", "upper")], "for {menu}");
    }
}

#[test]
fn an_unknown_menu_row_key_is_one_line_and_the_row_stands() {
    // The manifest's rule: an unknown key is logged and ignored.
    let scan = menu_scan(
        "menu-unknown-key",
        r#"[{ "label": "Upper", "command": "upper", "icon": "x" }]"#,
    );
    assert_eq!(
        scan.logs,
        vec!["p: ignoring unknown menu-row key 'icon'".to_owned()]
    );
    assert_eq!(menu_addresses(&scan), [("Upper", "upper")]);
}

#[test]
fn a_menu_that_is_not_an_array_skips_the_plugin_with_one_line() {
    // A structural fault of the key is the manifest's, as every
    // key's is: the parse fails, the plugin is skipped, and the one
    // line is the parse's own.
    for bad in [
        r#"{ "menu": [ "upper" ] }"#,
        r#"{ "menu": {} }"#,
        r#"{ "menu": "upper" }"#,
    ] {
        let scan = scan_of("menu-not-array", bad);
        assert!(scan.plugins.is_empty(), "for {bad}: {:?}", scan.plugins);
        assert_eq!(scan.logs.len(), 1, "for {bad}: {:?}", scan.logs);
        assert!(
            scan.logs[0].starts_with("skipped p: plugin.json: "),
            "for {bad}: {:?}",
            scan.logs[0]
        );
    }
}

#[test]
fn a_manifest_without_the_menu_key_declares_none() {
    // A plugin written before this module scans as it did: no
    // line, no row, with or without the manifest's other keys.
    for manifest in [r#"{ "name": "No menu" }"#, FULL_MANIFEST] {
        let scan = scan_of("menu-absent", manifest);
        assert!(scan.logs.is_empty(), "for {manifest}: {:?}", scan.logs);
        assert_eq!(scan.plugins.len(), 1, "for {manifest}");
        assert!(scan.plugins[0].menu.is_empty(), "for {manifest}");
    }
}

#[test]
fn menu_rows_keep_plugin_order_then_declaration_order() {
    // Directory order first (the scan's rule for every key), then
    // each plugin's declaration order, whatever the labels and the
    // commands sort by.
    let dir = TempDir::new("menu-order");
    for (id, menu) in [
        ("zzz", r#"[{ "label": "Search", "command": "upper" }]"#),
        (
            "aaa",
            r#"[{ "label": "Zed", "command": "upper" },
                    { "label": "Abc", "command": "lower" }]"#,
        ),
    ] {
        let plugin = dir.plugin(id);
        let manifest = format!(
            r#"{{ "commands": [
                    {{ "id": "upper", "description": "Up" }},
                    {{ "id": "lower", "description": "Down" }}
                ], "menu": {menu} }}"#
        );
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
    }
    let scan = scan(&dir.0);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(ids(&scan), ["aaa", "zzz"]);
    assert_eq!(
        menu_addresses(&scan),
        [("Zed", "upper"), ("Abc", "lower"), ("Search", "upper")]
    );
}

#[test]
fn each_menu_when_word_is_its_condition_and_an_absent_one_is_always() {
    // `selection` is the example's pin above; `word`, an absent
    // `when`, and an explicit `null` read here.
    let scan = scan_of(
        "menu-when",
        r#"{ "commands": [
                { "id": "a", "description": "a" },
                { "id": "b", "description": "b" },
                { "id": "c", "description": "c" }
            ], "menu": [
                { "label": "W", "command": "a", "when": "word" },
                { "label": "A", "command": "b" },
                { "label": "N", "command": "c", "when": null }
            ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let conditions: Vec<MenuWhen> = scan.plugins[0]
        .menu
        .iter()
        .map(|row| row.condition)
        .collect();
    assert_eq!(
        conditions,
        [MenuWhen::Word, MenuWhen::Always, MenuWhen::Always]
    );
}

// --- the menu rows' docs pins (context-menu-rows, CM5) ---

/// The Menu rows subsection of docs/docs/plugin-manifest.md: from its heading
/// to the next heading of any level.
fn menu_rows_doc_section() -> String {
    let doc = plugins_doc();
    let rest = &doc[doc.find("### Menu rows").expect("the Menu rows subsection")..];
    rest.split_once("\n##")
        .map_or(rest, |(section, _)| section)
        .to_owned()
}

#[test]
fn the_docs_carry_the_menu_example_verbatim() {
    // The spec's example is the docs' example, byte for byte: what
    // the scan pin parses is what a plugin author copies.
    assert!(
        plugins_doc().contains(MENU_EXAMPLE),
        "docs/docs/plugin-manifest.md's Menu rows example must carry the spec's JSON verbatim"
    );
}

#[test]
fn every_key_in_the_docs_menu_table_is_one_the_scan_reads() {
    // The key table is an author's whole vocabulary: three keys, no
    // more, and each one the scan reads - set to a wrong type in an
    // otherwise sound row, it costs the row its structural line,
    // never the "unknown key" line an ignored key would draw.
    let keys: Vec<String> = doc_table(&menu_rows_doc_section(), "| Key |")
        .iter()
        .map(|row| backticked(&row[0]).to_owned())
        .collect();
    assert_eq!(keys.len(), 3, "the keys the scan reads: {keys:?}");
    for key in &keys {
        let manifest = format!(
            r#"{{ "commands": [ {{ "id": "upper", "description": "Up" }} ],
                    "menu": [ {{ "label": "L", "command": "upper", "{key}": [] }} ] }}"#
        );
        let scan = scan_of("docs-menu-key-read", &manifest);
        assert!(
            !scan
                .logs
                .iter()
                .any(|line| line.contains("ignoring unknown menu-row key")),
            "the table lists '{key}' but the scan does not read it: {:?}",
            scan.logs
        );
    }
}

#[test]
fn every_documented_menu_fault_costs_exactly_the_documented_line() {
    // The log-line table is executable: each row's first cell is a
    // real `menu` array over a manifest declaring `upper` and
    // `lower`, and scanning it costs exactly the line the middle
    // cell quotes, leaving the row as the last cell says.
    for row in doc_table(&menu_rows_doc_section(), "| A row like this |") {
        let rows: serde_json::Value =
            serde_json::from_str(backticked(&row[0])).expect("the cell holds a JSON array of rows");
        let manifest = serde_json::json!({
            "commands": [
                { "id": "upper", "description": "Up" },
                { "id": "lower", "description": "Down" }
            ],
            "menu": rows,
        })
        .to_string();
        let scan = scan_of("docs-menu-fault-lines", &manifest);
        assert_eq!(
            scan.logs,
            vec![format!("p: {}", backticked(&row[1]))],
            "the documented line for {}",
            row[0]
        );
        let standing = usize::from(row[2] != "is skipped");
        assert_eq!(
            scan.plugins[0].menu.len(),
            standing,
            "the row {} for {}",
            row[2],
            row[0]
        );
    }
}
