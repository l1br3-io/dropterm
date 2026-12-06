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

//! What the status band reads: the foreground process, the ssh stand-in, the shell's reports, the command timer.

use super::{Duration, Instant, PathBuf, PromptZone, Terminal, fs};

/// Whether a process group other than the shell's holds this
/// terminal's foreground — kitty's check (close-confirm criterion 2):
/// `tcgetpgrp` on a dup of the PTY master against the shell's own
/// process group. `None` inputs and any syscall failure read as
/// `false` — the check fails open, never trapping a tab behind its
/// own confirmation (criterion 7). Non-unix reads `false` too: the
/// master handle is only captured on unix. The pgrp gate itself is
/// POSIX, not Linux (macos-process decision 1), so it runs on every
/// unix target. Gone from the Windows lib target, where its one
/// caller (`Terminal::foreground_child_running`'s non-Windows arm) is
/// cfg'd out and the function would hang dead; present in test builds
/// for the unix pins, the same shape [`zone_is_running`] takes.
#[cfg(any(not(target_os = "windows"), test))]
pub fn foreground_child_running(master: Option<&std::fs::File>, shell_pid: Option<u32>) -> bool {
    let (Some(master), Some(shell_pid)) = (master, shell_pid) else {
        return false;
    };

    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;

        // SAFETY: both calls read kernel pty/process state only;
        // neither touches caller memory.
        let fg = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };
        let shell_pgrp = i32::try_from(shell_pid).map_or(-1, |pid| unsafe { libc::getpgid(pid) });
        fg > 0 && shell_pgrp > 0 && fg != shell_pgrp
    }

    #[cfg(not(unix))]
    {
        let _ = (master, shell_pid);
        false
    }
}

/// Whether the shell's own marks say a command is running
/// (windows-powershell, P39): the prompt zone, `InCommand` alone —
/// the zone the marks set is the only "is a command running"
/// Windows has, so the arm reads it and never a process. A shell
/// that never reported is `Unfed` and never running (P12). Exists
/// for Linux test builds too: the pure pin runs here; the Windows
/// arm of [`Terminal::foreground_child_running`] reads it there.
#[cfg(any(target_os = "windows", test))]
pub(super) fn zone_is_running(zone: PromptZone) -> bool {
    zone == PromptZone::InCommand
}

/// The foreground process group's name — the per-OS comm read
/// (`/proc/<fg-pgid>/comm` on Linux, `proc_pidpath`'s basename on
/// macOS) — for the status band's process segment (status-bar
/// spec). `None` whenever the shell itself owns the foreground
/// (idle), the inputs are missing, or the read fails (a group
/// leader that already exited, a non-unix target): the band's
/// honest fallback is the recorded shell's basename, never a blank
/// or stale name.
pub fn foreground_process_name(
    master: Option<&std::fs::File>,
    shell_pid: Option<u32>,
) -> Option<String> {
    let (Some(master), Some(shell_pid)) = (master, shell_pid) else {
        return None;
    };

    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;

        // SAFETY: both calls read kernel pty/process state only;
        // neither touches caller memory.
        let fg = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };
        let shell_pgrp = i32::try_from(shell_pid).map_or(-1, |pid| unsafe { libc::getpgid(pid) });
        (fg > 0 && shell_pgrp > 0 && fg != shell_pgrp)
            .then(|| read_comm(fg))
            .flatten()
    }

    #[cfg(not(unix))]
    {
        let _ = (master, shell_pid);
        None
    }
}

/// `/proc/<pid>/comm`, trimmed — the kernel's own name for the
/// process (15 chars at most by construction). An unreadable or
/// empty entry reads `None`: the band's fallback, never a guess.
#[cfg(target_os = "linux")]
pub(super) fn read_comm(pid: i32) -> Option<String> {
    let raw = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The macOS arm of the comm read: the executable path's basename
/// via `proc_pidpath` — the kernel's own name for the process, the
/// `/proc/<pid>/comm` twin. An unreadable or empty entry reads
/// `None`: the band's fallback, never a guess.
#[cfg(target_os = "macos")]
pub(super) fn read_comm(pid: i32) -> Option<String> {
    let mut buffer = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: proc_pidpath reads kernel process state and writes at
    // most the passed buffer size into our buffer.
    let len = unsafe {
        libc::proc_pidpath(
            pid,
            buffer.as_mut_ptr().cast(),
            u32::try_from(buffer.len()).expect("the path buffer is the 4096-byte ceiling"),
        )
    };
    if len <= 0 {
        return None;
    }
    // The returned length may or may not carry the trailing NUL —
    // the first NUL inside it bounds the path either way.
    let bytes = &buffer[..usize::try_from(len).ok()?];
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let path = std::str::from_utf8(&bytes[..end]).ok()?;
    let name = path.rsplit('/').next().unwrap_or(path);
    (!name.is_empty()).then(|| name.to_string())
}

/// The Windows arm: neither `/proc/<pid>/comm` nor `proc_pidpath`
/// exists there — always `None`, the band's own fallback (the
/// engine never boots on Windows today; `windows-boot` revisits if
/// a comm source lands).
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", test)),
    expect(
        dead_code,
        reason = "the engine never boots on Windows today; the arm keeps read_comm total (windows-boot revisits if a comm source lands)"
    )
)]
pub(super) fn read_comm(_pid: i32) -> Option<String> {
    None
}

