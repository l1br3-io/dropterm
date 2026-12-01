// SPDX-License-Identifier: GPL-3.0-only

//! The scan pin (plugin-vocabulary vocab-2): the manifest vocabulary
//! the table declares and the vocabulary `plugins_manifest` accepts
//! are held equal, both directions, so neither can drift without a
//! red gate. Two extractions walk `plugins_manifest.rs` itself —
//! paths from `CARGO_MANIFEST_DIR`, the lib through `dropterm::core`:
//!
//! - the serde fields of the eight `Raw*` shapes (per struct, with
//!   explicit renames and the kebab-case `rename_all` structs
//!   converted), set-equal to the table's key rows per group;
//! - the literal match arms of the six word sources
//!   (`build_setting_kind`, `build_band`'s edge arms, `build_panel`'s
//!   `on_summon` arms, `build_menu_row`'s `when` arms,
//!   `permission_of`, `parse_manifest`'s activation arms), set-equal
//!   to the table's word rows per group — the activation group's one
//!   extra table row being the derived `on_command:<id>` prefix,
//!   whose source is `DeclaredCommand::activation_event`, not a
//!   literal arm.
//!
//! Behavior rides beside the structure: a fixture manifest
//! exercising every manifest-key row parses with the table-predicted
//! verdict (accepted everywhere — no row documents a fault), every
//! declared item lands in the scan, and the reserved `tab-strip`
//! band id is refused at the scan's own door.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dropterm::core::plugins_manifest::{
    self, Activation, DeclaredEdge, MenuWhen, Permission, SummonAct,
};
use dropterm::core::plugins_vocabulary::{self, VocabGroup};

