// SPDX-License-Identifier: GPL-3.0-only

//! history: the persisted history store and the shell's own history files

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::RING_CAP;

/// Commits one command to the ring with its context (suggest-depth
/// spec, OQ-1): empty and whitespace-only lines never record, a
/// re-typed command promotes to most-recent (fish's effective order)
/// and its context moves with it — one cwd per command, the most
/// recent — and the oldest entry evicts past the cap, its context
/// dying with its seat (dedupe keeps one seat per command, so the
/// map stays ring-bounded). A `None` cwd commits contextless, never
/// erasing a standing one — contextless reads "unknown", not "none".
/// Returns whether the ring recorded.
pub(super) fn commit(
    ring: &mut VecDeque<String>,
    cwd_by_command: &mut HashMap<String, String>,
    command: &str,
    cwd: Option<&str>,
) -> bool {
    if command.trim().is_empty() {
        return false;
    }
    ring.retain(|entry| entry != command);
    ring.push_back(command.to_string());
    while ring.len() > RING_CAP {
        if let Some(evicted) = ring.pop_front() {
            cwd_by_command.remove(&evicted);
        }
    }
    if let Some(cwd) = cwd {
        cwd_by_command.insert(command.to_string(), cwd.to_string());
    }
    true
}

/// The persisted history store's version (suggest-depth spec, OQ-2):
/// a file carrying any other version quarantines at load, never
/// loads partially.
pub(super) const HISTORY_STORE_VERSION: u32 = 1;

/// The DropTerm-side persisted history (suggest-depth spec, OQ-2):
/// the app-global union of committed commands in ring order, each
/// with the working directory it last ran in — the format is state,
/// not config, so it lives under the XDG state seat the engine
/// resolves. Pure data: the engine owns every read, write, and
/// quarantine. No `Default`: the version is never incidental.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct HistoryStore {
    pub(super) version: u32,
    pub(super) entries: Vec<HistoryStoreEntry>,
}

impl HistoryStore {
    pub(crate) fn new() -> Self {
        Self {
            version: HISTORY_STORE_VERSION,
            entries: Vec::new(),
        }
    }

    /// The boot seed's pair view (suggest-depth spec, OQ-2): the
    /// entries as `(command, cwd)` pairs in store order, ready for
    /// [`super::Suggest::seed_history_contexted`].
    pub(crate) fn into_seed_pairs(self) -> Vec<(String, Option<String>)> {
        self.entries
            .into_iter()
            .map(|entry| (entry.command, entry.cwd))
            .collect()
    }
}

/// One persisted command and its recorded context — `None` is
/// contextless (a cwd that could not be read, or a contextless
/// seed), never "no directory".
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(super) struct HistoryStoreEntry {
    pub(super) command: String,
    pub(super) cwd: Option<String>,
}

/// Commits one command into the persisted store (suggest-depth spec,
/// OQ-2): the ring's own dedupe, promote, and cap semantics over the
/// entry list, so the file stays bounded and ordered like the ring
/// it seeds.
pub(crate) fn commit_store(store: &mut HistoryStore, command: &str, cwd: Option<&str>) {
    if command.trim().is_empty() {
        return;
    }
    store.entries.retain(|entry| entry.command != command);
    store.entries.push(HistoryStoreEntry {
        command: command.to_string(),
        cwd: cwd.map(str::to_string),
    });
    if store.entries.len() > RING_CAP {
        store.entries.drain(..store.entries.len() - RING_CAP);
    }
}

/// Serializes the store as RON text (the session state's own shape,
/// one pretty-printed struct).
pub(crate) fn history_store_text(store: &HistoryStore) -> Option<String> {
    ron::to_string(store).ok()
}

/// Parses persisted-store text (suggest-depth spec, OQ-2): `None` is
/// any invalid input — unparseable, non-struct, or a version other
/// than [`HISTORY_STORE_VERSION`] — the caller's quarantine trigger.
pub(crate) fn parse_history_store(text: &str) -> Option<HistoryStore> {
    match ron::from_str::<HistoryStore>(text) {
        Ok(store) if store.version == HISTORY_STORE_VERSION => Some(store),
        _ => None,
    }
}

/// The shells whose tabs may suggest local paths (path-suggest
/// spec): the `/etc/shells` regulars, ruled at clarification. The
/// provider's honesty gate — static local path knowledge describes
/// the *local* machine, so it may only run on a tab whose spawn truth
/// is one of these; membership is a one-line flip at approval.
pub(super) const SHELL_ALLOWLIST: [&str; 8] =
    ["bash", "zsh", "fish", "sh", "dash", "ksh", "csh", "tcsh"];

/// Whether a spawned program's basename is an allowlisted shell
/// (path-suggest spec) — the spawn truth that decides the
/// observation's [`super::Observation::paths_eligible`]. The program word
/// arrives spawn-resolved (`/bin/bash` for a configured shell, `ssh`
/// for a spawned-as-ssh profile); the basename is what the allowlist
/// compares, and a non-UTF-8 or empty name is never a shell.
pub(crate) fn is_allowlisted_shell(program: &str) -> bool {
    Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| SHELL_ALLOWLIST.contains(&name))
}

