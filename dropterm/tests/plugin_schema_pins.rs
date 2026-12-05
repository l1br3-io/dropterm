// SPDX-License-Identifier: GPL-3.0-only

//! The schema pin (plugin-schema chunk Tasks 2 and 3): the JSON
//! Schema at `plugin-kit/plugin.schema.json`, the vocabulary
//! (`plugins_vocabulary`), and the scan's verdicts
//! (`plugins_manifest`) are held equal, so no name, kind, or word
//! drifts between the schema an agent edits against and the contract
//! the scan enforces. Paths from `CARGO_MANIFEST_DIR`, the lib
//! through `dropterm::core` — the house shape of the sibling
//! vocabulary pin.
//!
//! schema_pin_vocabulary holds schema ⇔ vocabulary: the manifest-key
//! rows are the schema's top-level properties, both directions, and
//! each nested word enum (kinds, edges, `on_summon`, `when`,
//! permissions, activation tokens, style-rule keys) is set-equal to
//! its vocabulary group, as the tab-menu row's keys are to its item's
//! properties. The activation enum holds the two literal
//! tokens only — the group's third row, the derived
//! `on_command:<id>` prefix, is a grammar a manifest never writes,
//! so the schema must not advertise it as a literal.
//!
//! Advisory manifest-level names: none exist. The vocabulary's
//! advisory rows are the three container words — runtime words a
//! `panel_view` container names — which no manifest key can carry.
//! The per-row assert below keeps that ruling honest: an advisory
//! manifest-level row fails this pin until its schema presence is
//! decided per the chunk (asserted present only where the scan
//! accepts it — warn-and-ignore — with this comment updated to say
//! so).
//!
//! schema_scan_pin_verdicts holds schema ⇔ scan: one fixture per
//! verdict class the scan produces (accepted, warn-and-ignore key,
//! row-level fault, structural fault), each paired with the schema
//! verdict its class demands. The schema verdict is read from the
//! schema's own structure — required-ness, `additionalProperties`,
//! enum membership, types, and the enum-kind conditional — without
//! running a validator (the chunk's dependency-free rule). The
//! classes agree: a faulting scan is schema-invalid, an accepted
//! scan is schema-valid. The one deliberate divergence — the schema
//! rejects what the scan merely warns about, the chunk's
//! fastest-feedback rule — is the warn fixture, named on its row.
//!
//! The real validator (plugin-kit-hardening Task A6): `jsonschema`, a
//! dev-dependency with its default features off, compiles the schema
//! once, offline, and is the authority for every keyword the
//! structural checker does not read (`pattern`, `maxLength`,
//! `minimum`, `maximum`, `not`, `$ref`, and the per-kind `default`
//! conditionals). The document is valid under its own draft, each
//! tightened rule rejects a negative fixture, every example manifest
//! validates, and the four verdict fixtures keep their verdicts. The
//! structural checker keeps the verdict pin above.

use std::path::{Path, PathBuf};

use dropterm::core::plugins_manifest::{
    self, Activation, DeclaredEdge, MenuWhen, Permission, SummonAct,
};
use dropterm::core::plugins_vocabulary::{self, VocabGroup, VocabPin};
use serde_json::{Value, json};

/// The schema document, parsed under serde_json — Task 1's parse
/// criterion lives here: the pin cannot run against a schema that
/// does not parse.
fn schema_document() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugin-kit/plugin.schema.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    serde_json::from_str(&text).expect("the schema parses under serde_json")
}

/// One subschema, walking steps from the root: a step names either a
/// property of the current object schema or its `items` (array
/// schemas), whichever the node carries — `items` is never a
/// manifest key, so the two descent shapes cannot collide.
fn subschema<'a>(schema: &'a Value, steps: &[&str]) -> &'a Value {
    let mut node = schema;
    for step in steps {
        if *step == "items" && node.get("items").is_some() {
            node = &node["items"];
        } else {
            node = &node["properties"][step];
        }
    }
    node
}