/// Read a source file of the crate under test, relative to the
/// package manifest dir.
fn crate_source(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

/// The keys of one `Raw*` serde struct: every field but the
/// `#[serde(flatten)]` catch-all, honoring `rename = "…"` attributes
/// and, when `kebab`, converting snake_case field names the way the
/// struct's `rename_all = "kebab-case"` does.
fn struct_keys(source: &str, struct_name: &str, kebab: bool) -> Vec<String> {
    let mut lines = source.lines().peekable();
    for line in lines.by_ref() {
        if line.starts_with(&format!("struct {struct_name} ")) {
            break;
        }
    }
    let mut keys = Vec::new();
    let mut pending_rename: Option<String> = None;
    for line in lines {
        if line == "}" {
            break;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[serde(") {
            if let Some(rename) = trimmed
                .split("rename = \"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
            {
                pending_rename = Some(rename.to_owned());
            }
            continue;
        }
        let is_field = trimmed.starts_with(|c: char| c.is_ascii_lowercase())
            && trimmed.contains(':')
            && !trimmed.starts_with("//");
        if is_field {
            let field = trimmed.split(':').next().unwrap_or_default().trim();
            if field != "unknown" {
                let key = pending_rename.take().unwrap_or_else(|| {
                    if kebab {
                        field.replace('_', "-")
                    } else {
                        field.to_owned()
                    }
                });
                keys.push(key);
            }
            pending_rename = None;
        }
    }
    keys
}

/// The string literals standing in match-arm pattern position
/// (`"word" =>`) inside one function's body — the closed words that
/// function admits. The region runs from the `fn` line to the next
/// top-level item (a `fn` or a `///` doc block), which every source
/// function here respects: none carries an interior `///`.
fn fn_literal_arms(source: &str, fn_name: &str) -> Vec<String> {
    let starts = [format!("fn {fn_name}("), format!("pub fn {fn_name}(")];
    let mut lines = source.lines().peekable();
    for line in lines.by_ref() {
        if starts.iter().any(|start| line.starts_with(start)) {
            break;
        }
    }
    let mut words = Vec::new();
    for line in lines {
        if line.starts_with("fn ") || line.starts_with("pub fn ") || line.starts_with("///") {
            break;
        }
        let trimmed = line.trim_start();
        if !trimmed.starts_with('"') {
            continue;
        }
        // The arm shape `"word" =>`: the text between the first two
        // quotes is the word, and what follows the closing quote is
        // the fat arrow.
        let mut parts = trimmed.split('"');
        let _opening = parts.next();
        let Some(word) = parts.next() else {
            continue;
        };
        let Some(after) = parts.next() else {
            continue;
        };
        if after.trim_start().starts_with("=>") && !word.is_empty() {
            words.push(word.to_owned());
        }
    }
    words
}

/// Set-equality of the table's rows in `group` against the names the
/// source extraction found, with both directions named on failure:
/// a row the source does not carry, and a source word the table
/// lacks.
fn assert_group_set(group: VocabGroup, extracted: &[String], what: &str) {
    let mut table: Vec<String> = plugins_vocabulary::rows_in(group)
        .map(|row| row.name.to_owned())
        .collect();
    let mut source = extracted.to_vec();
    table.sort();
    source.sort();
    assert_eq!(
        table, source,
        "the table's {what} and plugins_manifest's disagree — \
         table-only or source-only names exist"
    );
}

/// The fixture manifest: every manifest-key row, every row-key
/// group, every setting kind, every edge and summon and when word,
/// both activation tokens, the permission slug, a style rule — all
/// legal, so the table-predicted verdict is accepted everywhere.
const FIXTURE_MANIFEST: &str = r##"{
  "name": "Vocab Pin Fixture",
  "commands": [
    { "id": "run-pin", "description": "Run the pin" },
    { "id": "second-cmd", "description": "A second command for the menu's rows" },
    { "id": "third-cmd", "description": "A third command for the always row" }
  ],
  "settings": [
    { "key": "flag", "type": "boolean", "label": "Flag", "default": true, "description": "on or off" },
    { "key": "who", "type": "string", "label": "Who", "default": "you" },
    { "key": "volume", "type": "number", "label": "Volume", "default": 5 },
    { "key": "mode", "type": "enum", "label": "Mode", "enum": ["low", "high"], "default": "high" },
    { "key": "tags", "type": "array", "label": "Tags", "default": ["a"] },
    { "key": "blob", "type": "object", "label": "Blob", "default": { "x": 1 } }
  ],
  "profiles": [
    {
      "id": "dev-shell",
      "name": "Dev shell",
      "command": "bash",
      "cwd": "/tmp",
      "env": { "RUST_BACKTRACE": "1" },
      "color-scheme": "Gruvbox",
      "font-size": 13,
      "scrollback-lines": 1000
    }
  ],
  "bands": [
    { "id": "pin-top", "edge": "top" },
    { "id": "pin-bottom", "edge": "bottom" },
    { "id": "pin-free", "edge": "free" }
  ],
  "panels": [
    { "id": "pin-reveal", "title": "Reveal me", "on_summon": "reveal" },
    { "id": "pin-float", "title": "Float me", "on_summon": "float" }
  ],
  "menu": [
    { "label": "Run pin", "command": "run-pin", "when": "word" },
    { "label": "Select", "command": "second-cmd", "when": "selection" },
    { "label": "Always", "command": "third-cmd" }
  ],
  "permissions": ["clipboard-watch"],
  "styles": [
    { "selector": "terminal", "declarations": { "background": "#000000" } }
  ],
  "activation": ["on_startup", "on_startup_finished"]
}"##;

/// One plugin dir with one manifest inside a fresh scan root under
/// the system temp dir; no manifest is a NotFound shape the scan
/// treats as the silent first run, so every fixture carries one.
fn fixture_root(test: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("dropterm-vocab-pin-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create the fixture root");
    root
}

#[test]
fn vocabulary_scan_pin() {
    let source = crate_source("src/core/plugins_manifest.rs");

    // Direction one: every serde key the scan knows is a table row.
    // (struct, group, kebab-case rename_all?)
    for (struct_name, group, kebab) in [
        ("RawManifest", VocabGroup::ManifestKey, true),
        ("RawCommand", VocabGroup::CommandKey, true),
        ("RawSetting", VocabGroup::SettingRowKey, true),
        ("RawProfile", VocabGroup::ProfileKey, true),
        ("RawBand", VocabGroup::BandKey, false),
        ("RawPanel", VocabGroup::PanelKey, false),
        ("RawMenuRow", VocabGroup::MenuRowKey, false),
        ("RawStyleRule", VocabGroup::StyleRuleKey, true),
    ] {
        let keys = struct_keys(&source, struct_name, kebab);
        assert!(
            !keys.is_empty(),
            "the extraction found no fields on {struct_name} — the walker is broken"
        );
        assert_group_set(group, &keys, &format!("{struct_name} serde keys"));
    }

    // Direction one for the word groups: every literal match arm is
    // a table row. The activation group's third row is the derived
    // `on_command:<id>` prefix — a grammar, not a literal arm — so
    // the extraction is compared against the group minus it.
    for (fn_name, group) in [
        ("build_setting_kind", VocabGroup::SettingKind),
        ("build_band", VocabGroup::EdgeWord),
        ("build_panel", VocabGroup::SummonWord),
        ("build_menu_row", VocabGroup::WhenWord),
        ("permission_of", VocabGroup::PermissionSlug),
    ] {
        let words = fn_literal_arms(&source, fn_name);
        assert!(
            !words.is_empty(),
            "the extraction found no match arms in {fn_name} — the walker is broken"
        );
        assert_group_set(group, &words, &format!("{fn_name} match arms"));
    }
    let activation_words = fn_literal_arms(&source, "parse_manifest");
    assert_eq!(
        activation_words.len(),
        2,
        "parse_manifest carries exactly the two explicit activation arms: {activation_words:?}"
    );
    let activation_expected = [
        activation_words
            .first()
            .map(String::as_str)
            .unwrap_or_default(),
        activation_words
            .get(1)
            .map(String::as_str)
            .unwrap_or_default(),
        "on_command:<id>",
    ];
    let activation_table: Vec<String> = plugins_vocabulary::rows_in(VocabGroup::ActivationToken)
        .map(|row| row.name.to_owned())
        .collect();
    assert_eq!(
        activation_table, activation_expected,
        "the activation group is the two explicit arms plus the derived prefix row"
    );

    // Direction two, behavior: the fixture manifest exercises every
    // manifest-key row and every word row; the scan accepts it all.
    let root = fixture_root("scan");
    let dir = root.join("fixture");
    std::fs::create_dir_all(&dir).expect("create the fixture plugin dir");
    std::fs::write(
        dir.join(plugins_manifest::MANIFEST_FILE_NAME),
        FIXTURE_MANIFEST,
    )
    .expect("write the fixture manifest");

    let scan = plugins_manifest::scan(&root);
    for line in &scan.logs {
        assert!(
            !line.contains("ignoring unknown")
                && !line.contains("skipped")
                && !line.contains("missing its"),
            "the table-predicted verdict is accepted everywhere, the scan logged: {line}"
        );
    }
    let [plugin] = scan.plugins.as_slice() else {
        panic!(
            "expected exactly one scanned plugin, got {:?}",
            scan.plugins
        );
    };
    assert_eq!(plugin.id, "fixture");
    assert!(plugin.has_manifest);
    assert_eq!(plugin.display_name.as_deref(), Some("Vocab Pin Fixture"));
    assert_eq!(plugin.activation, Activation::AtStartup);

    // Commands: the ids and the derived activation prefix grammar.
    let command_ids: Vec<_> = plugin.commands.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(command_ids, ["run-pin", "second-cmd", "third-cmd"]);
    for command in &plugin.commands {
        assert_eq!(
            command.activation_event(),
            format!("on_command:{}", command.id),
            "the derived prefix grammar is what the table's on_command:<id> row states"
        );
    }

    // Settings: all six kinds stand with their declared defaults.
    let setting_keys: Vec<_> = plugin.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        setting_keys,
        ["flag", "who", "volume", "mode", "tags", "blob"],
        "the fixture carries every setting kind in order"
    );
    let kinds: Vec<String> = plugin
        .settings
        .iter()
        .map(|s| format!("{:?}", s.kind))
        .collect();
    let kind_starts = [
        "Boolean { default: true",
        "String { default: \"you\"",
        "Number { default: 5.0",
        "Enum { values: [\"low\", \"high\"], default: \"high\"",
        "Array { default: [String(\"a\")]",
        "Object { default: {\"x\": Number(1)}",
    ];
    for (rendered, expected) in kinds.iter().zip(kind_starts) {
        assert!(
            rendered.starts_with(expected),
            "setting kind mismatch: {rendered} does not start as {expected}"
        );
    }

    // Bands: all three edge words accepted, in declaration order.
    assert_eq!(
        plugin
            .bands
            .iter()
            .map(|band| band.edge)
            .collect::<Vec<_>>(),
        vec![DeclaredEdge::Top, DeclaredEdge::Bottom, DeclaredEdge::Free],
        "the three edge-word rows are all accepted"
    );

    // Panels: both summon words accepted.
    assert_eq!(
        plugin
            .panels
            .iter()
            .map(|panel| panel.on_summon)
            .collect::<Vec<_>>(),
        vec![SummonAct::Reveal, SummonAct::Float],
        "the two summon-word rows are both accepted"
    );

    // Menu: both when words and the absent-when default (always).
    assert_eq!(
        plugin
            .menu
            .iter()
            .map(|row| row.condition)
            .collect::<Vec<_>>(),
        vec![MenuWhen::Word, MenuWhen::Selection, MenuWhen::Always],
        "the when-word rows and the absence rule all hold"
    );

    // Permissions: the one slug of the vocabulary.
    assert_eq!(
        plugin.permissions,
        vec![Permission::ClipboardWatch],
        "the permission-slug row is accepted"
    );

    // Styles: the rule stands with its two keys read.
    assert_eq!(plugin.styles.len(), 1, "the style rule is accepted");
    assert!(
        !plugin.styles[0].declarations.is_empty(),
        "the rule's declarations key was read"
    );

    // Profiles: every profile key row accepted, kebab-case spellings
    // included.
    assert_eq!(plugin.profiles.len(), 1, "the profile is accepted");
    let declared = &plugin.profiles[0];
    assert_eq!(declared.id, "dev-shell");
    assert_eq!(declared.profile.name, "Dev shell");
    assert_eq!(declared.profile.command, "bash");
    assert_eq!(declared.profile.cwd.as_deref(), Some(Path::new("/tmp")));
    assert_eq!(
        declared.profile.color_scheme.as_deref(),
        Some("Gruvbox"),
        "the kebab-case color-scheme key was read"
    );
    assert_eq!(declared.profile.font_size, Some(13));
    assert_eq!(declared.profile.scrollback_lines, Some(1000));
    assert_eq!(
        declared.profile.env,
        Some(BTreeMap::from([(
            "RUST_BACKTRACE".to_owned(),
            "1".to_owned()
        )]))
    );

    // The reserved id grammar word: a manifest band may not take
    // tab-strip; the key itself is accepted, the row refused at the
    // scan's own door, exactly the reserved row's note.
    let reserved_dir = root.join("reserved");
    std::fs::create_dir_all(&reserved_dir).expect("create the reserved fixture dir");
    std::fs::write(
        reserved_dir.join(plugins_manifest::MANIFEST_FILE_NAME),
        r#"{ "bands": [ { "id": "tab-strip", "edge": "top" } ] }"#,
    )
    .expect("write the reserved fixture manifest");
    let reserved_scan = plugins_manifest::scan(&root);
    let reserved = reserved_scan
        .plugins
        .iter()
        .find(|scanned| scanned.id == "reserved")
        .expect("the reserved fixture's plugin stands");
    assert!(
        reserved.bands.is_empty(),
        "the shell's own band id is refused"
    );
    assert!(
        reserved_scan
            .logs
            .iter()
            .any(|line| line.contains("reserved") && line.contains("is the shell's own id")),
        "the refusal line names the reserved word: {:?}",
        reserved_scan.logs
    );

    let _ = std::fs::remove_dir_all(&root);
}
