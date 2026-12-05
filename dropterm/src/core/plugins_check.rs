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
//! keys, row-level faults the scan skips, or a script name the runtime
//! does not install; an **advisory note** is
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

use crate::core::plugins_manifest::{
    self, Activation, PluginScan, SCRIPT_FILE_NAME, ScannedPlugin,
};
use crate::core::plugins_vocabulary::{self, VocabGroup, VocabPin};

// The reference renderer's `write!` target is a `String`: infallible.
use std::fmt::Write as _;

/// How severe one finding is: the three classes the verb prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingClass {
    /// A plugin skipped, or a script that does not compile: exit 1.
    Fault,
    /// Unknown keys, row-level faults the scan skips, and the
    /// script-side lints' findings: printed, never fatal.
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
/// (compile only — the function is dropped uncalled), then lint it:
/// advisory words over the text, unknown names over its tokens, the
/// command cross-check and the activation rule over its tokens and the
/// plugin's manifest. A plugin without a script (the `ssh-profiles`
/// shape) compiles and lints nothing.
fn script_findings(lua: &Lua, root: &Path, plugin: &ScannedPlugin) -> Vec<Finding> {
    let plugin_id = plugin.id.as_str();
    if !plugin.has_script {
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
        Err(err) => {
            // The fault is the finding: the text lints read a script
            // that parses, so a broken one speaks once.
            findings.push(Finding {
                class: FindingClass::Fault,
                message: format!("{plugin_id}: {SCRIPT_FILE_NAME} does not compile: {err}"),
            });
            return findings;
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    findings.extend(lint_script(plugin_id, &text));
    findings.extend(unknown_name_findings(plugin_id, &text));
    findings.extend(command_findings(plugin_id, plugin, &text));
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

/// One token of a plugin script, as far as the script-side lints read
/// it: enough of Lua's lexer to tell code from comments and string
/// literals. Numbers are swallowed and never inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token<'a> {
    /// A name or keyword.
    Name(&'a str),
    /// A string literal's content, escapes left as written.
    Text(&'a str),
    /// One other byte of code.
    Punct(u8),
}

/// A long bracket opening at `at` (`[`, then `level` `=` signs, then
/// `[`): its level and the first byte of its body.
fn long_bracket_open(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if bytes.get(at) != Some(&b'[') {
        return None;
    }
    let mut level = 0;
    while bytes.get(at + 1 + level) == Some(&b'=') {
        level += 1;
    }
    (bytes.get(at + 1 + level) == Some(&b'[')).then_some((level, at + level + 2))
}

/// Where a long bracket's body ends: the `]` of its closing bracket,
/// or the end of the input when it never closes.
fn long_bracket_body_end(bytes: &[u8], from: usize, level: usize) -> usize {
    let mut at = from;
    while let Some(offset) = bytes[at..].iter().position(|&byte| byte == b']') {
        let close = at + offset;
        let after = close + 1 + level;
        if bytes.get(after) == Some(&b']') && bytes[close + 1..after].iter().all(|&b| b == b'=') {
            return close;
        }
        at = close + 1;
    }
    bytes.len()
}

/// The script's tokens. Comments are dropped and each string literal
/// becomes one `Text` token, so a name inside either can never pose
/// as code while `require('dropterm')` still shows its argument.
/// Every offset the walk produces sits on an ASCII byte or on the end
/// of the input, so the slices stay on char boundaries.
fn lua_tokens(script: &str) -> Vec<Token<'_>> {
    let bytes = script.as_bytes();
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'-' if bytes.get(at + 1) == Some(&b'-') => {
                at = match long_bracket_open(bytes, at + 2) {
                    Some((level, body)) => long_bracket_body_end(bytes, body, level) + level + 2,
                    None => bytes[at..]
                        .iter()
                        .position(|&byte| byte == b'\n')
                        .map_or(bytes.len(), |offset| at + offset),
                };
            }
            b'[' => {
                if let Some((level, body)) = long_bracket_open(bytes, at) {
                    let end = long_bracket_body_end(bytes, body, level);
                    tokens.push(Token::Text(&script[body..end]));
                    at = end + level + 2;
                } else {
                    tokens.push(Token::Punct(byte));
                    at += 1;
                }
            }
            quote @ (b'\'' | b'"') => {
                let mut end = at + 1;
                while let Some(&inner) = bytes.get(end) {
                    match inner {
                        b'\\' => end += 2,
                        b'\n' => break,
                        q if q == quote => break,
                        _ => end += 1,
                    }
                }
                let end = end.min(bytes.len());
                tokens.push(Token::Text(&script[at + 1..end]));
                at = if bytes.get(end) == Some(&quote) {
                    end + 1
                } else {
                    end
                };
            }
            b if b.is_ascii_alphabetic() || b == b'_' => {
                let start = at;
                while bytes
                    .get(at)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                {
                    at += 1;
                }
                tokens.push(Token::Name(&script[start..at]));
            }
            b if b.is_ascii_digit() => {
                while bytes.get(at).is_some_and(|byte| {
                    byte.is_ascii_alphanumeric() || *byte == b'.' || *byte == b'_'
                }) {
                    at += 1;
                }
            }
            b if b.is_ascii_whitespace() => at += 1,
            b => {
                tokens.push(Token::Punct(b));
                at += 1;
            }
        }
    }
    tokens
}

/// The names the script binds to `require('dropterm')`, the
/// `dropterm` spelling first: `local NAME = require('dropterm')` and
/// `require 'dropterm'` both bind NAME.
fn module_aliases<'a>(tokens: &[Token<'a>]) -> Vec<&'a str> {
    let mut aliases = vec!["dropterm"];
    for (at, token) in tokens.iter().enumerate() {
        let Token::Name("require") = token else {
            continue;
        };
        let argument = match tokens.get(at + 1) {
            Some(Token::Punct(b'(')) => tokens.get(at + 2),
            _ => tokens.get(at + 1),
        };
        let binding = tokens.get(at.wrapping_sub(2)..at);
        if let (Some(Token::Text("dropterm")), Some([Token::Name(name), Token::Punct(b'=')])) =
            (argument, binding)
            && !aliases.contains(name)
        {
            aliases.push(*name);
        }
    }
    aliases
}