/// The schema's property names at the subschema the steps reach.
fn property_names(schema: &Value, steps: &[&str]) -> Vec<String> {
    let node = subschema(schema, steps);
    node["properties"]
        .as_object()
        .unwrap_or_else(|| {
            panic!(
                "an object schema carries properties (at {steps:?}) — \
                 the walker or the schema is broken"
            )
        })
        .keys()
        .cloned()
        .collect()
}

/// The subschema's string enum at the given walk.
fn enum_words(schema: &Value, steps: &[&str]) -> Vec<String> {
    let node = subschema(schema, steps);
    node["enum"]
        .as_array()
        .unwrap_or_else(|| panic!("the subschema at {steps:?} closes a string enum"))
        .iter()
        .map(|word| word.as_str().expect("enum words are strings").to_owned())
        .collect()
}

/// The table's names in one group, as sorted strings.
fn group_names(group: VocabGroup) -> Vec<String> {
    let mut names: Vec<String> = plugins_vocabulary::rows_in(group)
        .map(|row| row.name.to_owned())
        .collect();
    names.sort();
    names
}

/// Set-equality of the table's names and the schema's, both
/// directions named on failure — a row the schema lacks, and a
/// schema name the table lacks (the sibling vocabulary pin's
/// `assert_group_set`, turned schemaward).
fn assert_set_equal(mut table: Vec<String>, mut schema_names: Vec<String>, what: &str) {
    table.sort();
    schema_names.sort();
    assert_eq!(
        table, schema_names,
        "the table's {what} and the schema's disagree — \
         table-only or schema-only names exist"
    );
}

#[test]
fn schema_pin_vocabulary() {
    let schema = schema_document();

    // The dialect is 2020-12 (Task 1's draft-key criterion).
    assert_eq!(
        schema["$schema"].as_str(),
        Some("https://json-schema.org/draft/2020-12/schema"),
        "the schema advertises the 2020-12 dialect"
    );

    // The manifest keys: the vocabulary's ManifestKey rows are the
    // schema's top-level properties, both directions, beside `$schema`
    // itself: the editor's pointer to this file, which no contract row
    // names and every manifest may carry.
    let mut top_level = property_names(&schema, &[]);
    assert!(
        top_level.iter().any(|name| name == "$schema"),
        "the schema allows the `$schema` key"
    );
    assert_eq!(
        schema["properties"]["$schema"]["type"], "string",
        "`$schema` is a string: the schema's URL"
    );
    top_level.retain(|name| name != "$schema");
    assert_set_equal(
        group_names(VocabGroup::ManifestKey),
        top_level,
        "manifest keys",
    );

    // No advisory manifest-level row rides the schema (see the
    // header's advisory paragraph): every ManifestKey row is pinned,
    // so the whole top-level property set is mechanically grounded.
    for row in plugins_vocabulary::rows() {
        if row.group == VocabGroup::ManifestKey {
            assert!(
                matches!(row.pin, VocabPin::Pinned { .. }),
                "manifest key `{}` is advisory — decide its schema \
                 presence per the chunk (asserted present only where \
                 the scan accepts it) and update this pin",
                row.name
            );
        }
    }

    // The nested word enums, each set-equal to its group.
    assert_set_equal(
        group_names(VocabGroup::SettingKind),
        enum_words(&schema, &["settings", "items", "type"]),
        "setting kinds",
    );
    assert_set_equal(
        group_names(VocabGroup::EdgeWord),
        enum_words(&schema, &["bands", "items", "edge"]),
        "edge words",
    );
    assert_set_equal(
        group_names(VocabGroup::SummonWord),
        enum_words(&schema, &["panels", "items", "on_summon"]),
        "summon words",
    );
    assert_set_equal(
        group_names(VocabGroup::WhenWord),
        enum_words(&schema, &["menu", "items", "when"]),
        "when words",
    );
    assert_set_equal(
        group_names(VocabGroup::PermissionSlug),
        enum_words(&schema, &["permissions", "items"]),
        "permission slugs",
    );

    // Activation: the enum holds the group's literal rows only —
    // the derived `on_command:<id>` prefix is a grammar row (a
    // manifest never writes it), so it must not be advertised as a
    // literal token.
    let derived = plugins_vocabulary::row_in(VocabGroup::ActivationToken, "on_command:<id>")
        .expect("the derived activation prefix is a table row");
    assert!(
        derived.grammar.is_some(),
        "the derived prefix row carries its grammar"
    );
    let mut literal_tokens: Vec<String> = plugins_vocabulary::rows_in(VocabGroup::ActivationToken)
        .filter(|row| row.grammar.is_none())
        .map(|row| row.name.to_owned())
        .collect();
    let mut schema_tokens = enum_words(&schema, &["activation", "items"]);
    literal_tokens.sort();
    schema_tokens.sort();
    assert_eq!(
        literal_tokens, schema_tokens,
        "the activation enum is the two literal tokens — \
         the derived prefix stays out of it"
    );

    // The style rule's keys: the StyleRuleKey rows are the styles
    // item's properties, both directions.
    assert_set_equal(
        group_names(VocabGroup::StyleRuleKey),
        property_names(&schema, &["styles", "items"]),
        "style-rule keys",
    );

    // The tab-menu row's keys: the TabMenuRowKey rows are the
    // tab-menu item's properties, both directions.
    assert_set_equal(
        group_names(VocabGroup::TabMenuRowKey),
        property_names(&schema, &["tab-menu", "items"]),
        "tab-menu-row keys",
    );
}

