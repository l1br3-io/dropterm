// SPDX-License-Identifier: GPL-3.0-only

//! The check-function pins (plugin-verbs chunk Task 3): the
//! exit-code contract, the finding classes over a real-shaped
//! corpus, the single-dir detection, and the docs verb's vocabulary
//! reference, all held to the core functions the verbs call. Paths
//! from `CARGO_MANIFEST_DIR`, the lib through `dropterm::core` — the
//! house shape of the sibling pins.
//!
//! The exit-code contract as pinned here: exit 0 means every dir
//! scans as a plugin and every script byte-compiles, warnings
//! allowed; exit 1 means any fault — a plugin skipped or a script
//! that does not compile. Warnings never change the code.

use std::fs;
use std::path::{Path, PathBuf};

use dropterm::core::plugins_check::{self, FindingClass};
use dropterm::core::plugins_vocabulary::{self, VocabGroup, VocabPin};

/// One tmpdir root per case, keyed by the test's name and pid (the
/// sibling pins' fixture-root shape).
fn fixture_root(test: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "dropterm-plugins-check-pins-{test}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create the fixture root");
    root
}

/// One plugin dir under `root`: an optional manifest, an optional
/// script.
fn write_plugin(root: &Path, id: &str, manifest: Option<&str>, script: Option<&str>) -> PathBuf {
    let dir = root.join(id);
    fs::create_dir_all(&dir).expect("create the plugin dir");
    if let Some(manifest) = manifest {
        fs::write(dir.join("plugin.json"), manifest).expect("write the manifest");
    }
    if let Some(script) = script {
        fs::write(dir.join("plugin.lua"), script).expect("write the script");
    }
    dir
}

const CLEAN_MANIFEST: &str = r#"{ "name": "Pins Fixture", "commands": [
    { "id": "greet", "description": "Say hello" }
] }"#;