/// One seeded history line's length bound (history-seed spec): a
/// pasted blob's enormous line is not a completion's working set, so
/// it never takes a ring seat.
const HISTORY_ENTRY_MAX: usize = 4096;

/// The shell's own persistent history file (history-seed spec): the
/// per-shell default location, relative so the engine joins its own
/// base. The three Linux files join the spawn-time HOME; PowerShell's
/// two names map `PSReadLine`'s file to join %APPDATA% on Windows and
/// nowhere else (windows-powershell, P42). `sh`, `dash`, `ksh`,
/// `csh`, and `tcsh` have no default everyone agrees on, so they stay
/// scrape-only, and a non-allowlisted program is silence as
/// everywhere — the Windows shells that start without the extras
/// included. The user's own `HISTFILE` override is not visible at
/// spawn (only HOME and PATH are), so the default location is the
/// honest truth read.
pub(crate) fn shell_history_file(program: &str) -> Option<PathBuf> {
    match Path::new(program).file_name()?.to_str()? {
        "bash" => Some(PathBuf::from(".bash_history")),
        "zsh" => Some(PathBuf::from(".zsh_history")),
        "fish" => Some(PathBuf::from(".local/share/fish/fish_history")),
        "pwsh" | "pwsh.exe" => Some(PathBuf::from(
            "Microsoft/PowerShell/PSReadLine/ConsoleHost_history.txt",
        )),
        "powershell" | "powershell.exe" => Some(PathBuf::from(
            "Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt",
        )),
        _ => None,
    }
}

/// Parses a shell history file's bytes into seed entries
/// (history-seed spec): the per-shell format's conservative read —
/// bash's plain lines (its `#`-led timestamp/comment lines skipped),
/// zsh's plain lines with the extended-history `: <start>:<elapsed>;`
/// prefix stripped when a line carries the exact shape, and fish's
/// `- cmd: ` records with multiline commands' heads dropped whole
/// (their indented tails would seed half a command). Blank and
/// oversized lines never seed. The result is oldest-first, deduped
/// keeping each command's most recent occurrence, capped to the last
/// [`RING_CAP`] entries — exactly the shape a well-lived-in ring
/// would have arrived at on its own.
pub(crate) fn parse_shell_history(program: &str, contents: &str) -> Vec<String> {
    let shell = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let mut parsed: Vec<String> = match shell {
        // bash's plain lines — its `#`-led timestamp/comment lines
        // skipped — and PSReadLine's file in the same shape
        // (windows-powershell, P42): one command per line.
        "bash" | "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe" => contents
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(ToString::to_string)
            .collect(),
        "zsh" => contents
            .lines()
            .map(|line| zsh_command(line).to_string())
            .collect(),
        "fish" => parse_fish_history(contents),
        _ => return Vec::new(),
    };
    parsed.retain(|entry| !entry.trim().is_empty() && entry.chars().count() <= HISTORY_ENTRY_MAX);
    // Newest-last dedupe: walk backwards keeping first sightings, then
    // restore file order — the same seat a live re-type promotes to.
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for entry in parsed.iter().rev() {
        if seen.insert(entry.as_str()) {
            unique.push(entry.clone());
            if unique.len() == RING_CAP {
                break;
            }
        }
    }
    unique.reverse();
    unique
}

/// One zsh history line's command: the extended-history metadata
/// prefix (`: <start>:<elapsed>;`) stripped when the line carries the
/// exact digits-colon-digits shape, the line itself otherwise — a
/// plain-format file and a pathological `: `-led command both pass
/// through whole.
fn zsh_command(line: &str) -> &str {
    let Some(rest) = line.strip_prefix(": ") else {
        return line;
    };
    let Some((meta, command)) = rest.split_once(';') else {
        return line;
    };
    let shaped = meta.split_once(':').is_some_and(|(start, elapsed)| {
        !start.is_empty()
            && !elapsed.is_empty()
            && start.chars().all(|c| c.is_ascii_digit())
            && elapsed.chars().all(|c| c.is_ascii_digit())
    });
    if shaped { command } else { line }
}

/// fish's YAML-ish history records: one command per `- cmd: ` line,
/// with a multiline command's head dropped when its indented
/// continuation follows (seeding half a command is seeding a wrong
/// one). The `paths:` blocks and other records never match the
/// prefix and contribute nothing.
fn parse_fish_history(contents: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut pending: Option<String> = None;
    for line in contents.lines() {
        if let Some(command) = line.strip_prefix("- cmd: ") {
            if let Some(head) = pending.take() {
                entries.push(head);
            }
            pending = Some(command.to_string());
        } else if line.starts_with(char::is_whitespace) {
            // An indented tail: the pending head is half a command.
            pending = None;
        } else if let Some(head) = pending.take() {
            entries.push(head);
        }
    }
    if let Some(head) = pending {
        entries.push(head);
    }
    entries
}
