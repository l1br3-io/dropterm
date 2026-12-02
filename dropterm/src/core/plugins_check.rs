// SPDX-License-Identifier: GPL-3.0-only

//! The offline plugin check (plugin-verbs chunk): one core function
//! over a directory — the manifest scan, a byte-compile of every
//! standing plugin's script, and the vocabulary lint — classified
//! into a structured verdict the `dropterm plugin validate` verb and
//! the tests both call. Never boots, never forwards, never executes a
//! plugin: the compile rides mlua's documented load-only path
//! (`Chunk::into_function` — "simply compiles the chunk without
//! actually executing it"), the interpreter is `Lua::new`'s
//! safe-stdlib state, and the loaded function is dropped uncalled.
//!
//! The classification contract (the chunk's): a **fault** is a plugin
//! skipped or a script that does not compile; a **warning** is unknown
//! keys or row-level faults the scan skips; an **advisory note** is
//! advisory-name usage, legal and dropping nothing. Only a fault
//! changes the exit code — exit 0 means every dir scans as a plugin
//! and every script byte-compiles, exit 1 means any fault. An author's
//! bar is exit 0 with `0 warning(s)`: the advisory notes are counted
//! apart, so one summary line states the bar.
//!
//! The input is either a plugins root (the scan walks it one level,
//! the `examples/` shape) or a single plugin dir carrying
//! `plugin.json`/`plugin.lua` itself — detected by content: the
//! single-dir check scans the dir's parent and keeps the subject's
//! own lines and plugin alone, so the verdict is the subject's, not
//! its siblings'.

use std::path::Path;

use mlua::Lua;

use crate::core::plugins_manifest::{self, PluginScan, SCRIPT_FILE_NAME};
use crate::core::plugins_vocabulary::{self, VocabGroup, VocabPin};

// The reference renderer's `write!` target is a `String`: infallible.
use std::fmt::Write as _;

/// How severe one finding is: the three classes the verb prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingClass {
    /// A plugin skipped, or a script that does not compile: exit 1.
    Fault,
    /// Unknown keys and row-level faults the scan skips: printed,
    /// never fatal.
    Warning,
    /// An advisory vocabulary word used: legal, nothing dropped.
    /// Counted apart from the warnings so `0 warning(s)` is the bar.
    Advisory,
}

impl FindingClass {
    /// The verb's `[...]` line prefix for the class.
    pub fn label(self) -> &'static str {
        match self {
            Self::Fault => "fault",
            Self::Warning => "warning",
            Self::Advisory => "advisory",
        }
    }
}

/// One classified finding. A scan-derived finding's message is that
/// scan log's body verbatim, never reworded; the compile and lint
/// findings speak the same `{id}: …` house shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub class: FindingClass,
    pub message: String,
}

/// One check's verdict: the classified findings, the scan's verbatim
/// log bodies, and how many plugins the scan stood up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginVerdict {
    pub findings: Vec<Finding>,
    /// The scan's log bodies verbatim, in emission order — every
    /// line, finding or not (the eager-mode nudge rides here alone).
    pub logs: Vec<String>,
    pub plugins: usize,
}

impl PluginVerdict {
    /// The exit-code contract: 0 until a fault appears, then 1.
    /// Warnings never change it.
    pub fn exit_code(&self) -> i32 {
        i32::from(self.findings.iter().any(|f| f.class == FindingClass::Fault))
    }

    /// How many faults the verdict carries.
    pub fn fault_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.class == FindingClass::Fault)
            .count()
    }

    /// How many warnings the verdict carries.
    pub fn warning_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.class == FindingClass::Warning)
            .count()
    }

    /// How many advisory notes the verdict carries.
    pub fn advisory_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.class == FindingClass::Advisory)
            .count()
    }
}

/// The check: scan `dir`, byte-compile every standing plugin's
/// script, lint advisory vocabulary usage. A dir carrying
/// `plugin.json` or `plugin.lua` itself is checked as one plugin.
pub fn check(dir: &Path) -> PluginVerdict {
    let self_manifest = dir.join(plugins_manifest::MANIFEST_FILE_NAME).is_file();
    let self_script = dir.join(SCRIPT_FILE_NAME).is_file();
    if self_manifest || self_script {
        check_single_plugin_dir(dir)
    } else {
        verdict_from_scan(plugins_manifest::scan(dir), dir)
    }
}