/// The corpus shape the verbs run over: a clean plugins root checks
/// green — every dir a plugin, every script byte-compiled, zero
/// findings, every declared command registered — and the faulted twin
/// of the same corpus checks red.
#[test]
fn plugins_check_pin_the_exit_code_contract_over_a_corpus() {
    let clean = fixture_root("clean-corpus");
    write_plugin(
        &clean,
        "greeter",
        Some(CLEAN_MANIFEST),
        Some(concat!(
            "dropterm.command('greet', 'Say hello', function() end)\n",
            "dropterm.on('bell', function(ctx) return nil end)\n",
        )),
    );
    write_plugin(&clean, "ssh-profiles", Some(CLEAN_MANIFEST), None);
    let verdict = plugins_check::check(&clean);
    assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
    assert_eq!(
        verdict.findings,
        Vec::new(),
        "zero findings on a clean corpus: {:?}",
        verdict.findings
    );
    assert_eq!(verdict.plugins, 2);

    let faulted = fixture_root("faulted-corpus");
    write_plugin(&faulted, "broken", Some(r#"{ "commands": 42 }"#), None);
    write_plugin(
        &faulted,
        "halves",
        Some(CLEAN_MANIFEST),
        Some("local ok = function( end\n"),
    );
    write_plugin(
        &faulted,
        "sound",
        Some(CLEAN_MANIFEST),
        Some("dropterm.command('greet', 'Say hello', function() end)\n"),
    );
    let verdict = plugins_check::check(&faulted);
    assert_eq!(verdict.exit_code(), 1, "{:?}", verdict.findings);
    assert_eq!(
        verdict.fault_count(),
        2,
        "one fault per faulted plugin, the sound one clean: {:?}",
        verdict.findings
    );
    assert!(
        verdict
            .findings
            .iter()
            .all(|f| f.class == FindingClass::Fault),
        "the faulted corpus carries faults only: {:?}",
        verdict.findings
    );
    assert_eq!(
        verdict.plugins, 2,
        "both manifests parsed (halves stands; its script faults at the check level)",
    );
}

/// Warnings never change the exit code: a corpus whose only findings
/// are a row fault and an unknown key checks 0 — an agent's green
/// means "it will load and run".
#[test]
fn plugins_check_pin_warnings_never_change_the_exit_code() {
    let root = fixture_root("warning-corpus");
    write_plugin(
        &root,
        "wobbly",
        Some(
            r#"{
                "name": "Wobbly",
                "frobnicate": true,
                "bands": [ { "edge": "top" } ]
            }"#,
        ),
        Some("return 1\n"),
    );
    let verdict = plugins_check::check(&root);
    assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
    assert_eq!(
        verdict.warning_count(),
        2,
        "the unknown key and the row fault: {:?}",
        verdict.findings
    );
    assert_eq!(verdict.fault_count(), 0);
    assert_eq!(verdict.plugins, 1);
}

/// A single plugin dir checks as the subject alone: a faulting
/// sibling never enters its verdict, and the subject's own fault
/// never hides.
#[test]
fn plugins_check_pin_a_single_plugin_dir_checks_as_itself() {
    let root = fixture_root("single-dir-pin");
    let subject = write_plugin(&root, "lonely", Some(CLEAN_MANIFEST), Some("return 1\n"));
    write_plugin(&root, "neighbour", Some(r#"{ "commands": 42 }"#), None);
    let verdict = plugins_check::check(&subject);
    assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
    assert_eq!(verdict.plugins, 1);
    assert!(
        verdict
            .logs
            .iter()
            .chain(verdict.findings.iter().map(|f| &f.message))
            .all(|line| !line.contains("neighbour")),
        "the sibling stays out: {:?} {:?}",
        verdict.logs,
        verdict.findings
    );
}

/// The docs verb's payload prints every vocabulary group, every row
/// name, and the pin mark on each — pinned and advisory marked, the
/// advisory rows with their why. Enumerated from the table itself, so
/// a row or group added there without the reference following fails
/// this pin.
#[test]
fn plugins_check_pin_the_reference_carries_every_row_marked() {
    let reference = plugins_check::vocabulary_reference();

    for group in [
        VocabGroup::ManifestKey,
        VocabGroup::CommandKey,
        VocabGroup::SettingRowKey,
        VocabGroup::SettingKind,
        VocabGroup::ProfileKey,
        VocabGroup::BandKey,
        VocabGroup::EdgeWord,
        VocabGroup::PanelKey,
        VocabGroup::SummonWord,
        VocabGroup::MenuRowKey,
        VocabGroup::WhenWord,
        VocabGroup::TabMenuRowKey,
        VocabGroup::PermissionSlug,
        VocabGroup::ActivationToken,
        VocabGroup::StyleRuleKey,
        VocabGroup::TerminalEvent,
        VocabGroup::BusEvent,
        VocabGroup::ModuleName,
        VocabGroup::NestedCall,
        VocabGroup::ContainerWord,
        VocabGroup::IdGrammar,
    ] {
        assert!(
            reference.contains(vocabulary_reference::group_title(group)),
            "the reference names the {group:?} group"
        );
        for row in plugins_vocabulary::rows_in(group) {
            // Row names repeat across groups (`id`, `chips`, `state`
            // …), so the row's line is found by its indented start,
            // never by containment alone.
            let line_prefix = format!("  {}", row.name);
            let line = reference
                .lines()
                .find(|line| line.starts_with(&line_prefix))
                .unwrap_or_else(|| panic!("the reference carries `{}` ({group:?})", row.name));
            match row.pin {
                VocabPin::Pinned { .. } => {
                    assert!(
                        line.contains("pinned"),
                        "`{}` is marked pinned: {line}",
                        row.name
                    );
                }
                VocabPin::Advisory { reason } => {
                    assert!(
                        line.contains("advisory") && line.contains(reason),
                        "`{}` is marked advisory with its why: {line}",
                        row.name
                    );
                }
            }
        }
    }
}

/// The reference's group titles, kept beside the renderer so the pin
/// above can name them without hardcoding the strings twice — one
/// module owns the words.
mod vocabulary_reference {
    use dropterm::core::plugins_vocabulary::VocabGroup;

    pub fn group_title(group: VocabGroup) -> &'static str {
        match group {
            VocabGroup::ManifestKey => "manifest keys",
            VocabGroup::CommandKey => "command keys",
            VocabGroup::SettingRowKey => "setting-row keys",
            VocabGroup::SettingKind => "setting kinds",
            VocabGroup::ProfileKey => "profile keys",
            VocabGroup::BandKey => "band keys",
            VocabGroup::EdgeWord => "edge words",
            VocabGroup::PanelKey => "panel keys",
            VocabGroup::SummonWord => "summon words",
            VocabGroup::MenuRowKey => "menu-row keys",
            VocabGroup::WhenWord => "when words",
            VocabGroup::TabMenuRowKey => "tab-menu-row keys",
            VocabGroup::PermissionSlug => "permission slugs",
            VocabGroup::ActivationToken => "activation tokens",
            VocabGroup::StyleRuleKey => "style-rule keys",
            VocabGroup::TerminalEvent => "terminal events",
            VocabGroup::BusEvent => "other bus events",
            VocabGroup::ModuleName => "module names",
            VocabGroup::NestedCall => "nested calls",
            VocabGroup::ContainerWord => "container words",
            VocabGroup::IdGrammar => "id grammar",
        }
    }
}
