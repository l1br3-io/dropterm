use super::*;
// --- declared permissions: the `permissions` key and its scan
// (clipboard-signal, CS1) ---

/// The spec's example manifest, verbatim (the Objective's; from
/// CS5 on docs/docs/plugin-manifest.md's "Permissions" carries the same text):
/// a plugin asking to be told of each clipboard change.
const PERMISSIONS_EXAMPLE: &str = r#"{
  "name": "Clipboard echo",
  "permissions": ["clipboard-watch"],
  "activation": ["on_startup"]
}"#;

#[test]
fn a_permission_knows_its_slug_and_its_page_line() {
    // The vocabulary's one door: a slug it knows is its permission,
    // and any other word is none. Green beside its types from the
    // first run; a constant's pin has no other red.
    assert_eq!(Permission::ClipboardWatch.slug(), "clipboard-watch");
    assert_eq!(Permission::ClipboardWatch.line(), "Can watch the clipboard");
    assert_eq!(
        permission_of("clipboard-watch"),
        Some(Permission::ClipboardWatch)
    );
    assert_eq!(permission_of("read-terminal"), None);
}

#[test]
fn the_specs_example_scans_into_its_permission() {
    // The spec's example is what a plugin author copies: it scans
    // into its one permission at no line, and its other keys read.
    let scan = scan_of("permissions-example", PERMISSIONS_EXAMPLE);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(permission_slugs(&scan), ["clipboard-watch"]);
    assert_eq!(scan.plugins[0].activation, Activation::AtStartup);
    assert_eq!(
        scan.plugins[0].display_name.as_deref(),
        Some("Clipboard echo")
    );
}

#[test]
fn a_manifest_without_permissions_declares_none() {
    // A plugin written before the key is today's manifest, line for
    // line: no permission, and no new line. An empty array is the
    // same silence.
    let scan = scan_of("permissions-absent", FULL_MANIFEST);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert!(scan.plugins[0].permissions.is_empty());
    let scan = scan_of("permissions-empty", r#"{ "permissions": [] }"#);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert!(scan.plugins[0].permissions.is_empty());
}

/// The scan's fault table: each a whole `permissions` value, the
/// one line it costs (after `p: `), and the slugs that stand.
const PERMISSION_FAULTS: [(&str, &str, &[&str]); 4] = [
    (
        r#"["read-terminal"]"#,
        "ignoring unknown permission 'read-terminal'",
        &[],
    ),
    (r"[7]", "ignoring a permission that is not a string", &[]),
    (
        r#"["clipboard-watch", "clipboard-watch"]"#,
        "permission 'clipboard-watch' declared twice; keeping the first",
        &["clipboard-watch"],
    ),
    (
        r#"["clipboard-watch", "read-terminal"]"#,
        "ignoring unknown permission 'read-terminal'",
        &["clipboard-watch"],
    ),
];

#[test]
fn a_permission_fault_costs_exactly_one_line_and_its_cell() {
    for (value, line, standing) in PERMISSION_FAULTS {
        let manifest = format!(r#"{{ "permissions": {value} }}"#);
        let scan = scan_of("permission-faults", &manifest);
        assert_eq!(scan.logs, [format!("p: {line}")], "the line for {value}");
        assert_eq!(
            permission_slugs(&scan),
            standing,
            "the permissions that stand for {value}"
        );
    }
}

#[test]
fn permissions_that_are_not_an_array_skip_the_plugin() {
    // A `permissions` that is not an array is a manifest of the
    // wrong shape: the parse's own line, and the plugin skipped.
    let scan = scan_of(
        "permissions-not-an-array",
        r#"{ "permissions": "clipboard-watch" }"#,
    );
    assert!(scan.plugins.is_empty());
    assert_eq!(scan.logs.len(), 1, "{:?}", scan.logs);
    assert!(
        scan.logs[0].starts_with("skipped p: plugin.json: "),
        "{:?}",
        scan.logs[0]
    );
}

#[test]
fn clipboard_watchers_are_the_plugins_that_declare_the_permission() {
    // Three plugins in one dir, the outer two asking: the set is
    // those two ids, in dir order, and the plain one is out.
    let dir = TempDir::new("clipboard-watchers");
    for (id, manifest) in [
        ("aaa-watch", PERMISSIONS_EXAMPLE),
        ("bbb-plain", r#"{ "activation": ["on_startup"] }"#),
        ("ccc-watch", r#"{ "permissions": ["clipboard-watch"] }"#),
    ] {
        let plugin = dir.plugin(id);
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
    }
    let scan = scan(&dir.0);
    assert_eq!(scan.plugins.len(), 3, "{:?}", scan.logs);
    assert_eq!(
        clipboard_watchers(&scan.plugins),
        BTreeSet::from(["aaa-watch".to_owned(), "ccc-watch".to_owned()])
    );
}

// --- the Permissions docs pins (clipboard-signal, CS5) ---

/// The Permissions subsection of docs/docs/plugin-manifest.md: from its heading
/// to the next heading of any level. The profiles doc pins slice
/// the page from `### Profiles` on, so this section keeps to its
/// own table headers.
fn permissions_doc_section() -> String {
    let doc = plugins_doc();
    let rest = &doc[doc
        .find("### Permissions")
        .expect("the Permissions subsection")..];
    rest.split_once("\n##")
        .map_or(rest, |(section, _)| section)
        .to_owned()
}

#[test]
fn the_docs_carry_the_permissions_example_verbatim() {
    // The spec's example is the docs' example, byte for byte: what
    // the scan pin parses is what a plugin author copies.
    assert!(
        plugins_doc().contains(PERMISSIONS_EXAMPLE),
        "docs/docs/plugin-manifest.md's Permissions example must carry the spec's JSON verbatim"
    );
}

#[test]
fn every_permission_in_the_docs_table_is_one_the_scan_grants() {
    // The permission table is an author's whole vocabulary: every
    // slug it lists is one the scan grants, and the one the scan
    // knows is in it.
    let slugs: Vec<String> = doc_table(&permissions_doc_section(), "| Permission |")
        .iter()
        .map(|row| backticked(&row[0]).to_owned())
        .collect();
    assert!(!slugs.is_empty(), "the table lists the vocabulary");
    for slug in &slugs {
        assert!(
            permission_of(slug).is_some(),
            "the table lists '{slug}' but the scan grants no such permission"
        );
    }
    assert!(
        slugs
            .iter()
            .any(|slug| slug == Permission::ClipboardWatch.slug()),
        "the permission the scan knows is listed: {slugs:?}"
    );
}

#[test]
fn every_documented_permission_fault_costs_exactly_the_documented_line() {
    // The log-line table is executable: each row's first cell is a
    // real `permissions` array, and scanning it costs exactly the
    // line the middle cell quotes, granting what the last cell says.
    for row in doc_table(&permissions_doc_section(), "| A `permissions` like this |") {
        let entries: serde_json::Value =
            serde_json::from_str(backticked(&row[0])).expect("the cell holds a JSON array");
        let manifest = serde_json::json!({ "permissions": entries }).to_string();
        let scan = scan_of("docs-permission-fault-lines", &manifest);
        assert_eq!(
            scan.logs,
            vec![format!("p: {}", backticked(&row[1]))],
            "the documented line for {}",
            row[0]
        );
        let granted = usize::from(row[2] != "is not granted");
        assert_eq!(
            permission_slugs(&scan).len(),
            granted,
            "the permission {} for {}",
            row[2],
            row[0]
        );
    }
}
