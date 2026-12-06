use super::*;
// --- declared tab-menu rows: the `tab-menu` key and its scan
// (plugin-tab-menu, PTM-1) ---

/// The spec's example manifest, verbatim: one plugin putting one
/// declared command on a tab's own menu. The "Tab menu rows" page
/// carries the same text, and
/// `the_docs_carry_the_tab_menu_example_verbatim` holds the two
/// equal.
const TAB_MENU_EXAMPLE: &str = r#"{
  "name": "Tab helpers",
  "commands": [
    { "id": "pin-this", "description": "Pin or unpin the tab the menu opened on" }
  ],
  "tab-menu": [
    { "label": "Pin or unpin", "command": "pin-this" }
  ]
}"#;

/// The scan's fault table, the rows that skip one entry for one
/// fault of its own keys: each a whole `tab-menu` array over a
/// manifest declaring `pin-this`, and the line it costs (after
/// `p: `). The repeat row, the `when` row, and the unknown-key row
/// ride the pins that own their rules.
const TAB_MENU_ROW_FAULTS: [(&str, &str); 6] = [
    (
        r#"[{ "command": "pin-this" }]"#,
        "a tab-menu row is missing its 'label'; skipping the row",
    ),
    (
        r#"[{ "label": 5, "command": "pin-this" }]"#,
        "a tab-menu row has a 'label' that is not a string; skipping the row",
    ),
    (
        r#"[{ "label": "  ", "command": "pin-this" }]"#,
        "a tab-menu row has a blank 'label'; skipping the row",
    ),
    (
        r#"[{ "label": "Pin" }]"#,
        "tab-menu row 'Pin' is missing its 'command'; skipping the row",
    ),
    (
        r#"[{ "label": "Pin", "command": 7 }]"#,
        "tab-menu row 'Pin' has a 'command' that is not a string; skipping the row",
    ),
    (
        r#"[{ "label": "Pin", "command": "nope" }]"#,
        "tab-menu row 'Pin' names command 'nope' the manifest does not declare; \
             skipping the row",
    ),
];

/// The refusal a `when` on the tab-menu row `label` costs (after
/// `p: `).
fn tab_menu_when_line(label: &str) -> String {
    format!("tab-menu row '{label}' has a 'when'; tab-menu rows always show; skipping the row")
}

/// A plugin dir `p` declaring the command `pin-this` and the
/// `tab-menu` array `tab_menu`, scanned.
fn tab_menu_scan(tag: &str, tab_menu: &str) -> PluginScan {
    let manifest = format!(
        r#"{{ "commands": [
                {{ "id": "pin-this", "description": "Pin" }}
            ], "tab-menu": {tab_menu} }}"#
    );
    scan_of(tag, &manifest)
}

#[test]
fn the_specs_example_parses_into_its_tab_menu_rows() {
    // The spec's example is what a plugin author copies: it scans
    // into its one row with no line, and the command still reads.
    let scan = scan_of("tab-menu-example", TAB_MENU_EXAMPLE);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let plugin = &scan.plugins[0];
    assert_eq!(plugin.display_name.as_deref(), Some("Tab helpers"));
    assert_eq!(
        plugin.commands,
        vec![DeclaredCommand {
            id: "pin-this".to_owned(),
            description: "Pin or unpin the tab the menu opened on".to_owned(),
        }]
    );
    assert_eq!(
        plugin.tab_menu,
        vec![DeclaredTabMenuRow {
            label: "Pin or unpin".to_owned(),
            command: "pin-this".to_owned(),
        }]
    );
}

