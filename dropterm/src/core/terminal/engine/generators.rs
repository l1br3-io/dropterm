// SPDX-License-Identifier: GPL-3.0-only
// Copyright 2023 System76 <info@system76.com>
//
// Originated from cosmic-term
// (<https://github.com/pop-os/cosmic-term>) src/terminal.rs at commit
// 9129277. The file has since diverged substantially from that pin
// while remaining recognizably derived.
//
// Changes from upstream: this is a drop-down terminal without
// panes/profiles/context-menu/password-manager, so
// `TerminalPaneGrid`, cosmic-term's pane/tab-keyed `EventProxy` (replaced
// by the `TabId`-tagging `TaggedEventProxy`), `MenuState`,
// `ProfileId` and `tab_title_override` have been removed, and the
// coupling to cosmic-term's own `Config`/`ColorSchemeKind`/profile-keyed
// theme map has been replaced with a small local `TerminalOptions`
// struct plus an already-resolved `Colors` value passed in by the
// caller. The PTY/VTE/grid-to-buffer logic was carried over
// unmodified at the adaptation pin; the divergence above came later.

//! The suggestion generators: their argv, cache, runner and deadline.

use super::{
    Arc, Duration, Event, HashMap, HashSet, Mutex, Path, PathBuf, TabId, fs, mpsc, suggest,
};

// The generator contract (suggest-generators spec): the program
// list is this crate's own reviewed argv — data files never carry
// scripts, the record's permanent rejection. The env is not
// reproduced; it is reduced to two reproducible inputs: the
// spawn-time PATH's absolute binary and the tab's `/proc` cwd.
// Five seconds, then kill, then silence (Task 3) — a failed
// generator is DropTerm's problem, never the prompt's.

/// The branch generator's argv (VS Code's set, the record's
/// verbatim pinning): local heads, newest commit first, the short
/// name the template's first `|`-field carries.
pub(crate) const GIT_BRANCHES: &[&str] = &[
    "git",
    "--no-optional-locks",
    "for-each-ref",
    "--sort=-committerdate",
    "--format=%(refname:short)|%(objectname:short)|%(subject)",
    "refs/heads/",
];

/// The tag generator's argv: every tag, newest first.
pub(crate) const GIT_TAGS: &[&str] = &[
    "git",
    "--no-optional-locks",
    "tag",
    "--list",
    "--sort=-committerdate",
];

/// The working-tree files generator's argv: the porcelain short
/// status — staged, unstaged, and untracked alike.
pub(crate) const GIT_FILES: &[&str] = &["git", "--no-optional-locks", "status", "--short"];

/// One `for-each-ref --format` line's short ref name: the
/// template's first `|`-field (the subject may carry its own
/// pipes; the name never runs past the first).
pub(crate) fn branch_name(line: &str) -> Option<&str> {
    line.split('|').next()
}

/// One `tag --list` line is the whole name.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Option is the post-filter's uniform extract signature — every set's carve answers the same question, None dropping its line"
)]
pub(crate) fn tag_name(line: &str) -> Option<&str> {
    Some(line)
}

/// One `status --short` line's changed path: past the porcelain
/// `XY ` prefix, a rename's new path after the ` -> ` arrow. Git
/// C-quotes paths carrying non-ASCII or quotes (core.quotePath's
/// default): the quoted form is not the name, and unquoting git's
/// escapes is a parser this contract refuses to ship — `None`
/// drops the line alone, never poisons the set.
pub(crate) fn status_path(line: &str) -> Option<&str> {
    let rest = line.get(3..)?;
    let path = match rest.rsplit_once(" -> ") {
        Some((_, new)) => new,
        None => rest,
    };
    if path.is_empty() || path.starts_with('"') {
        return None;
    }
    Some(path)
}