/// The ssh stand-in's destination token (status-remote spec): the
/// foreground group's NUL-split argv through [`ssh_destination`],
/// read only when the group's own comm is `ssh` (any other comm
/// never reaches the argv read). `None` whenever the shell owns the
/// foreground, the inputs are missing, or the argv is unreadable,
/// non-UTF-8, or unparseable: the band keeps today's local path,
/// never a wrong host.
pub fn foreground_ssh_destination(
    master: Option<&std::fs::File>,
    shell_pid: Option<u32>,
) -> Option<String> {
    let (Some(master), Some(shell_pid)) = (master, shell_pid) else {
        return None;
    };

    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;

        // SAFETY: both calls read kernel pty/process state only;
        // neither touches caller memory.
        let fg = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };
        let shell_pgrp = i32::try_from(shell_pid).map_or(-1, |pid| unsafe { libc::getpgid(pid) });
        (fg > 0 && shell_pgrp > 0 && fg != shell_pgrp)
            .then(|| read_ssh_destination(fg))
            .flatten()
    }

    #[cfg(not(unix))]
    {
        let _ = (master, shell_pid);
        None
    }
}

/// `/proc/<pid>/cmdline` as the ssh stand-in's source (status-remote
/// spec): the process's own comm must read `ssh` before the cmdline
/// is touched — the getter's gate, so a non-ssh foreground never
/// pays (or risks) the read. The NUL-split argv goes to the pure
/// parser ([`ssh_destination`]); strict UTF-8,
/// and anything unreadable or unparseable reads `None` — the local
/// path stands, never a guessed host.
#[cfg(target_os = "linux")]
fn read_ssh_destination(pid: i32) -> Option<String> {
    if read_comm(pid).as_deref() != Some("ssh") {
        return None;
    }
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    // The comm gate and this read are not atomic: an ssh that
    // exited in between can hand a recycled pid's argv to the
    // parser — an unrelated process's operands. The re-check
    // certifies the read before anything parses it, so the worst
    // case stays the ruled degrade (the local path), never a
    // wrong host.
    if read_comm(pid).as_deref() != Some("ssh") {
        return None;
    }
    // cmdline is NUL-separated with a trailing NUL; the bytes are
    // another process's own — strict UTF-8, degrading on anything
    // else rather than rendering a half-read token.
    let text = String::from_utf8(raw).ok()?;
    let argv: Vec<&str> = text.split('\0').filter(|token| !token.is_empty()).collect();
    ssh_destination(&argv)
}

/// The macOS arm of the ssh destination read: the comm gate
/// (basename of `proc_pidpath`) before and after the argv read —
/// the same pid-recycling guard as the Linux arm — around
/// `KERN_PROCARGS2`'s argv through the pure parser
/// ([`ssh_destination`]). Anything unreadable or unparseable reads
/// `None`: the local path stands, never a wrong host.
#[cfg(target_os = "macos")]
fn read_ssh_destination(pid: i32) -> Option<String> {
    if read_comm(pid).as_deref() != Some("ssh") {
        return None;
    }
    let argv = read_cmdline_argv(pid)?;
    // The comm gate and this read are not atomic: a process that
    // exited in between can hand a recycled pid's argv to the
    // parser — the re-check certifies the read before anything
    // parses it, so the worst case stays the ruled degrade (the
    // local path), never a wrong host.
    if read_comm(pid).as_deref() != Some("ssh") {
        return None;
    }
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    ssh_destination(&argv)
}