/// The `dropterm.` paths the script names through its aliases, each
/// once, in order of first use: a module alone (`tabs`) or a module
/// and one more name (`tabs.pinn`).
fn module_paths(tokens: &[Token<'_>], aliases: &[&str]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let Token::Name(name) = token else {
            continue;
        };
        if !aliases.contains(name) || !matches!(tokens.get(at + 1), Some(Token::Punct(b'.'))) {
            continue;
        }
        let Some(Token::Name(module)) = tokens.get(at + 2) else {
            continue;
        };
        let path = match (tokens.get(at + 3), tokens.get(at + 4)) {
            (Some(Token::Punct(b'.')), Some(Token::Name(call))) => format!("{module}.{call}"),
            _ => (*module).to_owned(),
        };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// The unknown-name lint (plugin-kit-hardening A2): a path the
/// vocabulary carries neither as a module nor as a nested call under
/// its module warns once, by its full name. The runtime installs no
/// such name, so the call raises the first time it runs.
fn unknown_name_findings(plugin_id: &str, script: &str) -> Vec<Finding> {
    let tokens = lua_tokens(script);
    let is_module = |path: &str| {
        plugins_vocabulary::rows_in(VocabGroup::ModuleName).any(|row| row.name == path)
    };
    let is_call = |path: &str| {
        plugins_vocabulary::rows_in(VocabGroup::NestedCall).any(|row| row.name == path)
    };
    module_paths(&tokens, &module_aliases(&tokens))
        .into_iter()
        .filter(|path| {
            let known = if path.contains('.') {
                is_call(path)
            } else {
                is_module(path)
            };
            !known
        })
        .map(|path| Finding {
            class: FindingClass::Warning,
            message: format!(
                "{plugin_id}: unknown name 'dropterm.{path}' used in {SCRIPT_FILE_NAME} - \
                 the runtime installs no such name (dropterm plugin docs lists every one); \
                 the call raises when it runs"
            ),
        })
        .collect()
}

/// Whether a script uses `name` as a module, a nested call, an event
/// name, or a container word, read through the same tokens the lints
/// read: a spelling inside a comment or a string is not a use. The
/// kit's coverage map is pinned against this, so the map and the lints
/// agree on what "used" means. Groups whose names live in the manifest
/// answer `false`.
pub fn script_uses(script: &str, group: VocabGroup, name: &str) -> bool {
    let tokens = lua_tokens(script);
    let aliases = module_aliases(&tokens);
    match group {
        VocabGroup::ModuleName => module_paths(&tokens, &aliases)
            .iter()
            .any(|path| path.split('.').next() == Some(name)),
        VocabGroup::NestedCall => nested_call_used(&tokens, &aliases, name),
        VocabGroup::TerminalEvent => calls_into(&tokens, &aliases, "on").contains(&Some(name)),
        VocabGroup::BusEvent => {
            calls_into(&tokens, &aliases, "on").contains(&Some(name))
                || calls_into(&tokens, &aliases, "emit").contains(&Some(name))
        }
        VocabGroup::ContainerWord => tokens
            .iter()
            .any(|token| matches!(token, Token::Text(text) if *text == name)),
        // A style rule written in Lua names its keys as table keys.
        VocabGroup::StyleRuleKey => tokens.windows(2).any(|pair| {
            matches!((&pair[0], &pair[1]), (Token::Name(key), Token::Punct(b'=' | b':')) if *key == name)
        }),
        _ => false,
    }
}

/// Whether a nested call is used: written as its path
/// (`dropterm.tabs.pin`), or reached through a handle the module
/// returns (`dropterm.output(...)` hands back a handle the script
/// calls `log:line(text)` on): then the module is used and a `.leaf`
/// or `:leaf` access stands somewhere.
fn nested_call_used(tokens: &[Token<'_>], aliases: &[&str], name: &str) -> bool {
    let paths = module_paths(tokens, aliases);
    let Some((module, leaf)) = name.split_once('.') else {
        return false;
    };
    paths.iter().any(|path| path == name)
        || (paths
            .iter()
            .any(|path| path.split('.').next() == Some(module))
            && tokens.windows(2).any(|pair| {
                matches!((&pair[0], &pair[1]), (Token::Punct(b'.' | b':'), Token::Name(call)) if *call == leaf)
            }))
}

/// The calls the script makes into `module` through its aliases, each
/// as the literal it passes first or `None` when the first argument is
/// anything else (a name built at run time, most often).
fn calls_into<'a>(tokens: &[Token<'a>], aliases: &[&str], module: &str) -> Vec<Option<&'a str>> {
    tokens
        .iter()
        .enumerate()
        .filter_map(|(at, token)| {
            let Token::Name(name) = token else {
                return None;
            };
            if !aliases.contains(name)
                || !matches!(tokens.get(at + 1), Some(Token::Punct(b'.')))
                || !matches!(tokens.get(at + 2), Some(Token::Name(target)) if *target == module)
                || !matches!(tokens.get(at + 3), Some(Token::Punct(b'(')))
            {
                return None;
            }
            Some(match tokens.get(at + 4) {
                Some(Token::Text(literal)) => Some(*literal),
                _ => None,
            })
        })
        .collect()
}