/// The single-plugin-dir shape: scan the subject's parent and keep
/// the subject's own lines and plugin alone, so the verdict is the
/// subject's, not its siblings'. Scan log bodies are house-shaped
/// (`{id}: …`, `skipped {id}: …`), so the subject's lines are the
/// ones carrying its exact prefix.
fn check_single_plugin_dir(subject: &Path) -> PluginVerdict {
    let Some(name) = subject.file_name().and_then(std::ffi::OsStr::to_str) else {
        return PluginVerdict {
            findings: vec![Finding {
                class: FindingClass::Fault,
                message: format!(
                    "cannot check {}: the dir name is not a plugin id (non-UTF-8)",
                    subject.display()
                ),
            }],
            logs: Vec::new(),
            plugins: 0,
        };
    };
    // A relative single-dir subject ("myplugin") has an empty parent:
    // the cwd is the scan root there, as "./myplugin" would name it.
    let parent = subject.parent().filter(|p| !p.as_os_str().is_empty());
    let parent = parent.unwrap_or_else(|| Path::new("."));
    let scan = plugins_manifest::scan(parent);
    let subject_prefix = format!("{name}: ");
    let subject_skip = format!("skipped {name}: ");
    let filtered = PluginScan {
        plugins: scan
            .plugins
            .into_iter()
            .filter(|plugin| plugin.id == name)
            .collect(),
        logs: scan
            .logs
            .into_iter()
            .filter(|line| line.starts_with(&subject_prefix) || line.starts_with(&subject_skip))
            .collect(),
    };
    // The compile pass resolves `id/plugin.lua` under the root it is
    // handed, so the parent is the root here too — the subject's own
    // script is `subject/plugin.lua`, exactly `parent/lonely/…`.
    verdict_from_scan(filtered, parent)
}

/// The scan log body's class, from the house shapes the scan emits
/// and the schema pin already classifies: `skipped …` and
/// `cannot read …` are faults (a plugin skipped; the exit contract's
/// "every dir scans as a plugin"), `…; skipping the …` a row-level
/// fault the plugin survives, `ignoring …` an unknown key or entry —
/// both warnings. Every other body (the eager-mode nudge) carries no
/// finding and rides `logs` verbatim alone.
fn classify_log(line: &str) -> Option<FindingClass> {
    if line.contains("skipped") || line.contains("cannot read") {
        Some(FindingClass::Fault)
    } else if line.contains("; skipping the ") || line.contains("ignoring") {
        Some(FindingClass::Warning)
    } else {
        None
    }
}

/// The compile-and-lint pass over one scanned plugin: read the
/// script as raw bytes, hand it to `Lua::load(...).into_function()`
/// (compile only — the function is dropped uncalled), then lint the
/// text for advisory vocabulary usage. A plugin without a script
/// (the `ssh-profiles` shape) compiles and lints nothing.
fn script_findings(lua: &Lua, root: &Path, plugin_id: &str, has_script: bool) -> Vec<Finding> {
    if !has_script {
        return Vec::new();
    }
    let script = root.join(plugin_id).join(SCRIPT_FILE_NAME);
    let bytes = match std::fs::read(&script) {
        Ok(bytes) => bytes,
        Err(err) => {
            return vec![Finding {
                class: FindingClass::Fault,
                message: format!("{plugin_id}: {SCRIPT_FILE_NAME} unreadable: {err}"),
            }];
        }
    };
    let mut findings = Vec::new();
    // Compile only: `into_function` loads the chunk without running
    // it (mlua's documented load-only path); the function is dropped
    // uncalled, so no plugin code ever executes here.
    match lua
        .load(&bytes)
        .set_name(plugin_id.to_owned())
        .into_function()
    {
        Ok(_loaded) => {}
        Err(err) => findings.push(Finding {
            class: FindingClass::Fault,
            message: format!("{plugin_id}: {SCRIPT_FILE_NAME} does not compile: {err}"),
        }),
    }
    findings.extend(lint_script(plugin_id, &String::from_utf8_lossy(&bytes)));
    findings
}