/// One generator output's post-filter (VS Code's discipline, the
/// record's pinning): `warning:`/`error:` lines are reality noise
/// and drop, any `fatal:` line means the command itself failed —
/// the whole set is silence — names dedupe through a `seen` set,
/// and each survivor rides `escape_for_shell` (an unwritable name
/// drops alone, never poisons the set). The result is the
/// already-escaped, deduped shape the model's cache holds.
pub(crate) fn post_filter_names(
    output: &str,
    extract: impl Fn(&str) -> Option<&str>,
) -> Vec<String> {
    if output.lines().any(|line| line.starts_with("fatal:")) {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for line in output.lines() {
        if line.starts_with("warning:") || line.starts_with("error:") {
            continue;
        }
        let Some(raw) = extract(line).filter(|raw| !raw.is_empty()) else {
            continue;
        };
        let Some(escaped) = suggest::escape_for_shell(raw) else {
            continue;
        };
        if seen.insert(escaped.clone()) {
            names.push(escaped);
        }
    }
    names
}

/// One generator spawn under the contract: the DropTerm-owned argv
/// run behind the absolutely-resolved binary with the tab's
/// `/proc` cwd and an env scrubbed to `HOME` (the spawn-time truth
/// the pty exec inherited — unset when the tab carried none) and
/// `LANG` — pinned to `C` so git's noise markers (`fatal:`,
/// `warning:`, `error:`) are the English bytes the post-filter
/// pins, whatever the user's desktop locale would have localized
/// them into. Nothing else inherits: no ambient PATH lookup at
/// exec, no `DropTerm` env leakage, no shell between `DropTerm`
/// and the argv.
pub(super) fn generator_command(
    argv: &[&str],
    binary: &Path,
    cwd: &Path,
    home: Option<&str>,
) -> std::process::Command {
    let mut command = std::process::Command::new(binary);
    command
        .args(&argv[1..])
        .current_dir(cwd)
        .env_clear()
        .env("LANG", "C");
    if let Some(home) = home {
        command.env("HOME", home);
    }
    command
}

/// The generator binary: the first spawn-time `$PATH` directory
/// carrying an executable `git` — the catalog walk's own check
/// (regular file, execute bit, symlinks followed), resolved
/// against truth a mid-session PATH re-export cannot move. `None`
/// is silence: no git, no generators.
#[cfg(unix)]
pub(super) fn resolve_generator_binary(spawn_path: Option<&str>, program: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let path = spawn_path?;
    for dir in std::env::split_paths(path) {
        let candidate = dir.join(program);
        let Ok(meta) = fs::metadata(&candidate) else {
            continue;
        };
        if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
            return Some(candidate);
        }
    }
    None
}

// No execute bit to resolve by on Windows (windows-build, W8; plan
// decision): no generator binary, no generators, until a later module
// spawns one.
#[cfg(not(unix))]
pub(super) fn resolve_generator_binary(
    _spawn_path: Option<&str>,
    _program: &str,
) -> Option<PathBuf> {
    None
}

/// The generator deadline (suggest-generators spec, ruled): five
/// seconds, then kill, then silence — a hung generator is never the
/// prompt's problem and never a user-visible error.
const GENERATOR_DEADLINE: Duration = Duration::from_secs(5);

/// One cache key: which DropTerm-owned argv, in which cwd — the
/// (argv, cwd) the record's stale-while-revalidate rules key on.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct GenKey {
    argv: &'static [&'static str],
    cwd: PathBuf,
}

/// The engine-side mirror of the model's sets: `Arc` handles out of
/// the shared cache, cheap to hand the observation without holding
/// the lock.
pub(super) struct GenCached {
    pub(super) branches: Arc<[String]>,
    pub(super) tags: Arc<[String]>,
    pub(super) files: Arc<[String]>,
}

/// The runner's thread-shared state: the cache, the in-flight
/// revalidations, and the spawn counter — the no-spawn-on-typing
/// contract's own bookkeeping, test-read.
#[derive(Default)]
pub(super) struct GenShared {
    pub(super) cache: HashMap<GenKey, Arc<[String]>>,
    pub(super) in_flight: HashSet<GenKey>,
    pub(super) spawns: u64,
}