/// `KERN_PROCARGS2`'s NUL-split argv — the macOS twin of
/// `/proc/<pid>/cmdline`. The buffer (ps's own documented layout):
/// a native-int `argc`, the saved `exec_path` string, a run of NUL
/// padding, then that many NUL-terminated argv strings with the
/// environment packed after — the parse skips the `exec_path` and
/// padding exactly as ps does, so `argc` bounds it before the env.
/// Strict UTF-8 per token; `None` on any failure or malformed
/// layout.
#[cfg(target_os = "macos")]
#[expect(
    clippy::similar_names,
    reason = "argc/argv are the kernel layout's own names"
)]
fn read_cmdline_argv(pid: i32) -> Option<Vec<String>> {
    // macOS's ARG_MAX — the ceiling on one process's argv+env, so
    // the size probe can never make an unbounded allocation.
    const MAX_ARG_BYTES: usize = 1024 * 1024;

    let mut mib: [libc::c_int; 3] = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size: libc::size_t = 0;
    // SAFETY: the size probe reads kernel process state only and
    // writes one size_t into ours; both pointers are valid for
    // their lengths.
    if unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            libc::c_uint::try_from(mib.len()).expect("the mib holds three ints"),
            std::ptr::null_mut(),
            std::ptr::addr_of_mut!(size),
            std::ptr::null_mut(),
            0,
        )
    } != 0
    {
        return None;
    }
    if size == 0 || size > MAX_ARG_BYTES {
        return None;
    }
    let mut buffer = vec![0u8; size];
    // SAFETY: the read writes at most the probed size into our
    // buffer and updates the size to the bytes actually written.
    if unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            libc::c_uint::try_from(mib.len()).expect("the mib holds three ints"),
            buffer.as_mut_ptr().cast(),
            std::ptr::addr_of_mut!(size),
            std::ptr::null_mut(),
            0,
        )
    } != 0
    {
        return None;
    }
    buffer.truncate(size);
    let argc = usize::try_from(libc::c_int::from_ne_bytes(*buffer.first_chunk()?)).ok()?;
    if argc == 0 {
        return None;
    }

    // Skip the saved exec_path (the first string), then the NUL
    // padding run before argv[0] — ps's own two skip loops.
    let mut offset = std::mem::size_of::<libc::c_int>();
    let exec_end = buffer.get(offset..)?.iter().position(|&b| b == 0)?;
    offset += exec_end + 1;
    while buffer.get(offset).is_some_and(|&b| b == 0) {
        offset += 1;
    }

    let mut argv = Vec::with_capacity(argc);
    while argv.len() < argc {
        let rest = buffer.get(offset..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        if end == 0 {
            // An empty slot inside argv — a malformed layout, not a
            // token any parse should stand on.
            return None;
        }
        argv.push(String::from_utf8(rest[..end].to_vec()).ok()?);
        offset += end + 1;
    }
    Some(argv)
}

// --- the command timer (command-lifecycle spec) ---

/// The command timer's edge model (command-lifecycle spec): pure
/// over the foreground diff `Terminal::update` already computes. A
/// start sets `started_at` only when the diff witnessed the
/// idle→running crossing — a timer born mid-run never learns that
/// command's start, so it never reports a duration for it. A finish
/// freezes the elapsed as the last command's duration; the next
/// start clears the freeze. (Moved from the frontend's status bar by
/// the shared-core spec: the engine is its only consumer.)
#[derive(Default)]
pub struct CommandTimer {
    /// The last observed foreground state — `None` until the first
    /// observation, so a timer born mid-run knows its start went
    /// unwitnessed.
    last_foreground: Option<bool>,
    /// The running command's witnessed start.
    started_at: Option<Instant>,
    /// The last finished command's duration, until the next start.
    frozen: Option<Duration>,
    /// The last finished command's exit code, until the next start —
    /// the shell's own 133;D report, never a guess (status-exit
    /// spec). `None` is both the absent fact (no shell integration)
    /// and success: code 0 is the unmarked default. Set regardless of
    /// whether the start was witnessed — the verdict needs no start,
    /// only the finish's own report.
    last_exit: Option<u32>,
}

impl CommandTimer {
    /// One update's observation. `foreground` is the honesty input:
    /// the engine's own kernel truth at `update()` entry, not a
    /// guess; consecutive same-state observations are no-ops.
    pub fn step(&mut self, foreground: bool, now: Instant) {
        match (self.last_foreground, foreground) {
            // The witnessed idle→running crossing: the start.
            (Some(false), true) => {
                self.started_at = Some(now);
                self.frozen = None;
                // One rule for both facts: the next command's start
                // retires the previous verdict with the freeze.
                self.last_exit = None;
            }
            // The witnessed running→idle crossing: freeze the
            // elapsed of a witnessed start — an unwitnessed one has
            // no duration to freeze (the both-edges honesty rule).
            (Some(true), false) => {
                if let Some(start) = self.started_at.take() {
                    self.frozen = Some(now.saturating_duration_since(start));
                }
            }
            // A first observation, or a same-state repeat: no edge.
            _ => {}
        }
        self.last_foreground = Some(foreground);
    }

    /// The running command's elapsed, only while a witnessed start
    /// runs — `None` for a command whose start went unwitnessed.
    pub fn live_elapsed(&self, now: Instant) -> Option<Duration> {
        self.started_at
            .map(|start| now.saturating_duration_since(start))
    }

    /// The last finished command's duration, until the next start.
    pub fn last_duration(&self) -> Option<Duration> {
        self.frozen
    }