/// The four verdict classes the scan produces — the chunk's fixture
/// set: accepted clean, a warned-and-ignored key, a faulted row, a
/// structurally skipped manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanVerdict {
    Accepted,
    WarnAndIgnore,
    RowFault,
    Structural,
}

/// One fixture manifest and the verdicts it must earn: the schema's,
/// read from its own structure, and the scan's, classified from its
/// log bodies. `note` says why the pair is right — for the
/// divergence row, the deliberate mismatch named for the reader.
struct Fixture {
    name: &'static str,
    manifest: &'static str,
    schema_accepts: bool,
    scan_verdict: ScanVerdict,
    note: &'static str,
}

/// The scan's verdict class for one fixture scan, from the log
/// bodies' house shapes: `skipped …` is the whole manifest's
/// structural skip; `…; skipping the …` a faulted row; `ignoring …`
/// a warned-and-ignored key or entry; no line at all, accepted.
fn scan_verdict(scan: &plugins_manifest::PluginScan) -> ScanVerdict {
    if scan.logs.iter().any(|line| line.contains("skipped")) {
        ScanVerdict::Structural
    } else if scan
        .logs
        .iter()
        .any(|line| line.contains("; skipping the "))
    {
        ScanVerdict::RowFault
    } else if scan.logs.iter().any(|line| line.contains("ignoring")) {
        ScanVerdict::WarnAndIgnore
    } else {
        ScanVerdict::Accepted
    }
}

/// The schema's verdict for one manifest, read from the schema's own
/// structure — required-ness, `additionalProperties`, enum
/// membership, types, `minItems`, and the enum-kind conditional —
/// without running a validator (the chunk's dependency-free rule).
/// Constraint shapes the checker does not know panic: a schema the
/// pin cannot read must fail loudly, never pass silently.
fn schema_accepts(schema: &Value, manifest: &Value) -> bool {
    subschema_accepts(schema, manifest)
}

