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
//! its vocabulary group. The activation enum holds the two literal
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

use std::path::Path;

use dropterm::core::plugins_vocabulary::{self, VocabGroup, VocabPin};
use serde_json::Value;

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
    // schema's top-level properties, both directions.
    assert_set_equal(
        group_names(VocabGroup::ManifestKey),
        property_names(&schema, &[]),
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
}