    /// Records the shell's own verdict for the finished command
    /// (OSC 133;D): verbatim, except success (code 0) normalizes to
    /// `None` — the unmarked default.
    pub fn note_exit(&mut self, code: u32) {
        self.last_exit = (code != 0).then_some(code);
    }

    /// The last finished command's exit code, until the next start.
    pub fn last_exit(&self) -> Option<u32> {
        self.last_exit
    }
}

/// The shell's own cwd report (osc7-cwd spec): an OSC 7 payload,
/// parsed. `host` is `None` for an empty host (the local case);
/// the path is percent-decoded and keeps its leading slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedCwd {
    pub host: Option<String>,
    pub path: String,
}

/// The standing states of an OSC 9;4 progress report
/// (osc94-progress spec). State 0 is not one of them — it clears
/// the report; the fork's parse guard already refuses anything
/// past 4, so the enum needs no more members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressState {
    InProgress,
    Error,
    Indeterminate,
    Paused,
}

/// The progress decay window (osc94-progress spec): a standing
/// OSC 9;4 report expires this long after its last refresh, so a
/// reporter that dies mid-command cannot leave its last number
/// lying — Ghostty's own hardcoding, the record's inherited rule.
/// Fixed, no knob (OQ-2).
const PROGRESS_DECAY: Duration = Duration::from_secs(15);

/// A standing OSC 9;4 progress report (osc94-progress spec): the
/// reporter's state, the last value it gave (a percent 0–100,
/// inherited when a report omits its own — the protocol's
/// leave-unchanged rule), and the instant of the last refresh —
/// the decay clock's anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportedProgress {
    pub state: ProgressState,
    pub value: Option<u8>,
    /// The decay anchor — engine policy, read through
    /// [`Terminal::progress_decay_deadline`]; crate-visible only so
    /// the band's headless fixtures can stand a report.
    pub refreshed_at: Instant,
}

impl ReportedProgress {
    /// One report applied to the standing state: state 0 clears
    /// (the protocol's own invalidation, whatever value rides it);
    /// any other state stands, a report that omits its value keeps
    /// the standing one, and every report re-anchors the decay
    /// clock. States past the fork's 0–4 guard are ignored whole —
    /// unreachable here, and still not a guess.
    pub(super) fn apply(
        standing: Option<Self>,
        state: u8,
        value: Option<u8>,
        now: Instant,
    ) -> Option<Self> {
        let state = match state {
            0 => return None,
            1 => ProgressState::InProgress,
            2 => ProgressState::Error,
            3 => ProgressState::Indeterminate,
            4 => ProgressState::Paused,
            _ => return standing,
        };
        Some(Self {
            state,
            value: value.or(standing.and_then(|standing| standing.value)),
            refreshed_at: now,
        })
    }

    /// Whether [`PROGRESS_DECAY`] has passed since the last
    /// refresh — the decay death's truth.
    pub(super) fn expired(&self, now: Instant) -> bool {
        now >= self.refreshed_at + PROGRESS_DECAY
    }
}

/// The program's own status states (OSC 7501, osc7501-status spec):
/// the protocol's five reportable states. `clear` is not one of
/// them — it clears the record rather than standing as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

/// The OSC 7501 body cap (osc7501-status spec, the `REPORTED_CWD_MAX`
/// hardening precedent): a body past 4 KiB is not a status worth
/// parsing — reject whole, never truncate, and never disturb a
/// standing record with one.
const PROGRAM_STATUS_MAX: usize = 4096;

/// A standing OSC 7501 root-record report (osc7501-status spec): the
/// program's own status — `blocked` and `error` tint the disc
/// `attention` — with its optional progress percent 0–100. Child
/// records never reach the seat (root-only: one disc, one name seat,
/// the program's own summary); `app`, `title`, `msg`, and `kind` are
/// consumed by nothing — ignored by design, named in the docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramStatus {
    pub state: ProgramState,
    pub progress: Option<u8>,
}

