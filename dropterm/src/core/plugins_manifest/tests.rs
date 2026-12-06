use super::*;
use serde_json::json;

/// A per-test scratch directory under the system temp dir with a
/// process- and test-unique name, removed (best-effort) on drop —
/// the slots/theme-files tests' own shape.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-plugins-manifest-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).expect("create scratch dir");
        Self(path)
    }

    fn plugin(&self, id: &str) -> PathBuf {
        let dir = self.0.join(id);
        fs::create_dir_all(&dir).expect("create plugin dir");
        dir
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(path, contents).expect("write fixture file");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The spec's example manifest, extended with one row of every
/// remaining type — the full-vocabulary parse pin.
const FULL_MANIFEST: &str = r#"{
        "name": "Uptime helpers",
        "commands": [
            { "id": "paste-uptime", "description": "Paste system uptime into the pane" }
        ],
        "settings": [
            { "key": "uptime-format", "type": "enum", "label": "Format",
              "default": "pretty", "enum": ["pretty", "seconds"],
              "description": "How the uptime renders" },
            { "key": "prefix", "type": "string", "label": "Prefix", "default": "" },
            { "key": "enabled", "type": "boolean", "label": "Enabled", "default": true },
            { "key": "interval", "type": "number", "label": "Interval", "default": 2.5 },
            { "key": "tags", "type": "array", "label": "Tags", "default": ["a", 1] },
            { "key": "layout", "type": "object", "label": "Layout",
              "default": { "side": "left" } }
        ],
        "activation": ["on_startup"]
    }"#;

#[test]
fn empty_dir_scans_empty_silently() {
    let dir = TempDir::new("empty");
    let scan = scan(&dir.0);
    assert!(scan.plugins.is_empty());
    assert!(scan.logs.is_empty());
}

#[test]
fn stray_non_lua_files_stay_silent() {
    let dir = TempDir::new("stray");
    dir.write("README.md", "notes");
    dir.write("notes.txt", "notes");
    let scan = scan(&dir.0);
    assert!(scan.plugins.is_empty());
    assert!(scan.logs.is_empty());
}

#[test]
fn loose_lua_skipped_with_one_line() {
    let dir = TempDir::new("loose");
    dir.write("loose.lua", "print('hi')");
    let scan = scan(&dir.0);
    assert!(scan.plugins.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "skipped loose loose.lua: plugins are plugin dirs now \
                 (plugins/<id>/plugin.lua); see docs/docs/plugins.md"
                .to_owned()
        ]
    );
}

#[test]
fn non_slug_dir_skipped_with_one_line() {
    let dir = TempDir::new("non-slug");
    dir.plugin("Uptime");
    dir.plugin("up_time");
    let scan = scan(&dir.0);
    assert!(scan.plugins.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "skipped Uptime: not a plugin id (lowercase letters, digits, hyphens, \
                 up to 64 characters); see docs/docs/plugins.md"
                .to_owned(),
            "skipped up_time: not a plugin id (lowercase letters, digits, hyphens, \
                 up to 64 characters); see docs/docs/plugins.md"
                .to_owned(),
        ]
    );
}

#[test]
fn manifest_less_dir_is_eager_with_nudge() {
    let dir = TempDir::new("eager");
    let plugin = dir.plugin("foo");
    fs::write(plugin.join(SCRIPT_FILE_NAME), "print('hi')").expect("write script");
    let scan = scan(&dir.0);
    assert_eq!(scan.logs.len(), 1);
    assert!(
        scan.logs[0].contains("docs/docs/plugins.md"),
        "the nudge names the docs anchor"
    );
    assert_eq!(scan.plugins.len(), 1);
    let plugin = &scan.plugins[0];
    assert_eq!(plugin.id, "foo");
    assert!(!plugin.has_manifest);
    assert!(plugin.has_script);
    assert_eq!(plugin.activation, Activation::AtStartup);
    assert!(plugin.commands.is_empty());
    assert!(plugin.settings.is_empty());
}