/// The generator runner (suggest-generators spec): engine-side
/// spawn, deadline, and stale-while-revalidate cache for the
/// model's generator sets. The cache serves whatever it holds the
/// instant an update asks — stale included — and revalidation
/// happens only on the ruled triggers (the menu's open moment and
/// the eligibility onset at spawn), never on the damage-driven
/// update path. Every failure is cached silence: a missing binary,
/// a non-repo cwd, a failing command, a hung command — all degrade
/// to the empty set (no TTL, no wall clock; a re-trigger refreshes,
/// serve-forever-until-revalidation being the ruled horizon).
pub(super) struct GeneratorRunner {
    /// The standing ssh gate, spawn truth: the tab's program is an
    /// allowlisted shell. An ineligible tab never spawns.
    eligible: bool,
    /// The spawn-time-resolved absolute git binary; `None` silences
    /// every spawn (no git on the tab's PATH).
    binary: Option<PathBuf>,
    /// The spawn-time HOME — the scrubbed env's one optional input.
    home: Option<String>,
    /// The wakeup channel: a landed fetch sends one `Wakeup` so the
    /// app drives the update that serves the fresh cache — without
    /// it, a landed fetch would wait on the user's next keystroke.
    wake: Option<(TabId, mpsc::UnboundedSender<(TabId, Event)>)>,
    /// The shared cache + in-flight set, written through by the
    /// worker threads and read by every update.
    shared: Arc<Mutex<GenShared>>,
}

/// Whether the generator worker may nudge the app on a landed
/// fetch. The gpui view-test suite turns this off: the nudge wakes
/// the event channel's receiver waker from a worker thread, and the
/// test scheduler treats any foreign-thread wake as nondeterminism,
/// aborting whichever test is mid-flight. The assertions poll the
/// cache directly, no pin reads the nudge, and the app never
/// touches the switch.
static GENERATOR_WAKEUPS_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

/// Silence the generator worker's landed-fetch wakeup — the gpui
/// view-test suite's accommodation (the owner's ruling,
/// 2026-11-28). See [`GENERATOR_WAKEUPS_ENABLED`].
pub fn suppress_generator_wakeups() {
    GENERATOR_WAKEUPS_ENABLED.store(false, std::sync::atomic::Ordering::Relaxed);
}

impl GeneratorRunner {
    /// The runner for a fresh terminal: spawn truth only — the
    /// shell gate, the resolved binary, the spawn HOME, and the
    /// wakeup channel. The generators run always (no toggle; the
    /// cache starts empty and nothing spawns until a trigger asks).
    pub(super) fn new(
        spawned_program: &str,
        spawn_path: Option<&str>,
        spawn_home: Option<&str>,
        tab_id: TabId,
        event_tx: mpsc::UnboundedSender<(TabId, Event)>,
    ) -> Self {
        Self {
            eligible: suggest::is_allowlisted_shell(spawned_program),
            binary: resolve_generator_binary(spawn_path, "git"),
            home: spawn_home.map(str::to_owned),
            wake: Some((tab_id, event_tx)),
            shared: Arc::new(Mutex::new(GenShared::default())),
        }
    }