impl ProgramStatus {
    /// One report applied to the standing record, the protocol's own
    /// grammar: pairs split on `:`; unknown keys ignored (the
    /// protocol's extension path); malformed pairs skipped; a
    /// repeated key's last value winning. Each report replaces its
    /// record completely — an omitted key vanishes, no inheritance.
    /// A report carrying an `id` is a child record and is ignored
    /// whole (root-only), including an id'd `clear`; the root
    /// `state=clear` removes the standing record. A missing or
    /// unrecognized `state` discards the report whole — a mangled
    /// report never disturbs a standing truth.
    pub(super) fn apply(standing: Option<Self>, body: &str) -> Option<Self> {
        if body.len() > PROGRAM_STATUS_MAX {
            return standing;
        }
        let mut state: Option<ProgramState> = None;
        let mut clear = false;
        let mut progress: Option<Option<u8>> = None;
        let mut id = false;
        for pair in body.split(':') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            match key {
                "state" => match value {
                    "idle" => {
                        state = Some(ProgramState::Idle);
                        clear = false;
                    }
                    "working" => {
                        state = Some(ProgramState::Working);
                        clear = false;
                    }
                    "done" => {
                        state = Some(ProgramState::Done);
                        clear = false;
                    }
                    "blocked" => {
                        state = Some(ProgramState::Blocked);
                        clear = false;
                    }
                    "error" => {
                        state = Some(ProgramState::Error);
                        clear = false;
                    }
                    "clear" => {
                        clear = true;
                        state = None;
                    }
                    // The protocol's one required key, unrecognized:
                    // the whole report discards.
                    _ => return standing,
                },
                "progress" => {
                    progress = Some(value.parse::<u8>().ok().filter(|&percent| percent <= 100));
                }
                // An `id` marks a child record — not the band's
                // narrator, whatever else the report carries.
                "id" => id = true,
                // Unknown keys MUST be ignored: the protocol's
                // extension path, and the seat for the
                // ignored-by-design set (`app`, `kind`, `title`,
                // `msg`).
                _ => {}
            }
        }
        if id {
            return standing;
        }
        if clear {
            return None;
        }
        let Some(state) = state else {
            return standing;
        };
        Some(Self {
            state,
            progress: progress.flatten(),
        })
    }
}

/// The OSC 7 payload cap (osc7-cwd spec, /ship hardening): a cwd
/// past 4 KiB is not a cwd worth narrating — and an unbounded
/// payload is a `cat`-away UI stall, its whole length text-shaped
/// on every band layout — so over-long reports reject whole, never
/// truncate.
const REPORTED_CWD_MAX: usize = 4096;

impl ReportedCwd {
    /// Parse an OSC 7 payload — `file://[host]/path`. Everything
    /// else (another scheme, a missing path, an escape that is not
    /// exactly two hex digits, a decode that is not UTF-8, a control
    /// or bidirectional character re-admitted by an escape, or a
    /// payload beyond [`REPORTED_CWD_MAX`]) is rejected: a mangled
    /// report never replaces a live truth.
    pub fn parse(url: &str) -> Option<Self> {
        if url.len() > REPORTED_CWD_MAX {
            return None;
        }
        let rest = url.strip_prefix("file://")?;
        let slash = rest.find('/')?;
        let host = percent_decode(&rest[..slash])?;
        let path = percent_decode(&rest[slash..])?;
        Some(Self {
            host: (!host.is_empty()).then_some(host),
            path,
        })
    }

    /// Whether the report names a host other than ours (osc7-cwd
    /// spec): an empty host is local by convention; a named host is
    /// local exactly when it names ours — case-insensitively, the
    /// DNS rule. Without a local name to compare against
    /// (`None` — the hostname read failed), a named host is taken
    /// at its word: remote.
    pub fn names_remote_host(&self, local: Option<&str>) -> bool {
        match (&self.host, local) {
            (None, _) => false,
            (Some(host), Some(ours)) => !host.eq_ignore_ascii_case(ours),
            (Some(_), None) => true,
        }
    }

    /// The Windows form of a reported path (windows-powershell, P44):
    /// a report that starts with `/`, a drive letter, and a colon
    /// drops its slash and writes the rest with backslashes
    /// (`/C:/Users/x` becomes `C:\Users\x`); every other path is
    /// returned as it is, so a WSL tab's Linux path survives for its
    /// module. Exists for Linux test builds too: the pure pin runs
    /// here; the Windows arm of [`Terminal::working_directory`] reads
    /// it there.
    #[cfg(any(target_os = "windows", test))]
    pub(super) fn windows_form(path: &str) -> String {
        let bytes = path.as_bytes();
        if bytes.len() >= 3
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
        {
            format!("{}{}", &path[1..2], path[2..].replace('/', "\\"))
        } else {
            path.to_owned()
        }
    }
}

/// Percent-decode a URL segment (`%41` → `A`); an escape must be
/// exactly two hex digits (a `+` sign is not one, whatever
/// `from_str_radix` says), a decode that is not UTF-8 rejects
/// whole, and so does any character that can only be there to
/// mislead — see [`is_invisible`].
fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = input.get(i + 1..i + 3)?;
                let [hi, lo] = hex.as_bytes() else {
                    return None;
                };
                if !hi.is_ascii_hexdigit() || !lo.is_ascii_hexdigit() {
                    return None;
                }
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    let decoded = String::from_utf8(out).ok()?;
    (!decoded.chars().any(is_invisible)).then_some(decoded)
}