#[test]
fn a_tab_menu_row_fault_costs_exactly_one_line_and_its_row() {
    // One entry, one fault: each costs exactly its line, and the
    // plugin stands with no row.
    for (tab_menu, line) in TAB_MENU_ROW_FAULTS {
        let scan = tab_menu_scan("tab-menu-fault", tab_menu);
        assert_eq!(scan.logs, vec![format!("p: {line}")], "for {tab_menu}");
        assert_eq!(scan.plugins.len(), 1, "the plugin stands for {tab_menu}");
        assert!(scan.plugins[0].tab_menu.is_empty(), "for {tab_menu}");
    }
    // Several faults on one row cost the first line only, in the
    // table's order: a label's fault before a command's.
    for (tab_menu, line) in [
        (
            r#"[{ "command": 7 }]"#,
            "a tab-menu row is missing its 'label'; skipping the row",
        ),
        (
            r#"[{ "label": 5, "command": 7 }]"#,
            "a tab-menu row has a 'label' that is not a string; skipping the row",
        ),
        (
            r#"[{ "label": "  ", "command": "nope" }]"#,
            "a tab-menu row has a blank 'label'; skipping the row",
        ),
    ] {
        let scan = tab_menu_scan("tab-menu-faults-first", tab_menu);
        assert_eq!(scan.logs, vec![format!("p: {line}")], "for {tab_menu}");
        assert!(scan.plugins[0].tab_menu.is_empty(), "for {tab_menu}");
    }
    // A row refused for its own fault reserves nothing: the same
    // command on the row after it stands.
    let scan = tab_menu_scan(
        "tab-menu-fault-reserves-nothing",
        r#"[{ "label": "Bad", "command": "pin-this", "when": "selection" },
                { "label": "Good", "command": "pin-this" }]"#,
    );
    assert_eq!(scan.logs, vec![format!("p: {}", tab_menu_when_line("Bad"))]);
    assert_eq!(tab_menu_addresses(&scan), [("Good", "pin-this")]);
}

#[test]
fn a_tab_menu_row_with_several_faults_costs_the_first_line_only() {
    // Two rows of one plugin may not share a command: the later row
    // costs its line and the first stands. A row that repeats a
    // command and carries a `when` costs the repeat line alone,
    // since the table lists the repeat before the `when` refusal.
    let repeat = "tab-menu row 'Again' repeats command 'pin-this'; skipping the row";
    for again in [
        r#"{ "label": "Again", "command": "pin-this" }"#,
        r#"{ "label": "Again", "command": "pin-this", "when": "selection" }"#,
    ] {
        let tab_menu = format!(r#"[{{ "label": "Pin", "command": "pin-this" }}, {again}]"#);
        let scan = tab_menu_scan("tab-menu-repeat", &tab_menu);
        assert_eq!(scan.logs, vec![format!("p: {repeat}")], "for {tab_menu}");
        assert_eq!(
            tab_menu_addresses(&scan),
            [("Pin", "pin-this")],
            "for {tab_menu}"
        );
    }
}

#[test]
fn an_unknown_tab_menu_row_key_is_one_line_and_the_row_stands() {
    // The manifest's rule: an unknown key is logged and ignored.
    let scan = tab_menu_scan(
        "tab-menu-unknown-key",
        r#"[{ "label": "Pin", "command": "pin-this", "icon": "x" }]"#,
    );
    assert_eq!(
        scan.logs,
        vec!["p: ignoring unknown tab-menu-row key 'icon'".to_owned()]
    );
    assert_eq!(tab_menu_addresses(&scan), [("Pin", "pin-this")]);
}

#[test]
fn a_when_on_a_tab_menu_row_is_refused_at_its_table_position() {
    // The host cannot honor a condition on a row that always
    // shows, so a `when` refuses the row: one line, the refusal's
    // own, whatever value the key carries. It is the row's refusal
    // and never an unknown key, so it draws no second line.
    for when in [r#""selection""#, "1", "null"] {
        let tab_menu = format!(
            r#"[{{ "label": "Pin", "command": "pin-this", "when": {when} }},
                    {{ "label": "Good", "command": "pin-this" }}]"#
        );
        let scan = tab_menu_scan("tab-menu-when", &tab_menu);
        assert_eq!(
            scan.logs,
            vec![format!("p: {}", tab_menu_when_line("Pin"))],
            "for a `when` of {when}"
        );
        assert_eq!(
            tab_menu_addresses(&scan),
            [("Good", "pin-this")],
            "for a `when` of {when}"
        );
    }
    // Another unknown key beside it still draws its own line,
    // ahead of the refusal.
    let scan = tab_menu_scan(
        "tab-menu-when-and-unknown",
        r#"[{ "label": "Pin", "command": "pin-this", "when": "selection", "icon": "x" }]"#,
    );
    assert_eq!(
        scan.logs,
        vec![
            "p: ignoring unknown tab-menu-row key 'icon'".to_owned(),
            format!("p: {}", tab_menu_when_line("Pin")),
        ]
    );
}