/// The schema verdict for one instance under one subschema.
fn subschema_accepts(schema: &Value, instance: &Value) -> bool {
    // The declared type. `integer` reads serde_json's integral
    // representations, matching the scan's whole-number reads.
    if let Some(word) = schema["type"].as_str() {
        let holds = match word {
            "object" => instance.is_object(),
            "array" => instance.is_array(),
            "string" => instance.is_string(),
            "integer" => instance.is_i64() || instance.is_u64(),
            "number" => instance.is_number(),
            other => panic!("the checker does not know the type '{other}'"),
        };
        if !holds {
            return false;
        }
    }

    // A closed string enum.
    if let Some(words) = schema["enum"].as_array() {
        let holds = instance.as_str().is_some_and(|word| {
            words
                .iter()
                .any(|candidate| candidate.as_str() == Some(word))
        });
        if !holds {
            return false;
        }
    }

    // A minimum array length.
    if let Some(min) = schema["minItems"].as_u64()
        && instance
            .as_array()
            .is_some_and(|items| (items.len() as u64) < min)
    {
        return false;
    }

    if instance.is_object() {
        let map = instance.as_object().expect("the instance is an object");

        // Required keys present.
        if let Some(required) = schema["required"].as_array() {
            for key in required {
                let key = key.as_str().expect("required entries are strings");
                if !map.contains_key(key) {
                    return false;
                }
            }
        }

        // The map's openness: closed to the named properties, or
        // open with every unnamed value under a value schema (the
        // profile's `env` string map).
        match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => {
                let properties = schema["properties"]
                    .as_object()
                    .expect("a closed object schema carries properties");
                if map.keys().any(|key| !properties.contains_key(key)) {
                    return false;
                }
            }
            Some(value_schema @ Value::Object(_)) => {
                let properties = schema["properties"].as_object();
                for (key, value) in map {
                    if properties.is_some_and(|props| props.contains_key(key)) {
                        continue;
                    }
                    if !subschema_accepts(value_schema, value) {
                        return false;
                    }
                }
            }
            Some(other) => {
                panic!("the checker does not know this additionalProperties form: {other}")
            }
            None => {}
        }

        // Each named property under its own subschema.
        if let Some(properties) = schema["properties"].as_object() {
            for (key, value) in map {
                if let Some(prop_schema) = properties.get(key)
                    && !subschema_accepts(prop_schema, value)
                {
                    return false;
                }
            }
        }

        // The conditional (allOf/if/then): when the condition's key
        // holds its const — the setting type is `enum` — the
        // consequence's required keys must be present.
        if let Some(branches) = schema["allOf"].as_array() {
            for branch in branches {
                // A branch the checker cannot read (`$ref`, `not`) is
                // the real validator's; it skips the branch here.
                let (Some(condition), Some(consequence)) = (branch.get("if"), branch.get("then"))
                else {
                    continue;
                };
                let key = condition["required"]
                    .as_array()
                    .and_then(|keys| keys.first())
                    .and_then(Value::as_str)
                    .expect("the condition names one required key");
                let const_word = condition["properties"][key]["const"]
                    .as_str()
                    .expect("the condition compares a string const");
                if map.get(key).and_then(Value::as_str) == Some(const_word)
                    && let Some(required) = consequence["required"].as_array()
                {
                    for needed in required {
                        let needed = needed.as_str().expect("required entries are strings");
                        if !map.contains_key(needed) {
                            return false;
                        }
                    }
                }
            }
        }
    }

    // Array elements under the item subschema.
    if instance.is_array() {
        let items = schema["items"]
            .as_object()
            .expect("an array schema carries items");
        let items_schema = Value::Object(items.clone());
        for element in instance.as_array().expect("the instance is an array") {
            if !subschema_accepts(&items_schema, element) {
                return false;
            }
        }
    }

    true
}

/// One plugin dir holding one manifest, under a fresh scan root in
/// the system temp dir keyed by process id and fixture name (the
/// sibling vocabulary pin's fixture_root, one root per fixture).
fn fixture_root(test: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("dropterm-schema-pin-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create the fixture root");
    root
}