#[test]
fn malformed_manifest_skips_plugin_with_one_line() {
    let dir = TempDir::new("malformed");
    let plugin = dir.plugin("bad");
    fs::write(plugin.join(MANIFEST_FILE_NAME), "{ not json").expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.plugins.is_empty());
    assert_eq!(scan.logs.len(), 1);
    assert!(
        scan.logs[0].starts_with("skipped bad: plugin.json: "),
        "the skip names the plugin and the manifest: {:?}",
        scan.logs[0]
    );
}

#[test]
fn unreadable_manifest_file_skips_with_one_line() {
    let dir = TempDir::new("unreadable");
    let plugin = dir.plugin("weird");
    fs::create_dir_all(plugin.join(MANIFEST_FILE_NAME)).expect("manifest as a dir");
    let scan = scan(&dir.0);
    assert!(scan.plugins.is_empty());
    assert_eq!(scan.logs.len(), 1);
    assert!(
        scan.logs[0].starts_with("skipped weird: plugin.json unreadable: "),
        "{:?}",
        scan.logs[0]
    );
}

#[test]
fn full_vocabulary_manifest_parses_exactly() {
    let dir = TempDir::new("full");
    let plugin = dir.plugin("uptime-helpers");
    fs::write(plugin.join(MANIFEST_FILE_NAME), FULL_MANIFEST).expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(scan.plugins.len(), 1);
    let plugin = &scan.plugins[0];
    assert_eq!(plugin.id, "uptime-helpers");
    assert_eq!(plugin.display_name.as_deref(), Some("Uptime helpers"));
    assert!(plugin.has_manifest);
    assert!(!plugin.has_script);
    assert_eq!(plugin.activation, Activation::AtStartup);
    assert_eq!(
        plugin.commands,
        vec![DeclaredCommand {
            id: "paste-uptime".to_owned(),
            description: "Paste system uptime into the pane".to_owned(),
        }]
    );
    assert_eq!(plugin.settings.len(), 6);
    assert_eq!(
        plugin.settings[0].kind,
        SettingKind::Enum {
            values: vec!["pretty".to_owned(), "seconds".to_owned()],
            default: "pretty".to_owned(),
        }
    );
    assert_eq!(
        plugin.settings[1].kind,
        SettingKind::String {
            default: String::new()
        }
    );
    assert_eq!(
        plugin.settings[2].kind,
        SettingKind::Boolean { default: true }
    );
    assert_eq!(
        plugin.settings[3].kind,
        SettingKind::Number { default: 2.5 }
    );
    assert_eq!(
        plugin.settings[4].kind,
        SettingKind::Array {
            default: vec![json!("a"), json!(1)]
        }
    );
    let mut layout = serde_json::Map::new();
    layout.insert("side".to_owned(), json!("left"));
    assert_eq!(
        plugin.settings[5].kind,
        SettingKind::Object { default: layout }
    );
}

#[test]
fn derived_activation_event_carries_the_slug() {
    let command = DeclaredCommand {
        id: "paste-uptime".to_owned(),
        description: String::new(),
    };
    assert_eq!(command.activation_event(), "on_command:paste-uptime");
}