/// The vocabulary lint (decision 9): the table's advisory rows are
/// noted, never faulted. It reads each plugin's script text and notes
/// once per advisory row used whole-word — the advisory rows are the
/// runtime container words, whose legal set is open, so usage is a
/// note and the word stands. `on(<event>)` arguments are never
/// findings: the lint searches advisory names alone, and custom event
/// names are legal.
fn lint_script(plugin_id: &str, script: &str) -> Vec<Finding> {
    plugins_vocabulary::rows()
        .iter()
        .filter(|row| matches!(row.pin, VocabPin::Advisory { .. }))
        .filter(|row| whole_word_used(script, row.name))
        .map(|row| Finding {
            class: FindingClass::Advisory,
            message: format!(
                "{plugin_id}: advisory vocabulary word '{}' used in \
                 {SCRIPT_FILE_NAME} - advisory names are noted, never fail; \
                 the word is legal",
                row.name
            ),
        })
        .collect()
}

/// Whether `name` appears in `text` as a whole word: no identifier
/// character (letter, digit, underscore) touches either side, so
/// `chips` inside `tab_chips` is not a hit. The vocabulary's names
/// are ASCII, so byte offsets stay on char boundaries.
fn whole_word_used(text: &str, name: &str) -> bool {
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(name) {
        let start = from + at;
        let end = start + name.len();
        let before_free = start == 0 || !ident(bytes[start - 1]);
        let after_free = end == bytes.len() || !ident(bytes[end]);
        if before_free && after_free {
            return true;
        }
        from = start + name.len().max(1);
    }
    false
}

/// Build the verdict from a scan over `root`: classify the scan's own
/// lines, then compile and lint each standing plugin's script.
fn verdict_from_scan(scan: PluginScan, root: &Path) -> PluginVerdict {
    let mut findings: Vec<Finding> = Vec::new();
    for line in &scan.logs {
        if let Some(class) = classify_log(line) {
            findings.push(Finding {
                class,
                message: line.clone(),
            });
        }
    }
    let lua = Lua::new();
    for plugin in &scan.plugins {
        findings.extend(script_findings(&lua, root, &plugin.id, plugin.has_script));
    }
    PluginVerdict {
        findings,
        logs: scan.logs,
        plugins: scan.plugins.len(),
    }
}