    /// Locks the shared state, poison-recovered — a panicked worker
    /// must not take the tab's suggestions with it.
    fn lock(&self) -> std::sync::MutexGuard<'_, GenShared> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The cached sets for `cwd` — the observation's spawn-free
    /// read. `None` until the runner has cached anything for this
    /// cwd (no generator context), on an ineligible tab, or with no
    /// resolvable git; once any set is cached the three arrive
    /// whole, a set the cache lacks reading empty — an honest
    /// silence, not a missing context.
    pub(super) fn sets_for(&self, cwd: Option<&Path>) -> Option<GenCached> {
        if !self.eligible || self.binary.is_none() {
            return None;
        }
        let cwd = cwd?;
        let key = |argv: &'static [&'static str]| GenKey {
            argv,
            cwd: cwd.to_path_buf(),
        };
        let state = self.lock();
        let branches = state.cache.get(&key(GIT_BRANCHES)).cloned();
        let tags = state.cache.get(&key(GIT_TAGS)).cloned();
        let files = state.cache.get(&key(GIT_FILES)).cloned();
        if branches.is_none() && tags.is_none() && files.is_none() {
            return None;
        }
        let empty = || Arc::from(Vec::new());
        Some(GenCached {
            branches: branches.unwrap_or_else(empty),
            tags: tags.unwrap_or_else(empty),
            files: files.unwrap_or_else(empty),
        })
    }

    /// The revalidation trigger (suggest-generators spec): stale
    /// keeps serving while a worker per argv revalidates — skipped
    /// where one is already in flight (the SWR dedup). Menu-open
    /// and the eligibility onset call this; the damage-driven
    /// update path never does.
    pub(super) fn revalidate(&self, cwd: Option<&Path>) {
        if !self.eligible || self.binary.is_none() {
            return;
        }
        let Some(cwd) = cwd else {
            return;
        };
        for argv in [GIT_BRANCHES, GIT_TAGS, GIT_FILES] {
            let key = GenKey {
                argv,
                cwd: cwd.to_path_buf(),
            };
            let mut state = self.lock();
            if !state.in_flight.insert(key.clone()) {
                continue;
            }
            state.spawns += 1;
            drop(state);
            self.spawn_worker(key);
        }
    }

    /// One background revalidation: run the argv under the
    /// deadline, post-filter whatever came back (silence on any
    /// failure), cache it, retire the in-flight mark, and wake the
    /// app — the fresh set serves at the next update.
    fn spawn_worker(&self, key: GenKey) {
        let Some(binary) = self.binary.clone() else {
            return;
        };
        let command = generator_command(key.argv, &binary, &key.cwd, self.home.as_deref());
        let shared = Arc::clone(&self.shared);
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let names = run_under_deadline(command, GENERATOR_DEADLINE)
                .map(|output| post_filter_names(&output, generator_extract(key.argv)))
                .unwrap_or_default();
            let mut state = shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.cache.insert(key.clone(), Arc::from(names));
            state.in_flight.remove(&key);
            drop(state);
            // The landed-fetch wakeup: one nudge so the app drives
            // the update that serves the fresh cache (a dying tab's
            // closed channel drops it silently). The view-test
            // suite's suppression switch sits below — the send wakes
            // the channel's receiver waker from this worker thread,
            // and a gpui test scheduler treats any foreign-thread
            // wake as nondeterminism, aborting whichever test is
            // mid-flight (three distinct view tests hit across four
            // full-suite runs after the suggest-parity fold; the
            // owner's ruling, 2026-11-28).
            if GENERATOR_WAKEUPS_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
                && let Some((tab_id, tx)) = wake
            {
                let _ = tx.send((tab_id, Event::Wakeup));
            }
        });
    }

    /// The shared state, for the engine pins — test-only reads of
    /// the spawn counter and the cache bookkeeping.
    #[cfg(test)]
    pub(super) fn lock_generator_state(&self) -> std::sync::MutexGuard<'_, GenShared> {
        self.lock()
    }
}

/// Which post-filter carve an argv's output takes: the branch
/// template's `|`-field, the bare tag name, or the porcelain path.
fn generator_extract(argv: &[&str]) -> fn(&str) -> Option<&str> {
    if argv == GIT_BRANCHES {
        branch_name
    } else if argv == GIT_TAGS {
        tag_name
    } else {
        status_path
    }
}

/// One spawn under the deadline (suggest-generators spec): a worker
/// thread drains the child's stdout and waits it while the caller
/// holds the `recv_timeout`; expiry SIGKILLs the child and discards
/// everything. Every failure is `None` — a missing binary, a spawn
/// error, a non-zero exit, a timeout, a non-UTF-8 pipe — never an
/// error surface.
pub(super) fn run_under_deadline(
    mut command: std::process::Command,
    deadline: Duration,
) -> Option<String> {
    use std::io::Read;

    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn().ok()?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        // Drain before waiting: a chatty child's full pipe would
        // otherwise deadlock the wait itself.
        let mut stdout = String::new();
        if let Some(mut pipe) = child.stdout.take() {
            let _ = pipe.read_to_string(&mut stdout);
        }
        let status = child.wait();
        let _ = tx.send((stdout, status.ok()));
    });
    match rx.recv_timeout(deadline) {
        Ok((stdout, Some(status))) if status.success() => Some(stdout),
        _ => {
            // The hard timeout: kill, reap, discard — silence.
            // SAFETY: libc::kill signals a pid this process owns.
            // The waiter sends only after wait() reaps the child, so
            // a timed-out recv means the child was unreaped when the
            // window opened; the microsecond gap between a reaping
            // wait() and its send would additionally require
            // immediate pid reuse, which Linux's sequential pid
            // allocation makes effectively unreachable.
            #[cfg(unix)]
            unsafe {
                libc::kill(i32::try_from(pid).unwrap_or(-1), libc::SIGKILL)
            };
            // Windows has no SIGKILL (windows-build): taskkill ends the
            // generator and, with /T, its children; its status is
            // ignored, as the kill's is — silence.
            #[cfg(not(unix))]
            {
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            let _ = waiter.join();
            None
        }
    }
}