#[test]
fn unknown_manifest_keys_ignored_with_one_line_each() {
    let dir = TempDir::new("unknown-keys");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "name": "P",
                "on-startup-note": true,
                "commands": [
                    { "id": "go", "description": "d", "extra": 1 }
                ],
                "settings": [
                    { "key": "k", "type": "string", "label": "L", "widget": {} }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert_eq!(scan.plugins.len(), 1);
    assert_eq!(
        scan.logs,
        vec![
            "p: ignoring unknown manifest key 'on-startup-note'".to_owned(),
            "p: ignoring unknown command key 'extra'".to_owned(),
            "p: ignoring unknown setting key 'widget'".to_owned(),
        ]
    );
}

/// The `$schema` key is the editor's pointer to the manifest's
/// shape, so the top level tolerates it without a line. Inside a
/// row it is an unknown key like any other.
#[test]
fn the_schema_key_is_tolerated_at_the_top_level_alone() {
    let dir = TempDir::new("schema-key");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "$schema": "https://example.com/plugin.schema.json",
                "name": "P",
                "settings": [
                    { "key": "k", "type": "string", "label": "L", "$schema": "x" }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert_eq!(scan.plugins.len(), 1);
    assert_eq!(
        scan.logs,
        vec!["p: ignoring unknown setting key '$schema'".to_owned()]
    );
}

#[test]
fn duplicate_command_ids_keep_the_first_with_one_line() {
    let dir = TempDir::new("dup-command");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "commands": [
                    { "id": "go", "description": "first" },
                    { "id": "go", "description": "second" }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert_eq!(
        scan.plugins[0].commands,
        vec![DeclaredCommand {
            id: "go".to_owned(),
            description: "first".to_owned(),
        }]
    );
    assert_eq!(
        scan.logs,
        vec!["p: manifest command 'go' declared twice; keeping the first".to_owned()]
    );
}

#[test]
fn duplicate_setting_keys_keep_the_first_with_one_line() {
    let dir = TempDir::new("dup-setting");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "settings": [
                    { "key": "k", "type": "string", "label": "L" },
                    { "key": "k", "type": "boolean", "label": "M" }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert_eq!(scan.plugins[0].settings.len(), 1);
    assert_eq!(
        scan.logs,
        vec!["p: setting 'k' declared twice; keeping the first".to_owned()]
    );
}

#[test]
fn invalid_command_ids_reject_the_entry_with_one_line() {
    let dir = TempDir::new("bad-command");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{ "commands": [ { "id": "Bad Id", "description": "d" } ] }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.plugins[0].commands.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: manifest command 'Bad Id' would not register: names are lowercase \
                 slugs (letters, digits, hyphens) up to 64 characters"
                .to_owned()
        ]
    );
}

#[test]
fn commands_missing_required_fields_reject_the_entry_with_one_line() {
    let dir = TempDir::new("missing-command");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "commands": [
                    { "description": "no id" },
                    { "id": "ok" }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.plugins[0].commands.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: a manifest command is missing its 'id'; skipping the command".to_owned(),
            "p: manifest command 'ok' is missing its 'description'; skipping the command"
                .to_owned(),
        ]
    );
}

#[test]
fn settings_rows_missing_required_fields_reject_the_row_with_one_line() {
    let dir = TempDir::new("missing-setting");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "settings": [
                    { "type": "string", "label": "no key" },
                    { "key": "k", "label": "no type" },
                    { "key": "k2", "type": "string" },
                    { "key": "k3", "type": "widget", "label": "L" }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.plugins[0].settings.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: a settings row is missing its 'key'; skipping the row".to_owned(),
            "p: setting 'k' is missing its 'type'; skipping the row".to_owned(),
            "p: setting 'k2' is missing its 'label'; skipping the row".to_owned(),
            "p: setting 'k3' has an unknown type 'widget'; skipping the row".to_owned(),
        ]
    );
}

#[test]
fn enum_row_without_values_is_skipped_with_one_line() {
    let dir = TempDir::new("enum-empty");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "settings": [
                    { "key": "e", "type": "enum", "label": "E" },
                    { "key": "e2", "type": "enum", "label": "E", "enum": [] }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.plugins[0].settings.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: setting 'e' needs a non-empty 'enum' list; skipping the row".to_owned(),
            "p: setting 'e2' needs a non-empty 'enum' list; skipping the row".to_owned(),
        ]
    );
}