/// The `plugin docs` verb's payload: the vocabulary reference —
/// every group of the table in declaration order, every row named,
/// pinned and advisory marked, advisory rows carrying their why and
/// every row carrying its note. Rendered from the table alone;
/// nothing here invents a name.
pub fn vocabulary_reference() -> String {
    let groups = [
        (VocabGroup::ManifestKey, "manifest keys"),
        (VocabGroup::CommandKey, "command keys"),
        (VocabGroup::SettingRowKey, "setting-row keys"),
        (VocabGroup::SettingKind, "setting kinds"),
        (VocabGroup::ProfileKey, "profile keys"),
        (VocabGroup::BandKey, "band keys"),
        (VocabGroup::EdgeWord, "edge words"),
        (VocabGroup::PanelKey, "panel keys"),
        (VocabGroup::SummonWord, "summon words"),
        (VocabGroup::MenuRowKey, "menu-row keys"),
        (VocabGroup::WhenWord, "when words"),
        (VocabGroup::PermissionSlug, "permission slugs"),
        (VocabGroup::ActivationToken, "activation tokens"),
        (VocabGroup::StyleRuleKey, "style-rule keys"),
        (VocabGroup::TerminalEvent, "terminal events"),
        (VocabGroup::BusEvent, "other bus events"),
        (VocabGroup::ModuleName, "module names"),
        (VocabGroup::NestedCall, "nested calls"),
        (VocabGroup::ContainerWord, "container words"),
        (VocabGroup::IdGrammar, "id grammar"),
    ];
    let mut out = String::from(
        "dropterm plugin vocabulary — the contract's closed names\n\
         docs/docs/plugins.md is the contract; advisory names are noted, never fail\n",
    );
    for (group, title) in groups {
        let count = plugins_vocabulary::rows_in(group).count();
        writeln!(out, "\n{title} ({count}):").expect("write to a String never fails");
        for row in plugins_vocabulary::rows_in(group) {
            match row.pin {
                VocabPin::Pinned { .. } => {
                    write!(out, "  {} — pinned", row.name).expect("write to a String never fails");
                }
                VocabPin::Advisory { reason } => {
                    write!(out, "  {} — advisory: {reason}", row.name)
                        .expect("write to a String never fails");
                }
            }
            if let Some(note) = row.note {
                write!(out, " — {note}").expect("write to a String never fails");
            }
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// One tmpdir root per case, keyed by the test's name and pid —
    /// the sibling pins' fixture-root shape (the house rule: a
    /// tmpdir per case, no shared state between tests).
    fn fixture_root(test: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "dropterm-plugins-check-{test}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create the fixture root");
        root
    }

    /// One plugin dir under `root`: an optional manifest, an optional
    /// script.
    fn write_plugin(
        root: &Path,
        id: &str,
        manifest: Option<&str>,
        script: Option<&str>,
    ) -> PathBuf {
        let dir = root.join(id);
        fs::create_dir_all(&dir).expect("create the plugin dir");
        if let Some(manifest) = manifest {
            fs::write(dir.join(plugins_manifest::MANIFEST_FILE_NAME), manifest)
                .expect("write the manifest");
        }
        if let Some(script) = script {
            fs::write(dir.join(SCRIPT_FILE_NAME), script).expect("write the script");
        }
        dir
    }

    const CLEAN_MANIFEST: &str = r#"{ "name": "Check Fixture", "commands": [
        { "id": "greet", "description": "Say hello" }
    ] }"#;

    // ── the compile-only pin (the chunk's Task 1 criterion, loud
    // not asserted) ──

    /// A script whose top level calls `os.exit(7)` compiles green:
    /// the compile never runs the chunk. The proof is loud, not
    /// asserted — `into_function` only loads, and if any load path
    /// ever executed the chunk, the test process would die mid-run
    /// with exit 7 and fail the suite visibly.
    #[test]
    fn plugins_check_a_top_level_os_exit_compiles_green_and_never_executes() {
        let root = fixture_root("os-exit");
        write_plugin(&root, "boom", Some(CLEAN_MANIFEST), Some("os.exit(7)\n"));
        let verdict = check(&root);
        assert_eq!(
            verdict.fault_count(),
            0,
            "the compile-only check stays green: {:?}",
            verdict.findings
        );
        assert_eq!(verdict.exit_code(), 0);
        assert_eq!(verdict.plugins, 1, "the plugin stands");
    }

    // ── the classification contract ──

    /// A manifest serde cannot parse skips the plugin whole: fault,
    /// exit 1, the scan's line verbatim.
    #[test]
    fn plugins_check_a_structural_skip_is_a_fault() {
        let root = fixture_root("structural");
        write_plugin(&root, "broken", Some(r#"{ "commands": 42 }"#), None);
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 1, "{:?}", verdict.findings);
        assert_eq!(
            verdict.logs.len(),
            1,
            "the scan's one body passes through: {:?}",
            verdict.logs
        );
        assert!(
            verdict.logs[0].starts_with("skipped broken: plugin.json: "),
            "the structural skip's house shape: {:?}",
            verdict.logs[0]
        );
        assert_eq!(
            verdict.findings[0].message, verdict.logs[0],
            "the finding is the scan's body verbatim, never reworded"
        );
        assert_eq!(verdict.findings[0].class, FindingClass::Fault);
        assert_eq!(verdict.plugins, 0, "the plugin fell whole");
    }

    /// A row-level fault costs its row, not the plugin: warning. An
    /// unknown key warn-and-ignores: warning. Both keep exit 0.
    #[test]
    fn plugins_check_row_faults_and_unknown_keys_are_warnings() {
        let root = fixture_root("warnings");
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
            None,
        );
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
        assert_eq!(verdict.plugins, 1, "the plugin stands");
        assert_eq!(verdict.warning_count(), 2, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 0, "{:?}", verdict.findings);
        assert!(
            verdict
                .findings
                .iter()
                .all(|f| f.message.contains("wobbly: ")),
            "every finding names its plugin: {:?}",
            verdict.findings
        );
        assert!(
            verdict
                .logs
                .iter()
                .any(|l| l == "wobbly: ignoring unknown manifest key 'frobnicate'"),
            "the unknown-key body passes through verbatim: {:?}",
            verdict.logs
        );
    }

    /// The eager-mode nudge is neither fault nor warning: it rides
    /// the verbatim log bodies alone.
    #[test]
    fn plugins_check_the_eager_nudge_carries_no_finding() {
        let root = fixture_root("nudge");
        write_plugin(&root, "bare", None, Some("return 1\n"));
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
        assert_eq!(verdict.findings, Vec::new(), "{:?}", verdict.findings);
        assert_eq!(
            verdict.logs,
            vec![
                "bare: no plugin.json manifest; loading eager (see docs/docs/plugins.md)"
                    .to_owned()
            ],
            "the nudge passes through verbatim"
        );
        assert_eq!(verdict.plugins, 1);
    }

    // ── the compile pass ──

    /// A script that does not byte-compile is a fault naming the
    /// plugin and its file, with mlua's syntax diagnosis.
    #[test]
    fn plugins_check_a_script_that_does_not_compile_is_a_fault() {
        let root = fixture_root("broken-lua");
        write_plugin(
            &root,
            "halves",
            Some(CLEAN_MANIFEST),
            Some("local ok = function( end\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 1, "{:?}", verdict.findings);
        let finding = &verdict.findings[0];
        assert_eq!(finding.class, FindingClass::Fault);
        assert!(
            finding
                .message
                .starts_with("halves: plugin.lua does not compile: "),
            "the fault names the plugin and its file: {:?}",
            finding.message
        );
        assert_eq!(verdict.plugins, 1, "the scan stood the plugin up");
    }

    /// An unreadable script is a fault in the same house shape.
    #[test]
    fn plugins_check_an_unreadable_script_is_a_fault() {
        let root = fixture_root("unreadable");
        let dir = write_plugin(&root, "locked", Some(CLEAN_MANIFEST), Some("return 1\n"));
        let script = dir.join(SCRIPT_FILE_NAME);
        let mut perms = fs::metadata(&script)
            .expect("stat the script")
            .permissions();
        perms.set_readonly(true);
        fs::set_permissions(&script, perms).expect("lock the script");
        // Write access is not enough to read; drop the write bit the
        // helper left off and strip read for the check alone.
        fs::set_permissions(&script, fs::Permissions::from_mode(0o200))
            .expect("strip the read bit");
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 1, "{:?}", verdict.findings);
        assert_eq!(
            verdict.findings[0].message,
            "locked: plugin.lua unreadable: Permission denied (os error 13)".to_owned(),
            "{:?}",
            verdict.findings
        );
    }

    // ── the manifest-only shape ──

    /// A manifest-only plugin (the `ssh-profiles` shape) validates
    /// green: nothing to compile, nothing to lint.
    #[test]
    fn plugins_check_a_manifest_only_plugin_validates_green() {
        let root = fixture_root("manifest-only");
        write_plugin(&root, "ssh-profiles", Some(CLEAN_MANIFEST), None);
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
        assert_eq!(verdict.findings, Vec::new());
        assert_eq!(verdict.plugins, 1);
        assert!(verdict.logs.is_empty(), "{:?}", verdict.logs);
    }

    // ── the single-plugin-dir detection ──

    /// A dir carrying `plugin.json` itself is the subject: the
    /// verdict is its alone, never its siblings' — a faulting
    /// neighbour stays out of both the findings and the exit code.
    #[test]
    fn plugins_check_a_single_plugin_dir_is_detected_by_content() {
        let root = fixture_root("single-dir");
        let subject = write_plugin(&root, "lonely", Some(CLEAN_MANIFEST), Some("return 1\n"));
        write_plugin(&root, "neighbour", Some(r#"{ "commands": 42 }"#), None);

        let as_root = check(&root);
        assert_eq!(as_root.exit_code(), 1, "the sibling faults the root");
        assert_eq!(as_root.plugins, 1, "only lonely stands");

        let as_subject = check(&subject);
        assert_eq!(
            as_subject.exit_code(),
            0,
            "the subject's own verdict is green: {:?}",
            as_subject.findings
        );
        assert_eq!(as_subject.plugins, 1);
        assert!(
            as_subject
                .findings
                .iter()
                .all(|f| !f.message.contains("neighbour")),
            "the sibling stays out: {:?}",
            as_subject.findings
        );
        assert!(
            as_subject.logs.iter().all(|l| !l.contains("neighbour")),
            "the sibling's lines stay out: {:?}",
            as_subject.logs
        );
    }

    /// The subject's own fault still faults the single-dir verdict.
    #[test]
    fn plugins_check_a_single_plugin_dir_carries_its_own_faults() {
        let root = fixture_root("single-dir-fault");
        let subject = write_plugin(&root, "cracked", Some(r#"{ "commands": 42 }"#), None);
        write_plugin(&root, "sound", Some(CLEAN_MANIFEST), Some("return 1\n"));
        let verdict = check(&subject);
        assert_eq!(verdict.exit_code(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 1);
        assert!(
            verdict.findings[0].message.contains("cracked"),
            "{:?}",
            verdict.findings
        );
    }

    // ── the vocabulary lint (decision 9: advisory notes, never
    // faults; on(<event>) is never flagged) ──

    /// Advisory usage is the advisory class and names the row: the
    /// note carries the plugin id, the word, and its file, is the
    /// verdict's only finding, and counts as no warning.
    #[test]
    fn plugins_check_lint_advisory_usage_is_advisory_and_names_the_row() {
        let root = fixture_root("lint-advisory");
        write_plugin(
            &root,
            "railed",
            Some(CLEAN_MANIFEST),
            Some("dropterm.panel_view({ id = 'rail', container = 'right-rail' })\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.advisory_count(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.warning_count(), 0, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 0, "{:?}", verdict.findings);
        let finding = &verdict.findings[0];
        assert_eq!(finding.class, FindingClass::Advisory);
        assert_eq!(
            finding.message,
            "railed: advisory vocabulary word 'right-rail' used in plugin.lua - \
             advisory names are noted, never fail; the word is legal"
        );
    }

    /// A plugin using only advisory names, all three container words,
    /// exits 0 with one advisory note per word and no warning.
    #[test]
    fn plugins_check_lint_a_plugin_using_only_advisory_names_exits_zero() {
        let root = fixture_root("lint-advisory-only");
        write_plugin(
            &root,
            "railed",
            Some(CLEAN_MANIFEST),
            Some(
                "dropterm.panel_view({ id = 'l', container = 'left-rail' })\n\
                 dropterm.panel_view({ id = 'r', container = 'right-rail' })\n\
                 dropterm.panel_view({ id = 'c', container = 'chips' })\n",
            ),
        );
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 0);
        assert_eq!(
            verdict.warning_count(),
            0,
            "an advisory note is no warning: {:?}",
            verdict.findings
        );
        assert_eq!(
            verdict.advisory_count(),
            3,
            "one note per advisory row used: {:?}",
            verdict.findings
        );
    }

    /// A custom event name in `on(...)` is never flagged: custom
    /// event names are legal, and no finding may name the argument.
    #[test]
    fn plugins_check_lint_a_custom_event_name_is_never_flagged() {
        let root = fixture_root("lint-custom-event");
        write_plugin(
            &root,
            "listener",
            Some(CLEAN_MANIFEST),
            Some("dropterm.on('my-custom-event', function(ctx) return nil end)\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
        assert_eq!(
            verdict.findings,
            Vec::new(),
            "nothing flags the custom event: {:?}",
            verdict.findings
        );
    }

    /// A pinned name the scan already faults stays a scan finding
    /// exactly once — the lint adds no second report for it.
    #[test]
    fn plugins_check_lint_scan_faulted_names_are_not_double_reported() {
        let root = fixture_root("lint-no-double-report");
        write_plugin(
            &root,
            "reserved",
            Some(r#"{ "bands": [ { "id": "tab-strip", "edge": "top" } ] }"#),
            Some("return 1\n"),
        );
        let verdict = check(&root);
        let mentioned = verdict
            .findings
            .iter()
            .filter(|f| f.message.contains("tab-strip"))
            .count();
        assert_eq!(
            mentioned, 1,
            "the scan's row fault stands alone: {:?}",
            verdict.findings
        );
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 0);
    }

    /// Whole-word matching: `chips` inside the `tab_chips` module
    /// name is not advisory usage — identifier characters bound the
    /// word on both sides.
    #[test]
    fn plugins_check_lint_whole_word_matching_respects_identifiers() {
        let root = fixture_root("lint-whole-word");
        write_plugin(
            &root,
            "chipster",
            Some(CLEAN_MANIFEST),
            Some("local t = dropterm.tab_chips\nlocal u = tab_chips\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.exit_code(), 0, "{:?}", verdict.findings);
        assert_eq!(
            verdict.findings,
            Vec::new(),
            "an identifier-bound word is not usage: {:?}",
            verdict.findings
        );
    }
}