/// Whether a character can only be there to mislead: a control
/// character (vte's OSC layer strips these raw, so an escape
/// re-admitting one is a payload lying about being text) or a
/// bidirectional override / zero-width mark (the invisible spoof
/// class the band's plain text owes no trust to). A report carrying
/// one rejects whole.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{FEFF}')
}

/// The ssh command's destination token (status-remote spec): the
/// last argument that is neither an option nor a value an option
/// consumed — `ssh -p 2222 box`, `ssh -i key git@host`, and
/// `ssh host -W %h:%p` all yield their host token, because the
/// value-taking options' arguments are skipped and a bare `--`
/// ends the option walk. `None` when nothing survives: the local
/// path stands, never a wrong host. Pure argv parsing, shared by
/// every platform's [`read_ssh_destination`] arm (Linux reads
/// `/proc/<pid>/cmdline`, macOS reads `KERN_PROCARGS2`).
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn ssh_destination(argv: &[&str]) -> Option<String> {
    /// The short options whose *separate* next argument is a value,
    /// not an operand — ssh(1)'s own consuming set (the 9.6 usage
    /// line: every option that names what follows it). Attached
    /// spellings (`-p2222`) and bundles (`-vA`) carry their values
    /// inside or take none: the token itself is the option either
    /// way, and only the exact single-letter spellings consume.
    const VALUE_SHORTS: [char; 22] = [
        'B', 'b', 'c', 'D', 'E', 'e', 'F', 'I', 'i', 'J', 'L', 'l', 'm', 'O', 'o', 'P', 'p', 'Q',
        'R', 'S', 'W', 'w',
    ];

    let mut destination = None;
    let mut consume_next = false;
    let mut options_done = false;
    for &token in argv.iter().skip(1) {
        if consume_next {
            consume_next = false;
            continue;
        }
        if !options_done && token.starts_with("--") {
            if token == "--" {
                options_done = true;
            } else if token.contains('=') {
                // `--name=value` carries its value inside.
            } else {
                // A bare long form consumes what follows: this ssh
                // (9.6) has no long spellings, and 9.8's flag-forms
                // are unknown from here — consuming is the
                // degrade-safe bias, because an uncertifiable value
                // must never be shown as the host.
                consume_next = true;
            }
            continue;
        }
        if !options_done && token.starts_with('-') {
            consume_next = token
                .strip_prefix('-')
                .filter(|rest| rest.chars().count() == 1)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|flag| VALUE_SHORTS.contains(&flag));
            continue;
        }
        destination = Some(token.to_string());
    }
    destination
}