#[test]
fn wrong_typed_defaults_fall_to_the_builtin_with_one_line() {
    let dir = TempDir::new("bad-default");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "settings": [
                    { "key": "b", "type": "boolean", "label": "B", "default": "yes" },
                    { "key": "s", "type": "string", "label": "S", "default": 5 },
                    { "key": "n", "type": "number", "label": "N", "default": "3" },
                    { "key": "e", "type": "enum", "label": "E", "default": "bogus",
                      "enum": ["one", "two"] },
                    { "key": "a", "type": "array", "label": "A", "default": {} },
                    { "key": "o", "type": "object", "label": "O", "default": [] }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    let settings = &scan.plugins[0].settings;
    assert_eq!(settings[0].kind, SettingKind::Boolean { default: false });
    assert_eq!(
        settings[1].kind,
        SettingKind::String {
            default: String::new()
        }
    );
    assert_eq!(settings[2].kind, SettingKind::Number { default: 0.0 });
    assert_eq!(
        settings[3].kind,
        SettingKind::Enum {
            values: vec!["one".to_owned(), "two".to_owned()],
            default: "one".to_owned(),
        }
    );
    assert_eq!(
        settings[4].kind,
        SettingKind::Array {
            default: Vec::new()
        }
    );
    assert_eq!(
        settings[5].kind,
        SettingKind::Object {
            default: serde_json::Map::new()
        }
    );
    assert_eq!(scan.logs.len(), 6, "{:?}", scan.logs);
    assert!(
        scan.logs
            .iter()
            .all(|line| line.ends_with("default is the wrong type; using the builtin default")),
        "{:?}",
        scan.logs
    );
}

#[test]
fn missing_defaults_use_the_builtin_silently() {
    let dir = TempDir::new("no-default");
    let plugin = dir.plugin("p");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{
                "settings": [
                    { "key": "b", "type": "boolean", "label": "B" },
                    { "key": "s", "type": "string", "label": "S" },
                    { "key": "e", "type": "enum", "label": "E", "enum": ["x"] }
                ]
            }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    let settings = &scan.plugins[0].settings;
    assert_eq!(settings[0].kind, SettingKind::Boolean { default: false });
    assert_eq!(
        settings[1].kind,
        SettingKind::String {
            default: String::new()
        }
    );
    assert_eq!(
        settings[2].kind,
        SettingKind::Enum {
            values: vec!["x".to_owned()],
            default: "x".to_owned(),
        }
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
}

#[test]
fn activation_tokens_resolve_with_the_strongest_winning() {
    let manifest = |activation: &str| {
        format!(
            r#"{{ "commands": [{{ "id": "go", "description": "d" }}], "activation": {activation} }}"#
        )
    };
    let resolve = |activation: &str| {
        let dir = TempDir::new("activation");
        let plugin = dir.plugin("p");
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest(activation)).expect("write manifest");
        scan(&dir.0)
    };
    assert_eq!(
        resolve(r#"["on_startup"]"#).plugins[0].activation,
        Activation::AtStartup
    );
    assert_eq!(
        resolve(r#"["on_startup_finished"]"#).plugins[0].activation,
        Activation::AfterStartup
    );
    assert_eq!(
        resolve(r#"["on_startup", "on_startup_finished"]"#).plugins[0].activation,
        Activation::AtStartup
    );
    assert_eq!(
        resolve(r#"["on_startup_finished", "on_startup"]"#).plugins[0].activation,
        Activation::AtStartup
    );
    // No explicit token with declared commands: lazy.
    assert_eq!(resolve("[]").plugins[0].activation, Activation::Lazy);
    // Unknown tokens log and are ignored.
    let scan = resolve(r#"["on_gaze"]"#);
    assert_eq!(scan.plugins[0].activation, Activation::Lazy);
    assert_eq!(
        scan.logs,
        vec!["p: ignoring unknown activation 'on_gaze'".to_owned()]
    );
}

#[test]
fn scan_orders_plugins_by_dir_name() {
    let dir = TempDir::new("ordering");
    for id in ["zeta", "alpha", "mid"] {
        let plugin = dir.plugin(id);
        fs::write(plugin.join(SCRIPT_FILE_NAME), "print('hi')").expect("write script");
    }
    let scan = scan(&dir.0);
    let ids: Vec<&str> = scan.plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["alpha", "mid", "zeta"]);
}

#[test]
fn deeper_nesting_is_ignored() {
    let dir = TempDir::new("nesting");
    let plugin = dir.plugin("outer");
    fs::write(plugin.join(MANIFEST_FILE_NAME), r#"{ "name": "Outer" }"#).expect("write manifest");
    fs::create_dir_all(plugin.join("inner")).expect("create nested dir");
    fs::write(
        plugin.join("inner").join(SCRIPT_FILE_NAME),
        "print('nested')",
    )
    .expect("write nested script");
    let scan = scan(&dir.0);
    assert_eq!(scan.plugins.len(), 1);
    assert_eq!(scan.plugins[0].id, "outer");
    assert!(!scan.plugins[0].has_script, "nested plugin.lua is not seen");
}

#[test]
fn missing_store_reads_empty_silently() {
    let dir = TempDir::new("store-missing");
    let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
    assert!(values.is_empty());
    assert!(logs.is_empty());
}

#[test]
fn malformed_store_reads_empty_with_one_line() {
    let dir = TempDir::new("store-bad");
    dir.write(STORE_FILE_NAME, "{");
    let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
    assert!(values.is_empty());
    assert_eq!(logs.len(), 1);
    assert!(
        logs[0].starts_with("plugins-settings.json is not valid JSON: "),
        "{logs:?}"
    );
}

#[test]
fn non_object_store_root_reads_empty_with_one_line() {
    let dir = TempDir::new("store-array");
    dir.write(STORE_FILE_NAME, "[]");
    let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
    assert!(values.is_empty());
    assert_eq!(
        logs,
        vec!["plugins-settings.json is not an object; starting empty".to_owned()]
    );
}

#[test]
fn non_object_store_entry_dropped_with_one_line() {
    let dir = TempDir::new("store-entry");
    dir.write(STORE_FILE_NAME, r#"{ "good": { "k": true }, "p": 5 }"#);
    let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
    assert_eq!(values.len(), 1);
    assert!(values.contains_key("good"));
    assert_eq!(
        logs,
        vec!["plugins-settings.json: dropping 'p' entries (expected an object)".to_owned()]
    );
}

#[test]
fn store_round_trips_every_settings_type() {
    let dir = TempDir::new("store-roundtrip");
    let path = dir.0.join(STORE_FILE_NAME);
    let mut values = StoreValues::new();
    let mut rows = BTreeMap::new();
    rows.insert("b".to_owned(), json!(true));
    rows.insert("s".to_owned(), json!("text"));
    rows.insert("n".to_owned(), json!(2.5));
    rows.insert("e".to_owned(), json!("pretty"));
    rows.insert("a".to_owned(), json!([1, "x"]));
    rows.insert("o".to_owned(), json!({ "k": null }));
    values.insert("p".to_owned(), rows);

    write_store(&path, &values).expect("write store");
    let (read_back, logs) = read_store(&path);
    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(read_back, values);
}

#[test]
fn store_write_is_atomic_and_overwrites() {
    let dir = TempDir::new("store-atomic");
    let path = dir.0.join(STORE_FILE_NAME);
    let mut first = StoreValues::new();
    first.insert(
        "p".to_owned(),
        BTreeMap::from([("k".to_owned(), json!("first"))]),
    );
    write_store(&path, &first).expect("first write");
    let mut second = StoreValues::new();
    second.insert(
        "p".to_owned(),
        BTreeMap::from([("k".to_owned(), json!("second"))]),
    );
    write_store(&path, &second).expect("second write");

    let (values, _) = read_store(&path);
    assert_eq!(
        values["p"]["k"],
        json!("second"),
        "the rename replaced the file"
    );
    let leftovers: Vec<_> = fs::read_dir(&dir.0)
        .expect("read dir")
        .filter_map(|entry| {
            let name = entry.expect("entry").file_name().into_string().ok()?;
            Path::new(&name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
                .then_some(name)
        })
        .collect();
    assert!(
        leftovers.is_empty(),
        "no temp file left behind: {leftovers:?}"
    );
}

/// The text between a cell's backticks.
fn backticked(cell: &str) -> &str {
    cell.strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
        .expect("a backticked cell")
}

/// The data rows of the markdown table whose header line starts
/// with `header` in `section`: each cell trimmed, the header row
/// and its rule skipped.
fn doc_table(section: &str, header: &str) -> Vec<Vec<String>> {
    let table = &section[section.find(header).expect("the table's header")..];
    let table = &table[..table.find("\n\n").unwrap_or(table.len())];
    table
        .lines()
        .skip(2)
        .map(|line| {
            line.trim()
                .trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

/// The scan's plugin ids, in order.
fn ids(scan: &PluginScan) -> Vec<&str> {
    scan.plugins
        .iter()
        .map(|plugin| plugin.id.as_str())
        .collect()
}

/// The `(label, command)` of every menu row a scan holds, plugin
/// by plugin, in declaration order.
fn menu_addresses(scan: &PluginScan) -> Vec<(&str, &str)> {
    scan.plugins
        .iter()
        .flat_map(|plugin| plugin.menu.iter())
        .map(|row| (row.label.as_str(), row.command.as_str()))
        .collect()
}

/// The slugs of the permissions a one-plugin scan's plugin
/// declares, in declaration order.
fn permission_slugs(scan: &PluginScan) -> Vec<&'static str> {
    assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
    scan.plugins[0]
        .permissions
        .iter()
        .map(Permission::slug)
        .collect()
}

fn plugin_with_row(id: &str, name: Option<&str>, key: &str, kind: SettingKind) -> ScannedPlugin {
    ScannedPlugin {
        id: id.to_owned(),
        display_name: name.map(std::borrow::ToOwned::to_owned),
        has_script: true,
        has_manifest: true,
        activation: Activation::Lazy,
        commands: Vec::new(),
        styles: Vec::new(),
        profiles: Vec::new(),
        bands: Vec::new(),
        panels: Vec::new(),
        menu: Vec::new(),
        tab_menu: Vec::new(),
        permissions: Vec::new(),
        embedded: false,
        settings: vec![DeclaredSetting {
            key: key.to_owned(),
            label: format!("{key} label"),
            kind,
            description: None,
        }],
    }
}

fn plugins_doc() -> String {
    fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/docs/plugin-manifest.md"
    ))
    .expect("plugin-manifest.md is in-tree")
}

/// The Profiles subsection of docs/docs/plugin-manifest.md.
fn profiles_doc_section() -> String {
    let doc = plugins_doc();
    doc[doc.find("### Profiles").expect("the Profiles subsection")..].to_owned()
}

/// One plugin dir `p` over `manifest`, scanned.
fn scan_of(tag: &str, manifest: &str) -> PluginScan {
    let dir = TempDir::new(tag);
    let plugin = dir.plugin("p");
    fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
    scan(&dir.0)
}

/// The `(label, command)` of every tab-menu row a scan holds,
/// plugin by plugin, in declaration order.
fn tab_menu_addresses(scan: &PluginScan) -> Vec<(&str, &str)> {
    scan.plugins
        .iter()
        .flat_map(|plugin| plugin.tab_menu.iter())
        .map(|row| (row.label.as_str(), row.command.as_str()))
        .collect()
}

mod clipboard_signal;
mod context_menu_rows;
mod link_watch;
mod panel_bands;
mod panel_float;
mod plugin_manifest;
mod plugin_storage;
mod plugin_tab_menu;
mod profile_contrib;
mod style_engine;