#[test]
fn a_tab_menu_that_is_not_an_array_skips_the_plugin_with_one_line() {
    // A structural fault of the key is the manifest's, as every
    // key's is: the parse fails, the plugin is skipped, and the one
    // line is the parse's own.
    for bad in [
        r#"{ "tab-menu": [ "pin-this" ] }"#,
        r#"{ "tab-menu": {} }"#,
        r#"{ "tab-menu": "pin-this" }"#,
    ] {
        let scan = scan_of("tab-menu-not-array", bad);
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
fn a_manifest_without_the_tab_menu_key_declares_none() {
    // A plugin written before this module scans as it did: no
    // line, no row, with or without the manifest's other keys.
    for manifest in [r#"{ "name": "No tab menu" }"#, FULL_MANIFEST] {
        let scan = scan_of("tab-menu-absent", manifest);
        assert!(scan.logs.is_empty(), "for {manifest}: {:?}", scan.logs);
        assert_eq!(scan.plugins.len(), 1, "for {manifest}");
        assert!(scan.plugins[0].tab_menu.is_empty(), "for {manifest}");
    }
}

#[test]
fn tab_menu_rows_keep_plugin_order_then_declaration_order() {
    // Directory order first (the scan's rule for every key), then
    // each plugin's declaration order, whatever the labels and the
    // commands sort by.
    let dir = TempDir::new("tab-menu-order");
    for (id, tab_menu) in [
        ("zzz", r#"[{ "label": "Search", "command": "pin-this" }]"#),
        (
            "aaa",
            r#"[{ "label": "Zed", "command": "pin-this" },
                    { "label": "Abc", "command": "unpin-this" }]"#,
        ),
    ] {
        let plugin = dir.plugin(id);
        let manifest = format!(
            r#"{{ "commands": [
                    {{ "id": "pin-this", "description": "Pin" }},
                    {{ "id": "unpin-this", "description": "Unpin" }}
                ], "tab-menu": {tab_menu} }}"#
        );
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
    }
    let scan = scan(&dir.0);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(ids(&scan), ["aaa", "zzz"]);
    assert_eq!(
        tab_menu_addresses(&scan),
        [
            ("Zed", "pin-this"),
            ("Abc", "unpin-this"),
            ("Search", "pin-this")
        ]
    );
}