/// One fixture per verdict class the scan produces, shared by the
/// structural verdict pin and the real-validator pins.
fn verdict_fixtures() -> [Fixture; 4] {
    [
        Fixture {
            name: "accepted",
            manifest: r##"{
  "name": "Schema Pin Fixture",
  "commands": [
    { "id": "greet", "description": "Say hello" },
    { "id": "wave", "description": "Wave goodbye" }
  ],
  "settings": [
    { "key": "tone", "type": "enum", "label": "Tone", "enum": ["hi", "ho"], "default": "hi" },
    { "key": "loud", "type": "boolean", "label": "Loud", "description": "Shout it" }
  ],
  "profiles": [
    {
      "id": "pin-shell",
      "name": "Pin shell",
      "command": "bash",
      "cwd": "/tmp",
      "env": { "PIN": "1" },
      "color-scheme": "Gruvbox",
      "font-size": 13,
      "scrollback-lines": 1000
    }
  ],
  "bands": [ { "id": "pin-band" } ],
  "panels": [ { "id": "pin-panel", "title": "Pin panel" } ],
  "menu": [ { "label": "Greet", "command": "greet" } ],
  "tab-menu": [ { "label": "Pin", "command": "greet" } ],
  "permissions": ["clipboard-watch"],
  "styles": [
    { "selector": "terminal", "declarations": { "background": "#101010" } }
  ],
  "activation": ["on_startup", "on_startup_finished"]
}"##,
            schema_accepts: true,
            scan_verdict: ScanVerdict::Accepted,
            note: "a manifest inside the vocabulary is schema-valid \
                   and scans with no line at all",
        },
        Fixture {
            name: "warn-and-ignore-key",
            manifest: r##"{ "name": "Warn Fixture", "frobnicate": true }"##,
            schema_accepts: false,
            scan_verdict: ScanVerdict::WarnAndIgnore,
            note: "THE DELIBERATE DIVERGENCE: the scan warns and \
                   continues past what the schema rejects — closed \
                   where the scan warn-and-ignores is the chunk's \
                   rule, the schema flagging the unknown key is the \
                   agent's fastest feedback",
        },
        Fixture {
            name: "row-level-fault",
            manifest: r##"{
  "commands": [ { "id": "greet", "description": "Say hello" } ],
  "settings": [
    { "key": "mode", "type": "enum", "label": "Mode" }
  ],
  "bands": [ { "edge": "top" } ]
}"##,
            schema_accepts: false,
            scan_verdict: ScanVerdict::RowFault,
            note: "the scan faults the rows (the enum-kind row \
                   without its list, the band without its id) and \
                   keeps the plugin; the schema rejects the same \
                   manifest — agree",
        },
        Fixture {
            name: "structural-fault",
            manifest: r##"{ "commands": 42 }"##,
            schema_accepts: false,
            scan_verdict: ScanVerdict::Structural,
            note: "the scan skips the plugin whole (a non-array \
                   commands fails serde's parse); the schema rejects \
                   the same manifest — agree",
        },
    ]
}