impl Terminal {
    pub fn working_directory(&self) -> Option<PathBuf> {
        #[cfg(target_os = "linux")]
        {
            let shell_pid = self.shell_pid?;
            fs::read_link(format!("/proc/{shell_pid}/cwd")).ok()
        }

        #[cfg(target_os = "macos")]
        {
            let pid = i32::try_from(self.shell_pid?).ok()?;
            let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
            // SAFETY: proc_pidinfo reads kernel process state and
            // writes at most sizeof(proc_vnodepathinfo) bytes into
            // our zeroed struct.
            let written = unsafe {
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDVNODEPATHINFO,
                    0,
                    std::ptr::addr_of_mut!(info).cast(),
                    libc::c_int::try_from(std::mem::size_of::<libc::proc_vnodepathinfo>())
                        .expect("the vnodepathinfo struct fits c_int bytes"),
                )
            };
            if usize::try_from(written).ok()? != std::mem::size_of::<libc::proc_vnodepathinfo>() {
                return None;
            }
            // pvi_cdir carries the current directory's own path, a
            // NUL-terminated MAXPATHLEN buffer (libc models it as
            // nested c_char arrays); an empty first byte reads as no
            // cwd — a deleted directory — same as read_link failing.
            let chars = info.pvi_cdir.vip_path.iter().flatten();
            #[expect(
                clippy::cast_sign_loss,
                reason = "a path byte above 127 is negative as c_char; the cast is the bit-faithful u8"
            )]
            let bytes: Vec<u8> = chars.map_while(|&c| (c != 0).then_some(c as u8)).collect();
            (!bytes.is_empty())
                .then(|| String::from_utf8(bytes).ok())
                .flatten()
                .map(PathBuf::from)
        }

        // The folder on Windows is the report, in Windows form
        // (windows-powershell, P40): the shell's own OSC 7 through
        // [`ReportedCwd::windows_form`]. Nothing reported is `None`
        // (P12), as on every other non-unix system below.
        #[cfg(target_os = "windows")]
        {
            self.reported_cwd
                .as_ref()
                .map(|report| PathBuf::from(ReportedCwd::windows_form(&report.path)))
        }

        #[cfg(not(any(unix, target_os = "windows")))]
        {
            None
        }
    }

    /// Whether a process group other than this terminal's shell holds
    /// the PTY foreground (close-confirm criterion 2) — the "a process
    /// is running" signal, read lazily off the dup'd master handle and
    /// the recorded shell pid. Fails open (criterion 7): a missing
    /// handle or unreadable state reads as "no process". Windows
    /// answers the shell's own marks through the prompt zone instead
    /// (windows-powershell, P39) — the zone rule is the only "a
    /// command is running" Windows has, and never a process read.
    pub fn foreground_child_running(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            zone_is_running(self.prompt_zone)
        }

        #[cfg(not(target_os = "windows"))]
        {
            foreground_child_running(self.master_fd.as_ref(), self.shell_pid)
        }
    }

    /// The shell this terminal's PTY was spawned as (the pid recorded
    /// at construction, `None` where the platform withholds one) —
    /// the RAM watch's children feed (ram-telemetry): one bounded
    /// status read per pane's pid, no `/proc` scanning.
    pub fn shell_pid(&self) -> Option<u32> {
        self.shell_pid
    }

    /// The foreground process group's name for the status band:
    /// [`foreground_process_name`] over this terminal's dup'd master
    /// and recorded shell pid — `None` reads idle/unreadable, and the
    /// band falls back to the recorded shell's basename.
    pub fn foreground_process_name(&self) -> Option<String> {
        foreground_process_name(self.master_fd.as_ref(), self.shell_pid)
    }

    /// The ssh stand-in's destination token for the status band's
    /// path seat (status-remote spec): [`foreground_ssh_destination`]
    /// over this terminal's dup'd master and recorded shell pid —
    /// `None` reads idle, non-ssh, or unparseable, and the band
    /// keeps the local path.
    pub fn ssh_destination(&self) -> Option<String> {
        foreground_ssh_destination(self.master_fd.as_ref(), self.shell_pid)
    }

    /// The running command's state (command-lifecycle spec): whether
    /// a foreground child holds the PTY — the engine's cached kernel
    /// truth from the last update, no syscall here — and its live
    /// elapsed when the timer witnessed the start. A command born
    /// mid-observation runs with no elapsed: the both-edges honesty
    /// rule, never a guessed duration.
    pub fn command_live(&self) -> (bool, Option<Duration>) {
        (
            self.last_foreground_child,
            self.timer.live_elapsed(Instant::now()),
        )
    }

    /// The last finished command's duration (command-lifecycle
    /// spec), served until the next command starts (OQ-5).
    pub fn command_frozen(&self) -> Option<Duration> {
        self.timer.last_duration()
    }

    /// Records the shell's prompt-start mark (shell-integration
    /// spec): the OSC 133;A report forwarded from the event surface —
    /// the shell is about to print its prompt, so the zone flips to
    /// `InPrompt` and the rich-input gate may claim without any
    /// grid-read. The mark is a fresh-prompt moment too (autosuggest
    /// spec): it arms the anchor's latch, so a prompt that changed
    /// with no foreground child — `cd` under a cwd-following PS1, a
    /// sourced venv's activate — re-anchors at the line the shell is
    /// about to print, where the finish edge alone left the old
    /// prompt standing as the anchor and every overlay silent until
    /// the next external command finished (the owner's 2026-11-29
    /// report).
    pub fn note_prompt_start(&mut self) {
        self.prompt_zone = PromptZone::InPrompt;
        self.prompt_latch.arm();
    }

    /// Records the shell's command-start mark (shell-integration
    /// spec): the OSC 133;C report forwarded from the event surface —
    /// the entered command is running, so the zone flips to
    /// `InCommand` and the integration arm stands aside to the
    /// grid-read. The prompt is over: a fresh-prompt moment still
    /// standing is spent here.
    pub fn note_command_start(&mut self) {
        self.prompt_zone = PromptZone::InCommand;
        self.prompt_latch.disarm();
    }

    /// The shell's prompt zone (shell-integration spec) — the marks'
    /// state as the prompt-detection gate reads it.
    pub fn prompt_zone(&self) -> PromptZone {
        self.prompt_zone
    }

    /// Records the shell's own verdict for the finished command
    /// (status-exit spec): the OSC 133;D report forwarded from the
    /// event surface, held by the command timer on the frozen pair's
    /// lifecycle — cleared by the next witnessed start, never guessed.
    pub fn note_prompt_exit(&mut self, code: u32) {
        self.timer.note_exit(code);
    }

    /// The last finished command's exit code (status-exit spec): the
    /// shell's own 133;D report — success and absent facts both read
    /// `None` — served until the next command starts.
    pub fn command_exit(&self) -> Option<u32> {
        self.timer.last_exit()
    }

    /// Records the shell's own cwd report (osc7-cwd spec): the OSC 7
    /// payload forwarded from the event surface. A malformed report
    /// is ignored whole — it never disturbs a standing one; a valid
    /// report replaces whatever stood.
    pub fn note_current_directory(&mut self, url: &str) {
        if let Some(report) = ReportedCwd::parse(url) {
            self.reported_cwd = Some(report);
        }
    }

    /// The shell's own cwd report (osc7-cwd spec), served until the
    /// next report or the terminal's death — the path seat's
    /// authoritative source, never a guess.
    pub fn reported_cwd(&self) -> Option<ReportedCwd> {
        self.reported_cwd.clone()
    }

    /// Records the running command's own progress report
    /// (osc94-progress spec): the OSC 9;4 payload forwarded from
    /// the event surface. State 0 clears; a report that omits its
    /// value keeps the standing one; every report re-anchors the
    /// decay clock.
    pub fn note_progress_report(&mut self, state: u8, value: Option<u8>) {
        self.reported_progress =
            ReportedProgress::apply(self.reported_progress, state, value, Instant::now());
    }

    /// The standing progress report (osc94-progress spec), until
    /// state 0, the foreground handoff, or the decay window clears
    /// it — never a guess.
    pub fn reported_progress(&self) -> Option<ReportedProgress> {
        self.reported_progress
    }

    /// The decay deadline of the standing progress report
    /// (osc94-progress spec): the instant it expires without a
    /// refresh — `None` when nothing stands. The app sleeps until
    /// this instant and then expires, so a dead reporter's last
    /// number never outlives its window.
    pub fn progress_decay_deadline(&self) -> Option<Instant> {
        self.reported_progress
            .map(|report| report.refreshed_at + PROGRESS_DECAY)
    }

    /// Expires the standing progress report if its decay window
    /// has passed (osc94-progress spec); a no-op before the
    /// deadline — an early fire caught a refreshed anchor.
    pub fn expire_progress(&mut self) {
        if self
            .reported_progress
            .is_some_and(|report| report.expired(Instant::now()))
        {
            self.reported_progress = None;
        }
    }

    /// Records the program's own status report (osc7501-status
    /// spec): the OSC 7501 body forwarded from the event surface.
    /// The protocol's grammar holds — the root record alone stands
    /// (id'd reports ignored), the root `state=clear` removes, each
    /// report replacing its record completely — and a mangled body
    /// never disturbs a standing one.
    pub fn note_program_status(&mut self, body: &str) {
        self.program_status = ProgramStatus::apply(self.program_status, body);
    }

    /// The standing program status report (osc7501-status spec),
    /// until the root `clear`, the foreground handoff (for
    /// `working`/`blocked` alone), a full reset, or the terminal's
    /// own death — never a guess.
    pub fn program_status(&self) -> Option<ProgramStatus> {
        self.program_status
    }

    /// The terminal was fully reset (osc7501-status spec): RIS
    /// removes every record — the fork's `FullReset` event's seat,
    /// clearing even the persistent `done`/`error` and the shell's
    /// prompt-zone marks (shell-integration spec: the reset wipes the
    /// marks the shell would have to re-emit).
    pub fn note_terminal_reset(&mut self) {
        self.program_status = None;
        self.prompt_zone = PromptZone::Unfed;
        self.prompt_latch.disarm();
    }

    /// Drains the finish latch once (command-lifecycle spec): the
    /// frozen duration of the most recently finished command,
    /// returned exactly once per finish — `command-notify`'s seam.
    /// The band's frozen display reads [`Self::command_frozen`] and
    /// is unaffected by the drain.
    pub fn take_command_finished(&mut self) -> Option<Duration> {
        self.command_finished.take()
    }

    /// Arms the missed-activity latch (status-activity spec): output
    /// landed on this tab while the surface was hidden. Called by
    /// the app's Wakeup handler for the active tab, gated on the
    /// hidden surface — never by anything inside the engine, whose
    /// own output writes must not arm their own mark.
    pub fn note_missed_activity(&mut self) {
        self.missed_activity.set(true);
    }

    /// Whether output landed while the surface was hidden and no
    /// interaction has acknowledged it since (status-activity spec)
    /// — the band's attention halo's fact. A pure read: the band
    /// samples it every refresh without draining it.
    pub fn missed_activity(&self) -> bool {
        self.missed_activity.get()
    }

    /// Clears the missed-activity latch — the acknowledgment itself
    /// (status-activity spec). The shared head of the three user
    /// touch funnels ([`Self::input_scroll`], [`Self::paste`],
    /// [`Self::scroll`]) and the widget's pane-press site: any input
    /// routed into the terminal pane is the user saying "seen".
    /// Internal engine writes ride [`Self::input_no_scroll`]
    /// directly, so they never masquerade as touches.
    pub fn clear_missed_activity(&self) {
        self.missed_activity.set(false);
    }
}