/// The command cross-check and the activation lint
/// (plugin-kit-hardening A3). A command declared but never registered
/// dispatches to nobody; one registered but never declared can be
/// neither bound nor shown. A registration whose name is built at run
/// time hides the declared side, since the lint cannot see what it
/// registers. A listener warns only when nothing can load the script:
/// no startup activation and no command whose press would.
fn command_findings(plugin_id: &str, plugin: &ScannedPlugin, script: &str) -> Vec<Finding> {
    let tokens = lua_tokens(script);
    let aliases = module_aliases(&tokens);
    let declared: Vec<&str> = plugin
        .commands
        .iter()
        .map(|command| command.id.as_str())
        .collect();
    let registrations = calls_into(&tokens, &aliases, "command");
    let mut registered: Vec<&str> = Vec::new();
    for id in registrations.iter().flatten() {
        if !registered.contains(id) {
            registered.push(*id);
        }
    }
    let mut findings = Vec::new();
    if registrations.iter().all(Option::is_some) {
        for id in &declared {
            if !registered.contains(id) {
                findings.push(Finding {
                    class: FindingClass::Warning,
                    message: format!(
                        "{plugin_id}: command '{id}' is declared in plugin.json but never \
                         registered by dropterm.command in {SCRIPT_FILE_NAME} - a press \
                         dispatches to nobody"
                    ),
                });
            }
        }
    }
    for id in &registered {
        if !declared.contains(id) {
            findings.push(Finding {
                class: FindingClass::Warning,
                message: format!(
                    "{plugin_id}: command '{id}' is registered by dropterm.command in \
                     {SCRIPT_FILE_NAME} but not declared in plugin.json - nothing can bind \
                     or show it"
                ),
            });
        }
    }
    if !calls_into(&tokens, &aliases, "on").is_empty()
        && matches!(plugin.activation, Activation::Lazy)
        && declared.is_empty()
    {
        findings.push(Finding {
            class: FindingClass::Warning,
            message: format!(
                "{plugin_id}: the script registers a dropterm.on listener but plugin.json \
                 declares no on_startup activation and no command - nothing ever loads it"
            ),
        });
    }
    findings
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
        findings.extend(script_findings(&lua, root, plugin));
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
        (VocabGroup::TabMenuRowKey, "tab-menu-row keys"),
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
    #[cfg(unix)]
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
    /// Unix-only: the fixture strips the read bit through the file's
    /// mode bits and pins the errno text, both POSIX premises.
    #[cfg(unix)]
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
            Some(NO_COMMANDS_MANIFEST),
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
            Some(NO_COMMANDS_MANIFEST),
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
            Some(concat!(
                "local dropterm = require('dropterm')\n",
                "dropterm.command('greet', 'Say hello', function() end)\n",
                "dropterm.on('my-custom-event', function(ctx) return nil end)\n",
            )),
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
            Some(NO_COMMANDS_MANIFEST),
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

    // ── the script-side lint: unknown names (plugin-kit-hardening A2) ──

    /// The lint fixtures' manifest: no commands, so the fixtures speak
    /// to the name lint alone.
    const NO_COMMANDS_MANIFEST: &str = r#"{ "name": "Lint Fixture" }"#;

    /// A module name the vocabulary does not carry warns once, naming
    /// the full path, and the warning is the verdict's only finding.
    #[test]
    fn plugins_check_lint_an_unknown_module_name_warns_once() {
        let root = fixture_root("lint-unknown-module");
        write_plugin(
            &root,
            "typo",
            Some(CLEAN_MANIFEST),
            Some(concat!(
                "local dropterm = require('dropterm')\n",
                "dropterm.command('greet', 'Say hello', function()\n",
                "  dropterm.sned_text('hi')\n",
                "  dropterm.sned_text('again')\n",
                "end)\n",
            )),
        );
        let verdict = check(&root);
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.fault_count(), 0);
        assert_eq!(
            verdict.findings[0].message,
            "typo: unknown name 'dropterm.sned_text' used in plugin.lua - the runtime \
             installs no such name (dropterm plugin docs lists every one); the call \
             raises when it runs"
        );
    }

    /// A nested call the vocabulary does not carry under its module
    /// warns with the full path.
    #[test]
    fn plugins_check_lint_an_unknown_nested_call_warns() {
        let root = fixture_root("lint-unknown-call");
        write_plugin(
            &root,
            "pinner",
            Some(NO_COMMANDS_MANIFEST),
            Some("dropterm.tabs.pinn(1)\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert!(
            verdict.findings[0]
                .message
                .starts_with("pinner: unknown name 'dropterm.tabs.pinn' used in plugin.lua"),
            "{:?}",
            verdict.findings[0].message
        );
    }

    /// The lint reads the names behind every alias the script binds to
    /// `require('dropterm')`.
    #[test]
    fn plugins_check_lint_the_names_behind_an_alias_are_read() {
        let root = fixture_root("lint-alias");
        write_plugin(
            &root,
            "aliased",
            Some(NO_COMMANDS_MANIFEST),
            Some("local dt = require('dropterm')\ndt.sned_text('hi')\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert!(
            verdict.findings[0].message.contains("'dropterm.sned_text'"),
            "{:?}",
            verdict.findings[0].message
        );
    }

    /// A name inside a comment or a string literal is not code: the
    /// same typo in each of those places draws nothing, while the
    /// alias declared through a string still counts.
    #[test]
    fn plugins_check_lint_names_inside_comments_and_strings_are_not_code() {
        let root = fixture_root("lint-commented-names");
        write_plugin(
            &root,
            "quiet",
            Some(NO_COMMANDS_MANIFEST),
            Some(concat!(
                "-- dropterm.sned_text('in a line comment')\n",
                "--[[ dropterm.sned_text('in a long comment') ]]\n",
                "--[==[ dropterm.sned_text('in a level-two comment') ]==]\n",
                "local said = \"dropterm.sned_text('in a string')\"\n",
                "local escaped = \"a \\\"quoted\\\" dropterm.sned_text: one string\"\n",
                "local block = [[dropterm.sned_text('in a long string')]]\n",
                "local dt = require('dropterm')\n",
                "dt.send_text(said .. escaped .. block)\n",
            )),
        );
        let verdict = check(&root);
        assert_eq!(verdict.findings, Vec::new(), "{:?}", verdict.findings);
    }

    /// Every name the vocabulary carries draws nothing: the modules,
    /// their nested calls, and the plain functions.
    #[test]
    fn plugins_check_lint_the_vocabulary_names_draw_nothing() {
        let root = fixture_root("lint-known-names");
        write_plugin(
            &root,
            "spoken",
            Some(NO_COMMANDS_MANIFEST),
            Some(concat!(
                "local dropterm = require('dropterm')\n",
                "dropterm.tabs.pin(1)\n",
                "dropterm.tabs.move(1, 2)\n",
                "dropterm.state.get('runs')\n",
                "dropterm.styles({ { selector = 'terminal' } })\n",
                "dropterm.send_text(dropterm.state.get('k') or '')\n",
            )),
        );
        let verdict = check(&root);
        assert_eq!(verdict.findings, Vec::new(), "{:?}", verdict.findings);
    }

    // ── the script-side lints: the command cross-check and the
    // activation lint (plugin-kit-hardening A3) ──

    const STARTUP_FINISHED_MANIFEST: &str =
        r#"{ "name": "Lint Fixture", "activation": ["on_startup_finished"] }"#;

    /// A command the manifest declares that the script never
    /// registers warns: a press would dispatch to nobody.
    #[test]
    fn plugins_check_lint_a_command_declared_but_never_registered_warns() {
        let root = fixture_root("lint-declared-unregistered");
        write_plugin(
            &root,
            "silent",
            Some(CLEAN_MANIFEST),
            Some("local dropterm = require('dropterm')\ndropterm.send_text('hi')\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert_eq!(
            verdict.findings[0].message,
            "silent: command 'greet' is declared in plugin.json but never registered by \
             dropterm.command in plugin.lua - a press dispatches to nobody"
        );
    }

    /// A command the script registers that the manifest never declares
    /// warns: nothing can bind or show it.
    #[test]
    fn plugins_check_lint_a_command_registered_but_never_declared_warns() {
        let root = fixture_root("lint-registered-undeclared");
        write_plugin(
            &root,
            "orphan",
            Some(NO_COMMANDS_MANIFEST),
            Some(concat!(
                "local dropterm = require('dropterm')\n",
                "dropterm.command('wave', 'Wave', function() end)\n",
            )),
        );
        let verdict = check(&root);
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert_eq!(
            verdict.findings[0].message,
            "orphan: command 'wave' is registered by dropterm.command in plugin.lua but not \
             declared in plugin.json - nothing can bind or show it"
        );
    }

    /// A registration whose name is built at run time hides the
    /// declared side: the lint cannot say the declared command is
    /// missing.
    #[test]
    fn plugins_check_lint_a_runtime_built_registration_hides_the_declared_side() {
        let root = fixture_root("lint-dynamic-registration");
        write_plugin(
            &root,
            "dynamic",
            Some(CLEAN_MANIFEST),
            Some(concat!(
                "local dropterm = require('dropterm')\n",
                "local id = 'gre' .. 'et'\n",
                "dropterm.command(id, 'Say hello', function() end)\n",
            )),
        );
        let verdict = check(&root);
        assert_eq!(verdict.findings, Vec::new(), "{:?}", verdict.findings);
    }

    /// A listener nothing can wake warns: no startup activation, and
    /// no command whose press would load the script.
    #[test]
    fn plugins_check_lint_a_listener_nothing_can_wake_warns() {
        let root = fixture_root("lint-dead-listener");
        write_plugin(
            &root,
            "deaf",
            Some(NO_COMMANDS_MANIFEST),
            Some("local dropterm = require('dropterm')\ndropterm.on('bell', function() end)\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.warning_count(), 1, "{:?}", verdict.findings);
        assert_eq!(
            verdict.findings[0].message,
            "deaf: the script registers a dropterm.on listener but plugin.json declares no \
             on_startup activation and no command - nothing ever loads it"
        );
    }

    /// A script that does not compile speaks once: the fault stands
    /// alone, and the text lints stay quiet over a file they cannot
    /// read.
    #[test]
    fn plugins_check_lint_a_script_that_does_not_compile_speaks_once() {
        let root = fixture_root("lint-broken-speaks-once");
        write_plugin(
            &root,
            "broken",
            Some(CLEAN_MANIFEST),
            Some("local dropterm = require('dropterm'\ndropterm.sned_text('hi')\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.findings.len(), 1, "{:?}", verdict.findings);
        assert_eq!(verdict.findings[0].class, FindingClass::Fault);
    }

    /// `script_uses` reads the same tokens the lints read: a module, a
    /// nested call, an event and a container word count as uses, and
    /// the same names inside a comment do not. A bus event is used by
    /// a listener or by an emit; a nested call also counts through the
    /// handle its module returns.
    #[test]
    fn plugins_check_script_uses_reads_names_as_the_lints_do() {
        let script = "local dropterm = require('dropterm')\n\
                      -- dropterm.tabs.move(1, 2) and dropterm.on('bell')\n\
                      dropterm.tabs.pin(1)\n\
                      dropterm.on('slot-event', function() end)\n\
                      dropterm.emit('status-refresh')\n\
                      local log = dropterm.output('log')\n\
                      log:line('built')\n\
                      dropterm.panel_view('v', { container = 'chips' }, function() end)\n\
                      dropterm.styles({ { selector = 'terminal', declarations = { color = 'red' } } })\n";
        assert!(script_uses(script, VocabGroup::ModuleName, "tabs"));
        assert!(script_uses(script, VocabGroup::ModuleName, "on"));
        assert!(script_uses(script, VocabGroup::ModuleName, "output"));
        assert!(script_uses(script, VocabGroup::NestedCall, "tabs.pin"));
        assert!(
            !script_uses(script, VocabGroup::NestedCall, "tabs.move"),
            "a commented call is not a use"
        );
        assert!(
            script_uses(script, VocabGroup::NestedCall, "output.line"),
            "a call through the handle the module returns"
        );
        assert!(
            !script_uses(script, VocabGroup::NestedCall, "output.clear"),
            "the handle never clears"
        );
        assert!(script_uses(script, VocabGroup::BusEvent, "slot-event"));
        assert!(script_uses(script, VocabGroup::BusEvent, "status-refresh"));
        assert!(
            !script_uses(script, VocabGroup::TerminalEvent, "bell"),
            "a commented event is not a use"
        );
        assert!(script_uses(script, VocabGroup::ContainerWord, "chips"));
        assert!(script_uses(script, VocabGroup::StyleRuleKey, "selector"));
        assert!(!script_uses(
            script,
            VocabGroup::StyleRuleKey,
            "font-weight"
        ));
    }

    /// A lazy plugin with a command wakes on its first press, so its
    /// listener is live after that press; a startup activation loads it
    /// outright. Neither draws the activation warning.
    #[test]
    fn plugins_check_lint_a_listener_something_can_wake_is_left_alone() {
        let root = fixture_root("lint-live-listeners");
        write_plugin(
            &root,
            "lazy",
            Some(CLEAN_MANIFEST),
            Some(concat!(
                "local dropterm = require('dropterm')\n",
                "dropterm.command('greet', 'Say hello', function() end)\n",
                "dropterm.on('bell', function() end)\n",
            )),
        );
        write_plugin(
            &root,
            "deferred",
            Some(STARTUP_FINISHED_MANIFEST),
            Some("local dropterm = require('dropterm')\ndropterm.on('bell', function() end)\n"),
        );
        let verdict = check(&root);
        assert_eq!(verdict.findings, Vec::new(), "{:?}", verdict.findings);
    }
}