#[test]
fn schema_scan_pin_verdicts() {
    let schema = schema_document();

    let fixtures = verdict_fixtures();

    for fixture in fixtures {
        let manifest: Value = serde_json::from_str(fixture.manifest)
            .unwrap_or_else(|err| panic!("fixture {}: {err}", fixture.name));

        // The schema verdict, from the schema's own structure.
        let accepted = schema_accepts(&schema, &manifest);
        assert_eq!(
            accepted, fixture.schema_accepts,
            "fixture {}: the schema verdict drifted — {}",
            fixture.name, fixture.note
        );

        // The scan verdict, from a real scan over a temp dir.
        let root = fixture_root(fixture.name);
        let dir = root.join("fixture");
        std::fs::create_dir_all(&dir).expect("create the fixture plugin dir");
        std::fs::write(
            dir.join(plugins_manifest::MANIFEST_FILE_NAME),
            fixture.manifest,
        )
        .expect("write the fixture manifest");
        let scan = plugins_manifest::scan(&root);
        let verdict = scan_verdict(&scan);
        assert_eq!(
            verdict, fixture.scan_verdict,
            "fixture {}: the scan verdict drifted — {} (logs: {:?})",
            fixture.name, fixture.note, scan.logs
        );

        // The class agreement: a faulting scan is schema-invalid, an
        // accepted scan is schema-valid. The warn row is the one
        // deliberate divergence, named above and asserted as such.
        if verdict == ScanVerdict::WarnAndIgnore {
            assert!(
                !accepted,
                "fixture {}: the divergence row must be schema-invalid — {}",
                fixture.name, fixture.note
            );
        } else {
            assert_eq!(
                accepted,
                verdict == ScanVerdict::Accepted,
                "fixture {}: schema-valid ⇔ the scan accepts — {}",
                fixture.name,
                fixture.note
            );
        }

        // The scan's reach per class: the plugin falls whole on a
        // structural fault and stands beside every other verdict.
        match verdict {
            ScanVerdict::Structural => {
                assert!(
                    scan.plugins.is_empty(),
                    "fixture {}: the structural fault skips the plugin: {:?}",
                    fixture.name,
                    scan.plugins
                );
            }
            ScanVerdict::Accepted => {
                assert!(
                    scan.logs.is_empty(),
                    "fixture {}: accepted means no line at all: {:?}",
                    fixture.name,
                    scan.logs
                );
                let [plugin] = scan.plugins.as_slice() else {
                    panic!("fixture {}: one plugin expected", fixture.name);
                };
                assert!(plugin.has_manifest);
                // The rows landed, and the defaults ride the absent
                // keys the schema leaves optional: edge → free,
                // on_summon → reveal, when → always.
                assert_eq!(plugin.commands.len(), 2, "both commands");
                assert_eq!(plugin.settings.len(), 2, "both settings");
                assert_eq!(plugin.bands.len(), 1, "the band");
                assert_eq!(
                    plugin.bands[0].edge,
                    DeclaredEdge::Free,
                    "absent edge → free"
                );
                assert_eq!(plugin.panels.len(), 1, "the panel");
                assert_eq!(
                    plugin.panels[0].on_summon,
                    SummonAct::Reveal,
                    "absent on_summon → reveal"
                );
                assert_eq!(plugin.menu.len(), 1, "the menu row");
                assert_eq!(
                    plugin.menu[0].condition,
                    MenuWhen::Always,
                    "absent when → always"
                );
                assert_eq!(plugin.tab_menu.len(), 1, "the tab-menu row");
                assert_eq!(
                    plugin.permissions,
                    vec![Permission::ClipboardWatch],
                    "the permission slug"
                );
                assert_eq!(plugin.styles.len(), 1, "the style rule");
                assert_eq!(
                    plugin.activation,
                    Activation::AtStartup,
                    "the strongest token wins"
                );
            }
            ScanVerdict::WarnAndIgnore => {
                let [plugin] = scan.plugins.as_slice() else {
                    panic!("fixture {}: one plugin expected", fixture.name);
                };
                assert!(plugin.has_manifest);
                assert_eq!(
                    plugin.display_name.as_deref(),
                    Some("Warn Fixture"),
                    "the scan continues past what the schema rejects: \
                     the declared keys stand"
                );
            }
            ScanVerdict::RowFault => {
                let [plugin] = scan.plugins.as_slice() else {
                    panic!("fixture {}: one plugin expected", fixture.name);
                };
                assert!(plugin.has_manifest);
                assert!(
                    plugin.bands.is_empty() && plugin.settings.is_empty(),
                    "fixture {}: the faulted rows cost themselves alone",
                    fixture.name
                );
                assert_eq!(
                    plugin.commands.len(),
                    1,
                    "fixture {}: the standing rows stand",
                    fixture.name
                );
            }
        }
    }
}

/// The schema under a real validator, built offline: the schema
/// references nothing outside itself, so the validator never fetches,
/// and a reference that would need the network fails here instead.
fn real_validator() -> jsonschema::Validator {
    jsonschema::options()
        .offline()
        .build(&schema_document())
        .unwrap_or_else(|err| panic!("the schema compiles under a real validator: {err}"))
}

/// The schema is a valid document of the draft it declares, so a
/// keyword misspelled or miswritten (a `pattern` that is not a regex,
/// a `type` that is no type) fails here rather than in an editor.
#[test]
fn schema_pin_the_document_is_valid_under_its_own_draft() {
    assert!(
        jsonschema::draft202012::meta::is_valid(&schema_document()),
        "the schema is a valid 2020-12 document"
    );
}