#[test]
fn a_command_declared_after_its_tab_menu_row_resolves() {
    // A row is checked against the whole `commands` array,
    // wherever the key stands in the manifest: a command declared
    // below its row still resolves.
    let scan = scan_of(
        "tab-menu-command-after-row",
        r#"{ "tab-menu": [ { "label": "Pin", "command": "pin-this" } ],
                "commands": [ { "id": "pin-this", "description": "Pin" } ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(tab_menu_addresses(&scan), [("Pin", "pin-this")]);
}

#[test]
fn one_command_stands_on_a_menu_row_and_a_tab_menu_row() {
    // The two keys are two menus: the repeat rule holds inside one
    // `tab-menu` array alone, and a command may run from a `menu`
    // row and a `tab-menu` row alike.
    let scan = scan_of(
        "tab-menu-and-menu",
        r#"{ "commands": [ { "id": "pin-this", "description": "Pin" } ],
                "menu": [ { "label": "Pin at the pointer", "command": "pin-this" } ],
                "tab-menu": [ { "label": "Pin or unpin", "command": "pin-this" } ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(menu_addresses(&scan), [("Pin at the pointer", "pin-this")]);
    assert_eq!(tab_menu_addresses(&scan), [("Pin or unpin", "pin-this")]);
}

// --- the tab-menu rows' docs pins (plugin-tab-menu, PTM-1) ---

/// The Tab menu rows subsection of docs/docs/plugin-manifest.md:
/// from its heading to the next heading of any level.
fn tab_menu_rows_doc_section() -> String {
    let doc = plugins_doc();
    let rest = &doc[doc
        .find("### Tab menu rows")
        .expect("the Tab menu rows subsection")..];
    rest.split_once("\n##")
        .map_or(rest, |(section, _)| section)
        .to_owned()
}

#[test]
fn the_docs_carry_the_tab_menu_example_verbatim() {
    // The spec's example is the docs' example, byte for byte: what
    // the scan pin parses is what a plugin author copies.
    assert!(
        plugins_doc().contains(TAB_MENU_EXAMPLE),
        "docs/docs/plugin-manifest.md's Tab menu rows example must carry the spec's JSON verbatim"
    );
}

#[test]
fn every_key_in_the_docs_tab_menu_table_is_one_the_scan_reads() {
    // The key table is an author's whole vocabulary: two keys, no
    // more, and each one the scan reads - set to a wrong type in an
    // otherwise sound row, it costs the row its structural line,
    // never the "unknown key" line an ignored key would draw.
    let keys: Vec<String> = doc_table(&tab_menu_rows_doc_section(), "| Key |")
        .iter()
        .map(|row| backticked(&row[0]).to_owned())
        .collect();
    assert_eq!(keys.len(), 2, "the keys the scan reads: {keys:?}");
    for key in &keys {
        let manifest = format!(
            r#"{{ "commands": [ {{ "id": "pin-this", "description": "Pin" }} ],
                    "tab-menu": [ {{ "label": "L", "command": "pin-this", "{key}": [] }} ] }}"#
        );
        let scan = scan_of("docs-tab-menu-key-read", &manifest);
        assert!(
            !scan
                .logs
                .iter()
                .any(|line| line.contains("ignoring unknown tab-menu-row key")),
            "the table lists '{key}' but the scan does not read it: {:?}",
            scan.logs
        );
    }
}

#[test]
fn every_documented_tab_menu_fault_costs_exactly_the_documented_line() {
    // The log-line table is executable: each row's first cell is a
    // real `tab-menu` array over a manifest declaring `pin-this`,
    // and scanning it costs exactly the line the middle cell
    // quotes, leaving the row as the last cell says.
    for row in doc_table(&tab_menu_rows_doc_section(), "| A row like this |") {
        let rows: serde_json::Value =
            serde_json::from_str(backticked(&row[0])).expect("the cell holds a JSON array of rows");
        let manifest = serde_json::json!({
            "commands": [
                { "id": "pin-this", "description": "Pin or unpin the tab the menu opened on" }
            ],
            "tab-menu": rows,
        })
        .to_string();
        let scan = scan_of("docs-tab-menu-fault-lines", &manifest);
        assert_eq!(
            scan.logs,
            vec![format!("p: {}", backticked(&row[1]))],
            "the documented line for {}",
            row[0]
        );
        let standing = usize::from(row[2] != "is skipped");
        assert_eq!(
            scan.plugins[0].tab_menu.len(),
            standing,
            "the row {} for {}",
            row[2],
            row[0]
        );
    }
}

#[test]
fn every_documented_fault_costs_exactly_the_documented_line() {
    // The log-line table is executable: each row's first cell is a
    // real `profiles` array, and scanning it costs exactly the
    // line the middle cell quotes, leaving the row as the last
    // cell says.
    for row in doc_table(&profiles_doc_section(), "| A row like this |") {
        let rows: serde_json::Value =
            serde_json::from_str(backticked(&row[0])).expect("the cell holds a JSON array of rows");
        let manifest = serde_json::json!({ "profiles": rows }).to_string();
        let scan = scan_of("docs-fault-lines", &manifest);
        assert_eq!(
            scan.logs,
            vec![format!("p: {}", backticked(&row[1]))],
            "the documented line for {}",
            row[0]
        );
        let standing = usize::from(row[2] != "is skipped");
        assert_eq!(
            scan.plugins[0].profiles.len(),
            standing,
            "the row {} for {}",
            row[2],
            row[0]
        );
    }
}