/// Every example manifest, with its path, in dir order.
fn example_manifests() -> Vec<(PathBuf, Value)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugin-kit/examples");
    let mut manifests: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(&root).expect("read the examples dir") {
        let manifest = entry
            .expect("an entry under the examples dir")
            .path()
            .join("plugin.json");
        if manifest.is_file() {
            manifests.push(manifest);
        }
    }
    manifests.sort();
    assert!(
        manifests.len() > 1,
        "the gallery stands: {} manifests under {}",
        manifests.len(),
        root.display()
    );
    manifests
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
            let manifest = serde_json::from_str(&text)
                .unwrap_or_else(|err| panic!("{} parses: {err}", path.display()));
            (path, manifest)
        })
        .collect()
}

/// Every example manifest validates: the gallery is the few-shot
/// material an agent copies, so a copied `plugin.json` must satisfy
/// the schema the kit ships.
#[test]
fn schema_pin_every_example_manifest_validates() {
    let validator = real_validator();
    for (path, manifest) in example_manifests() {
        let errors: Vec<String> = validator
            .iter_errors(&manifest)
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{}: {errors:#?}", path.display());
    }
}

/// Every example manifest names the kit's schema, by its raw URL on
/// `main`: a copied example brings its editor diagnostics along, with
/// no setup.
#[test]
fn schema_pin_every_example_manifest_names_the_schema() {
    for (path, manifest) in example_manifests() {
        assert_eq!(
            manifest["$schema"],
            json!(
                "https://raw.githubusercontent.com/l1br3-io/dropterm/main/plugin-kit/plugin.schema.json"
            ),
            "{}: the manifest names the kit's schema",
            path.display()
        );
    }
}

/// Each tightened rule rejects what the parser refuses: the slug rule
/// on every id (the charset, and the length), a blank title or menu
/// label, a negative size, the shell's own band id, and a default that
/// does not match its row's kind.
#[test]
fn schema_pin_the_tightened_rules_reject_what_the_parser_refuses() {
    let validator = real_validator();
    let past_the_cap = "a".repeat(65);
    let negatives = [
        (
            "an id outside the slug charset",
            json!({ "commands": [ { "id": "Bad_Id", "description": "d" } ] }),
        ),
        (
            "an id past the length cap",
            json!({ "commands": [ { "id": past_the_cap, "description": "d" } ] }),
        ),
        (
            "a blank panel title",
            json!({ "panels": [ { "id": "p", "title": "  " } ] }),
        ),
        (
            "a blank menu label",
            json!({
                "commands": [ { "id": "go", "description": "d" } ],
                "menu": [ { "label": "", "command": "go" } ]
            }),
        ),
        (
            "a negative font size",
            json!({ "profiles": [ { "id": "p", "name": "P", "command": "sh", "font-size": -1 } ] }),
        ),
        (
            "a negative scrollback",
            json!({ "profiles": [ { "id": "p", "name": "P", "command": "sh", "scrollback-lines": -1 } ] }),
        ),
        (
            "the shell's own band id",
            json!({ "bands": [ { "id": "tab-strip" } ] }),
        ),
        (
            "a default that misses its kind",
            json!({ "settings": [
                { "key": "loud", "type": "boolean", "label": "Loud", "default": "yes" }
            ] }),
        ),
    ];
    for (what, manifest) in negatives {
        assert!(
            !validator.is_valid(&manifest),
            "the schema rejects {what}: {manifest}"
        );
    }
}

/// The four verdict fixtures keep their verdicts under the real
/// validator: the structural checker and the validator agree on every
/// class, the warn fixture's deliberate divergence included.
#[test]
fn schema_pin_the_verdict_fixtures_keep_their_verdicts_under_the_real_validator() {
    let validator = real_validator();
    for fixture in verdict_fixtures() {
        let manifest: Value = serde_json::from_str(fixture.manifest)
            .unwrap_or_else(|err| panic!("fixture {}: {err}", fixture.name));
        assert_eq!(
            validator.is_valid(&manifest),
            fixture.schema_accepts,
            "fixture {}: the real validator's verdict — {}",
            fixture.name,
            fixture.note
        );
    }
}
