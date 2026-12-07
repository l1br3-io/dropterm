// SPDX-License-Identifier: GPL-3.0-only

//! The tab model: identifiers, the [`Tab`] record, and pure tab-list
//! operations (insert/close/reorder/cycle with wrap, title fallback).
//!
//! The operations are kept free of iced types — and generic over the tab
//! payload, since they only reorder entries — so they stay unit-testable
//! headless, without a live [`Terminal`] PTY. The app instantiates them
//! with [`Tab`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::core::config::NewTabCwd;
use crate::core::slots::{PanelError, PanelItem, parse_panel_rows};
use crate::core::terminal::Terminal;

/// Unique identifier for a tab, monotonically increasing and never reused
/// while the app runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u32);

/// One tab's label (tab-labels): a short text and the palette word
/// its badge paints in. Saved with the tab, never part of its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabLabel {
    /// The marker's text: one line, at most [`MAX_LABEL_CHARS`].
    pub text: String,
    /// The palette word the badge paints in, one of
    /// [`PALETTE_WORDS`].
    pub color: String,
}

/// The longest label text, in characters: a marker beside a title,
/// never a second title.
pub const MAX_LABEL_CHARS: usize = 32;

/// The color words a label may name — every word the band palette
/// resolves by name, so an author is never refused a color the style
/// engine can paint. `accent` and `bright_blue` resolve alike (the
/// palette's alias), but both stand here: a word the engine answers
/// is a word the label accepts.
pub const PALETTE_WORDS: [&str; 20] = [
    "accent",
    "attention",
    "bg",
    "fg",
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright_black",
    "bright_red",
    "bright_green",
    "bright_yellow",
    "bright_blue",
    "bright_magenta",
    "bright_cyan",
    "bright_white",
];

/// The `label` verb's checked shape (tab-labels): an empty text
/// clears, a nil color is `accent`, and a text that is not one line
/// of at most 32 characters or a color outside the palette is the
/// refusal's line. The line lands after the verb's name at the port,
/// so it is catchable headless without an interpreter.
pub fn check_label(text: &str, color: Option<&str>) -> Result<Option<TabLabel>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > MAX_LABEL_CHARS {
        return Err(format!(
            "rejected: the text is longer than {MAX_LABEL_CHARS} characters"
        ));
    }
    if text.contains(['\n', '\r']) {
        return Err("rejected: the text must be one line".to_owned());
    }
    match color {
        None => Ok(Some(TabLabel {
            text: text.to_owned(),
            color: "accent".to_owned(),
        })),
        Some(word) if PALETTE_WORDS.contains(&word) => Ok(Some(TabLabel {
            text: text.to_owned(),
            color: word.to_owned(),
        })),
        Some(_) => Err("rejected: the color must be a palette word or nil".to_owned()),
    }
}

/// A tab's attention state, surfaced as a marker prefixed to its
/// tab-bar title: a bell marks 🔔 (kitty's `bell_on_tab`),
/// output in an inactive tab marks activity (iTerm2's dots), and either
/// clears the moment the tab becomes active. Only inactive tabs accrue
/// markers — the active tab is the one the user is already looking at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Attention {
    #[default]
    None,
    /// The tab produced output while inactive.
    Activity,
    /// The tab's terminal rang the bell. A bell is also activity, so
    /// `Bell` outranks it in every transition.
    Bell,
}

impl Attention {
    /// Transition on a bell in this tab.
    #[must_use]
    pub fn on_bell(self) -> Self {
        Self::Bell
    }

    /// Transition on output in this tab while it is inactive: activity
    /// at least — never demoting an existing bell marker.
    #[must_use]
    pub fn on_activity(self) -> Self {
        match self {
            Self::Bell => Self::Bell,
            _ => Self::Activity,
        }
    }

    /// Transition on the tab becoming active: whatever marker it wore
    /// is cleared.
    #[must_use]
    pub fn on_activated(self) -> Self {
        Self::None
    }

    /// The title prefix this state renders, if any.
    pub fn marker(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Activity => Some("• "),
            Self::Bell => Some("\u{1f514} "),
        }
    }
}

/// The pin indicator a pinned tab's title prefixes: 📌 plus a leading
/// space, exactly the attention markers' shape.
pub const PIN_MARKER: &str = "\u{1f4cc} ";

/// The prefix a tab's title paragraph composes ahead of its title:
/// the pin indicator first, then any attention marker (ruling 3 — pin,
/// then marker, then title). Empty when the tab is neither pinned nor
/// marked, so the paragraph composes the bare title.
pub fn title_prefix(pinned: bool, attention: Attention) -> String {
    let mut prefix = String::new();
    if pinned {
        prefix.push_str(PIN_MARKER);
    }
    if let Some(marker) = attention.marker() {
        prefix.push_str(marker);
    }
    prefix
}

/// The title as the strip's row lays it: on one line (owner ruling
/// 2026-12-03). A line break is the one wrap no truncation removes,
/// since the shaper splits on it, and a script's answer, a rename
/// verb, or the CLI's rename can put one there. Each break and the
/// whitespace around it become a single space; a title made of
/// nothing else lays empty.
pub fn one_line(title: &str) -> String {
    title
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Which neighbors a bulk close sweep covers: every tab but the
/// anchor, or only those right of it (the per-tab menu's Close Other
/// Tabs and Close Tabs to the Right rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseSweep {
    Others,
    Right,
}

/// Resolves a close sweep's target indices — every tab but `anchor`
/// ([`CloseSweep::Others`]) or only the tabs right of it
/// ([`CloseSweep::Right`]) — with pinned tabs skipped: a pin refuses
/// the sweeps as surely as a direct close, so they never aim at one.
/// `anchor` is a valid index (the callers resolve it via `position`).
/// Pure over the tab payload — the app funnels every target through
/// the gated close front door.
pub fn sweep_targets<T>(
    tabs: &[T],
    anchor: usize,
    sweep: CloseSweep,
    is_pinned: impl Fn(&T) -> bool,
) -> Vec<usize> {
    let len = tabs.len();
    let mut targets: Vec<usize> = match sweep {
        CloseSweep::Others => (0..anchor).chain(anchor + 1..len).collect(),
        CloseSweep::Right => (anchor + 1..len).collect(),
    };
    targets.retain(|index| !is_pinned(&tabs[*index]));
    targets
}

/// One recorded image paste — a row of the tab's pasted-image
/// ledger (paste-ledger spec), the record the images panel and the
/// band chip read. `stamp` is the cache filename's own
/// `paste-YYYYMMDD-HHMMSS-<n>` segment (unique and human-readable
/// by construction); `dims` is the PNG header's own reading, `None`
/// when the header does not parse — the paste already happened, so
/// a bad header costs the dimensions, never the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastedImage {
    /// The cache file whose path was pasted.
    pub path: PathBuf,
    /// The filename's own `paste-YYYYMMDD-HHMMSS-<n>` segment.
    pub stamp: String,
    /// The PNG header's `(width, height)`, if it parsed.
    pub dims: Option<(u32, u32)>,
}

impl PastedImage {
    /// Records one paste: the stamp from the pasted filename, the
    /// dimensions from a header-only read of the pasted bytes —
    /// never a pixel decode, so the row builds cheaply on the paste
    /// path.
    pub fn new(path: PathBuf, bytes: &[u8]) -> Self {
        let dims = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        let stamp = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self { path, stamp, dims }
    }
}

/// The panel's display of one ledger stamp: the cache filename's own
/// `paste-YYYYMMDD-HHMMSS-<n>` stem restated as `YYYY-MM-DD
/// HH:MM:SS` — the same digits, spaced for reading. The trailing
/// counter stays off the display: rows render newest-first with a
/// thumbnail each, and same-second siblings are told apart by order
/// and pixels, not by a sequence number. Anything that does not
/// parse (a hand-renamed cache file) renders verbatim — the honest
/// fallback, never a guessed date.
pub fn stamp_display(stamp: &str) -> String {
    let Some(rest) = stamp.strip_prefix("paste-") else {
        return stamp.to_string();
    };
    let mut parts = rest.split('-');
    let (Some(date), Some(time), Some(counter)) = (parts.next(), parts.next(), parts.next()) else {
        return stamp.to_string();
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if parts.next().is_some()
        || date.len() != 8
        || time.len() != 6
        || !digits(date)
        || !digits(time)
        || !digits(counter)
    {
        return stamp.to_string();
    }
    format!(
        "{}-{}-{} {}:{}:{}",
        &date[0..4],
        &date[4..6],
        &date[6..8],
        &time[0..2],
        &time[2..4],
        &time[4..6],
    )
}

/// Drops ledger rows whose file no longer exists and returns the
/// retained count — the one read every ledger consumer goes through
/// (paste-ledger spec): existence-backed, so the retention sweep
/// and a panel Delete age out of the count and the list for free,
/// never rendering a row for a file that is gone. The existence
/// check is `Path::exists` and nothing more — no metadata reads a
/// flaky filesystem could fail beyond the boolean.
pub fn prune_pasted_images(rows: &mut Vec<PastedImage>) -> usize {
    rows.retain(|row| row.path.exists());
    rows.len()
}

/// One terminal inside the overlay surface.
///
/// `shell_title` is the last raw OSC 0/2 report and `title` the
/// *resolved* display value (the default comes from
/// [`next_default_title`]); `title_override` is a user rename, which
/// resolution never lets a shell report clobber (see
/// [`resolve_title`]).
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is its own independently-lifecycle'd tab flag — session-persisted marks (ephemeral, pinned) beside per-hide-period notification latches (bell_notified, command_notified); no state machine spans them"
)]
pub struct Tab {
    pub id: TabId,
    /// The tab's current title: the value [`resolve_title`] produced
    /// for the live mode, falling back to the default from
    /// [`next_default_title`].
    pub title: String,
    /// The last raw OSC 0/2 report, stored in every mode so the
    /// retitle inputs stay fresh: a mode flip or a cleared rename
    /// re-resolves from current state instead of a stale snapshot.
    /// `None` until the first report; a shell reset (RIS) clears it.
    /// Never `Some("")` — an empty report is a title clear and
    /// stores `None` too ([`shell_title_from_report`]).
    /// Deliberately not serialized — the session saves the resolved
    /// `title`, not its inputs.
    pub shell_title: Option<String>,
    /// The last script-resolved title (tab-titles spec), mirroring
    /// `shell_title`'s shape: the drain lands it, `Script` mode reads
    /// it, and every other mode carries it untouched for a flip back.
    /// `None` before the first answer and after a nil answer — the
    /// default-title ladder floor; unlike a shell report, `Some("")`
    /// is a real answer (honored verbatim, spec OQ-1). Deliberately
    /// not serialized, and reset with the terminal on respawn.
    pub script_title: Option<String>,
    /// A user rename, which shell title changes never clobber.
    pub title_override: Option<String>,
    /// The shell this tab runs, recorded at spawn: a mid-run config
    /// shell change never rewrites a live tab's shell, so a session
    /// save records what each tab actually runs.
    pub shell: String,
    /// The app's last sampled running comm on this tab
    /// (command-lifecycle spec, OQ-1): the name the frozen duration
    /// pairs with after that command finishes. Updated only while
    /// the tab is active (the snapshot's discipline); a respawn — a
    /// fresh terminal — clears it with the timer it paired with.
    /// Deliberately not serialized: it dies with the terminal.
    pub last_running_comm: Option<String>,
    /// The tab's attention marker state. Markers
    /// accrue only while the tab is inactive and clear when it becomes
    /// active; the session schema deliberately ignores this field.
    pub attention: Attention,
    /// Whether this tab is excluded from session saves: a `--cmd`
    /// tab runs an explicit program, and the session
    /// model restores "a fresh shell in a familiar place" — never a
    /// resumed program — so command tabs are transient by design.
    pub ephemeral: bool,
    /// The profile id this tab launched under, if any: recorded at
    /// spawn so the session saves it, and re-resolved against the
    /// live config at restore. `None` for plain-shell and `--cmd`
    /// tabs — profiles are the explicit opt-in that makes a command
    /// tab persistent.
    pub profile: Option<String>,
    /// Whether this tab is pinned: a pinned tab refuses
    /// user-initiated closes, is skipped by the close sweeps, and
    /// cannot be dragged or menu-moved — only its own shell exit
    /// closes it. Set by the per-tab menu's Pin/Unpin row and
    /// persisted through the session; a profile respawn keeps it,
    /// since the respawn plan resets terminal-life state only.
    pub pinned: bool,
    /// Whether this tab already posted a bell notification during the
    /// current hide period: armed when a
    /// notification is posted, cleared for every tab when the surface
    /// is shown — so a bell storm yields one notification per tab per
    /// hide, and the next bell after a show notifies again.
    pub bell_notified: bool,
    /// Whether this tab already posted a finished-command
    /// notification during the current hide period (command-notify
    /// spec): the bell latch's exact lifecycle — armed at post,
    /// cleared on every show — so a run of hidden long commands
    /// yields one notification per tab per hide period.
    pub command_notified: bool,
    /// The tab's pasted-image ledger (paste-ledger spec): one
    /// [`PastedImage`] row per image paste, appended by the paste
    /// handler beside the path it pastes. Existence-backed —
    /// readers prune rows whose file is gone — and deliberately not
    /// serialized: the rows die with the tab (the
    /// `last_running_comm` precedent) while the files outlive them
    /// in the paste cache until the retention sweep.
    pub pasted_images: Vec<PastedImage>,
    pub terminal: Mutex<Terminal>,
}

impl Tab {
    /// Creates a tab titled with the default `Terminal N` (numbered
    /// from `id` so numbers never repeat within a run), recording
    /// `shell` as the shell it was spawned with.
    pub fn new(id: TabId, shell: String, terminal: Terminal) -> Self {
        Self {
            id,
            title: next_default_title(id),
            shell_title: None,
            script_title: None,
            title_override: None,
            shell,
            last_running_comm: None,
            attention: Attention::None,
            ephemeral: false,
            profile: None,
            pinned: false,
            bell_notified: false,
            command_notified: false,
            pasted_images: Vec::new(),
            terminal: Mutex::new(terminal),
        }
    }

    /// Prunes this tab's pasted-image ledger — rows whose file is
    /// gone — and returns the retained count: the one read the
    /// images panel and the band chip go through
    /// ([`prune_pasted_images`]), so no consumer ever sees a stale
    /// count or a row for a deleted file.
    pub fn prune_pasted_images(&mut self) -> usize {
        prune_pasted_images(&mut self.pasted_images)
    }
}

/// Inserts `tab` at the configured position for a new tab and returns the
/// index to activate (the new tab's own index). `after_current` — the
/// `new_tab_after_current` config — picks the position: `true` inserts
/// directly after the active tab, clamped into the list so an
/// out-of-range active index — or an empty list — appends instead;
/// `false` appends at the end (Guake `new-tab-after`). Activation is
/// unaffected: the new tab becomes active either way.
pub fn insert_new_tab<T>(tabs: &mut Vec<T>, active: usize, after_current: bool, tab: T) -> usize {
    let at = if after_current {
        (active + 1).min(tabs.len())
    } else {
        tabs.len()
    };
    tabs.insert(at, tab);
    at
}

/// What should happen after a tab close, as decided by [`close_tab`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseDecision {
    /// The index to activate next: the closed tab's successor, its
    /// predecessor when the final tab closed, or `active` shifted down
    /// when a tab before it closed.
    pub next_active: usize,
    /// Whether the close took the last tab: the app must immediately
    /// respawn a fresh one, since the overlay is never left empty.
    pub respawn: bool,
}

/// Removes the tab at `index` — its terminal's PTY closes with it —
/// and decides what follows for the tab list: the index to activate
/// next (see [`CloseDecision::next_active`]) and whether the never-
/// empty rule now demands a fresh spawn. Returns `None` when `index`
/// is out of bounds.
pub fn close_tab<T>(tabs: &mut Vec<T>, index: usize, active: usize) -> Option<CloseDecision> {
    if index >= tabs.len() {
        return None;
    }
    tabs.remove(index);
    let next_active = match index.cmp(&active) {
        std::cmp::Ordering::Less => active - 1,
        std::cmp::Ordering::Greater => active,
        std::cmp::Ordering::Equal => active.min(tabs.len().saturating_sub(1)),
    };
    Some(CloseDecision {
        next_active,
        respawn: tabs.is_empty(),
    })
}

/// Returns the index of the tab after `active`, wrapping from the last
/// tab back to the first. An empty list yields `0`.
pub fn cycle_next<T>(tabs: &[T], active: usize) -> usize {
    if tabs.is_empty() {
        return 0;
    }
    (active + 1) % tabs.len()
}

/// Returns the index of the tab before `active`, wrapping from the first
/// tab back to the last. An empty list yields `0`.
pub fn cycle_prev<T>(tabs: &[T], active: usize) -> usize {
    if tabs.is_empty() {
        return 0;
    }
    if active == 0 {
        tabs.len() - 1
    } else {
        active - 1
    }
}

/// Moves the tab at `from` to `to` and returns the new index of the moved
/// tab. Indices are bounds-checked by the caller.
pub fn move_tab<T>(tabs: &mut Vec<T>, from: usize, to: usize) -> usize {
    let tab = tabs.remove(from);
    tabs.insert(to, tab);
    to
}

/// Resolves the working directory a new tab spawns in: an explicit request
/// (the CLI's `--cwd`) wins, otherwise the active tab's cwd is inherited
/// (Guake `open-tab-cwd`, cosmic-term `tab_new_inherit_working_directory`),
/// otherwise `None` — the pty's default directory.
pub fn resolve_new_tab_cwd(
    explicit: Option<PathBuf>,
    inherited: Option<PathBuf>,
) -> Option<PathBuf> {
    explicit.or(inherited)
}

/// Resolves the working directory a *plain* new tab spawns in, the
/// `new_tab_cwd` mode threaded through (the default-spawn module):
/// `Inherit` — the default — is exactly [`resolve_new_tab_cwd`], the
/// default leg never consulted, so the mode's chain is byte-identical
/// to today's. `Default` *replaces* the inherited leg with
/// `default_cwd` — the live-checked value the app passes, an unset or
/// degraded-dead key already collapsed to `None` upstream — so a
/// missing default leg means the pty's default directory, never the
/// active tab's cwd: inheritance is replaced, not supplemented. An
/// explicit request (the CLI's `--cwd`) wins in both modes.
pub fn resolve_plain_spawn_cwd(
    mode: NewTabCwd,
    explicit: Option<PathBuf>,
    inherited: Option<PathBuf>,
    default_cwd: Option<PathBuf>,
) -> Option<PathBuf> {
    match mode {
        NewTabCwd::Inherit => resolve_new_tab_cwd(explicit, inherited),
        NewTabCwd::Default => explicit.or(default_cwd),
    }
}

/// Resolves a numbered activation to the index to activate: the
/// number is strict 1-based (`Ctrl+Shift+1..9`, the keybind seats;
/// `select-tab N`, the remote verb), so `N` resolves to `N - 1`
/// while it sits within `1..=len` — no wrap, no `9 = last` idiom.
/// Anything else — zero, past the end, no tabs — is `None`, and the
/// caller no-ops. The one 1-based→0-based conversion, at this
/// boundary; every seat and verb rides it.
pub fn select_tab_target(len: usize, one_based: usize) -> Option<usize> {
    one_based.checked_sub(1).filter(|index| *index < len)
}

/// Resolves the `Ctrl+Shift+0` activation to the last tab's index
/// (cosmic-term `TabActivate8`): the final tab however many exist, `None`
/// when there are none.
pub fn activate_last_target(len: usize) -> Option<usize> {
    len.checked_sub(1)
}

/// Resolves a remote verb's `--tab-index N` target: wire indices are
/// 1-based, so `N` resolves to `N - 1` while it sits within `1..=len`,
/// and an absent index resolves to the active tab. Anything else —
/// zero, past the end, or an active index into an empty list — is
/// `None`: the caller warns and no-ops, since the fire-and-forget CLI
/// path cannot reply.
pub fn remote_target_index(len: usize, one_based: Option<usize>, active: usize) -> Option<usize> {
    match one_based {
        None => (active < len).then_some(active),
        Some(n) => n.checked_sub(1).filter(|index| *index < len),
    }
}

/// Splits an explicit command line (the CLI's `--cmd`) into its
/// program and trailing arguments: whitespace-split
/// exactly like the `args` config — quoting is not supported. `None`
/// when the line holds no program at all.
/// Which way a move-bind shifts the active tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Left,
    Right,
}

/// Resolves a move bind to the index the active tab should land at:
/// one slot toward the direction, `None` — no-op — when already at that
/// edge (moves clamp, they never wrap).
pub fn move_target(active: usize, len: usize, direction: MoveDirection) -> Option<usize> {
    match direction {
        MoveDirection::Left => active.checked_sub(1),
        MoveDirection::Right => {
            let to = active + 1;
            (to < len).then_some(to)
        }
    }
}

/// Applies a completed tab drag: moves the tab at `from` to `to` and
/// returns the index the previously active tab landed at, so the same
/// tab stays active whichever tab was dragged. The resulting order is
/// the one the session save persists. Out-of-range indices leave the
/// list untouched.
pub fn reorder_tabs<T>(tabs: &mut Vec<T>, active: usize, from: usize, to: usize) -> usize {
    if tabs.is_empty() || from >= tabs.len() || to >= tabs.len() {
        return active.min(tabs.len().saturating_sub(1));
    }
    move_tab(tabs, from, to);
    // The active tab itself was dragged, or a tab moved from one side of
    // it to the other, shifting it by one; otherwise it keeps its index.
    if active == from {
        to
    } else if from < active && active <= to {
        active - 1
    } else if to <= active && active < from {
        active + 1
    } else {
        active
    }
}

/// The default title for a newly created tab: `Terminal N`, numbered from
/// the tab's id so numbers never repeat within a run.
pub fn next_default_title(id: TabId) -> String {
    format!("Terminal {}", id.0 + 1)
}

/// Resolves the title a tab's button displays, from the inputs every
/// apply point shares: the tab's last script-resolved title and its
/// id (the `Terminal N` default), under the user's rename. Three
/// arms, and no more (panel-bands ruling 33: a tab is `Terminal N`
/// unless a plugin names it). A user rename wins — the stickiness
/// Guake's `custom_label_set`, kitty's `name or title`, and Yakuake's
/// interactive-rename flag all implement. With no rename, a script
/// answer shows as it stands (`script_title`, whatever the last
/// drain landed, stale until then, the empty string honored
/// verbatim); with none, `Terminal N`. The raw OSC 0/2 report is no
/// arm's input: it is latched per tab for the ask's ctx alone, so out
/// of the box no program renames a tab. Core stays pure: the shell
/// owns the ask and the drain, so this never blocks and never asks.
pub fn resolve_title(
    script_title: Option<&str>,
    id: TabId,
    title_override: Option<&str>,
) -> String {
    if let Some(rename) = title_override {
        return rename.to_owned();
    }
    script_title.map_or_else(|| next_default_title(id), str::to_owned)
}

/// The stored form of an OSC 0/2 report: the report itself — except
/// an empty payload, which is a program clearing the title it set
/// (the only retraction the protocol offers; opencode's Ctrl+C does
/// exactly this) and stores `None`, the same no-report state a fresh
/// spawn starts from and a shell reset returns to. Rendering an
/// empty report verbatim would blank the tab to its close icon.
pub fn shell_title_from_report(report: String) -> Option<String> {
    (!report.is_empty()).then_some(report)
}

/// One entry of a tab ask (tab-titles spec; panel-bands decision 14):
/// the wire form the shell sends the Lua host for a tab: its id, its
/// raw OSC 0/2 report, and the folder and the profile name beside
/// them. The report is the empty string when unset (assumption 2: the
/// provider decides what an empty title means). The title provider's
/// ctx is one of these; the decoration source's tab list is all of
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabTitleAsk {
    /// The tab's id — the ctx's `tab` and the reply's match key.
    pub tab: u32,
    /// The raw report, `""` when none ever landed.
    pub title: String,
    /// The tab's working directory, when the engine reported one.
    pub cwd: Option<String>,
    /// The profile's name (a profile's name is its id), when the tab
    /// launched under one.
    pub profile: Option<String>,
}

/// One entry of a tab chips ask (tab-labels): the tab title ask's
/// row plus the tab's label, when it has one. The title ask's own row
/// never carries a label — a label change is no title change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabChipsAsk {
    /// The tab's id: the reply's match key and the chip press's slot.
    pub tab: u32,
    /// The raw report, `""` when none ever landed.
    pub title: String,
    /// The tab's working directory, when the engine reported one.
    pub cwd: Option<String>,
    /// The profile's name (a profile's name is its id), when the tab
    /// launched under one.
    pub profile: Option<String>,
    /// The tab's label, when it has one.
    pub label: Option<TabLabel>,
}

/// One entry of a tab rows ask (tab-rows spec): the wire form the
/// shell sends the `dropterm.tab_rows` source for a tab. It is
/// [`TabTitleAsk`] plus the tab's `name`: the title the strip shows, a
/// user rename first, without the pin and attention marks. The source
/// receives the name so a plugin that shows it shows a rename too (the
/// rename is trusted to the plugin), which makes the name ask material
/// for this seat alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRowsAsk {
    /// The tab's id: the reply's match key and the chip press's slot.
    pub tab: u32,
    /// The raw report, `""` when none ever landed.
    pub title: String,
    /// The title the strip shows on the tab, without its marks.
    pub name: String,
    /// The tab's working directory, when the engine reported one.
    pub cwd: Option<String>,
    /// The profile's name (a profile's name is its id), when the tab
    /// launched under one.
    pub profile: Option<String>,
    /// The tab's label, when it has one.
    pub label: Option<TabLabel>,
}

/// The facts every tab ask row carries: the tab it asks about, which
/// is also the reply's match key, and the folder and the profile name
/// beside it. The ask gate is written over the tab, so each seat's
/// gate holds its own row type and re-asks on the facts that row
/// alone carries; the ask's wire row is written over all three.
pub trait TabAsk {
    /// The tab this row asks about.
    fn tab(&self) -> TabId;
    /// The tab's working directory, when the engine reported one.
    fn cwd(&self) -> Option<&str>;
    /// The profile's name, when the tab launched under one.
    fn profile(&self) -> Option<&str>;
}

impl TabAsk for TabTitleAsk {
    fn tab(&self) -> TabId {
        TabId(self.tab)
    }

    fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }
}

impl TabAsk for TabRowsAsk {
    fn tab(&self) -> TabId {
        TabId(self.tab)
    }

    fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }
}

impl TabAsk for TabChipsAsk {
    fn tab(&self) -> TabId {
        TabId(self.tab)
    }

    fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }
}

/// One tab's answer off the host (tab-titles spec): `Some` is the
/// provider's title — the empty string honored verbatim (spec OQ-1's
/// pin) — and `None` is a nil, the no-opinion fall back to the
/// default. A tab the provider raised on is absent from the reply,
/// keeping its prior title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabTitleValue {
    /// The asked tab's id.
    pub tab: u32,
    /// The provider's title, or `None` for nil.
    pub title: Option<String>,
}

/// One tab's decoration (panel-bands decision 13): what one
/// `dropterm.tab_chips` entry carries. A label is never among the
/// keys: a tab's title is the record's, whatever the source answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabDecoration {
    /// A small label beside the tab's own (a state word, a count).
    pub badge: Option<String>,
    /// The style hook: the row's `tab` node wears it as a class, so a
    /// `tab.<class>` rule reaches that row.
    pub class: Option<String>,
    /// The hover tip.
    pub tip: Option<String>,
}

impl TabDecoration {
    /// Whether no key stands: an entry that carries none decorates
    /// nothing.
    fn is_empty(&self) -> bool {
        self.badge.is_none() && self.class.is_none() && self.tip.is_none()
    }
}

/// One tab's answer off one tab-chips ask (panel-bands decision 13),
/// matched by token: `None` is no decoration (the entry was absent,
/// nil, or empty). A tab whose entry the source malformed is absent
/// from the reply, keeping its prior decoration. `stale` on the reply
/// marks a trip that outlived the soft bound, dropped whole at the
/// drain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabChipValue {
    /// The asked tab's id.
    pub tab: u32,
    /// The source's decoration, or `None` for none.
    pub decoration: Option<TabDecoration>,
}

/// One tab's answer off one tab rows ask (tab-rows spec), matched by
/// token: `None` is the app's own tab (the entry was absent, nil, or
/// empty), `Some` the class, the wrap choice, and the rows. A tab
/// whose entry the source malformed is absent from the reply, keeping
/// its prior answer. `stale` on the reply marks a trip that outlived
/// the soft bound, dropped whole at the drain.
#[derive(Debug, Clone, PartialEq)]
pub struct TabRowValue {
    /// The asked tab's id.
    pub tab: u32,
    /// The source's content, or `None` for the app's own tab.
    pub content: Option<TabContent>,
}

/// One tab decoration entry's failure, typed: the source's bug, one
/// line, and the tab keeps its prior decoration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabDecorationError {
    /// The entry was not a table.
    NotATable,
    /// A key outside the three.
    UnknownKey(String),
    /// A known key held a value that is not a string.
    WrongType(String),
}

impl std::fmt::Display for TabDecorationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotATable => write!(f, "the entry is not a table"),
            Self::UnknownKey(key) => write!(
                f,
                "unknown key '{key}'; the keys are 'badge', 'class', and 'tip'"
            ),
            Self::WrongType(key) => write!(f, "the '{key}' key is not a string"),
        }
    }
}

/// Parse one tab's decoration entry (panel-bands decision 13): a
/// table whose keys are `badge`, `class`, and `tip`, each a string
/// when it stands; `None` is an entry carrying no key. Any other key
/// (a `text` among them, since the label is never the source's) or a
/// value that is not a string is refused.
pub fn parse_tab_decoration(
    entry: &serde_json::Value,
) -> Result<Option<TabDecoration>, TabDecorationError> {
    let Some(map) = entry.as_object() else {
        return Err(TabDecorationError::NotATable);
    };
    let mut decoration = TabDecoration {
        badge: None,
        class: None,
        tip: None,
    };
    for (key, value) in map {
        let slot = match key.as_str() {
            "badge" => &mut decoration.badge,
            "class" => &mut decoration.class,
            "tip" => &mut decoration.tip,
            other => return Err(TabDecorationError::UnknownKey(other.to_owned())),
        };
        let Some(text) = value.as_str() else {
            return Err(TabDecorationError::WrongType(key.clone()));
        };
        *slot = Some(text.to_owned());
    }
    Ok((!decoration.is_empty()).then_some(decoration))
}

/// Merge one source's entry into a tab's decoration
/// (tab-chips-compose): every key the source set overwrites what an
/// earlier source stood there, so a later source wins the keys two
/// sources both set. The return names those keys, for the round's
/// clash lines.
pub fn merge_decoration(into: &mut TabDecoration, from: &TabDecoration) -> Vec<&'static str> {
    let mut clashes = Vec::new();
    for key in ["badge", "class", "tip"] {
        let (slot, value) = match key {
            "badge" => (&mut into.badge, from.badge.as_deref()),
            "class" => (&mut into.class, from.class.as_deref()),
            _ => (&mut into.tip, from.tip.as_deref()),
        };
        if let Some(value) = value {
            if slot.is_some() {
                clashes.push(key);
            }
            *slot = Some(value.to_owned());
        }
    }
    clashes
}

/// One tab's answer off `dropterm.tab_rows`: the style class, whether
/// the tab's text wraps, and the rows that replace the app's own title
/// and badge. `rows: None` is no replacement, so the app's own tab
/// stands with the class and the wrap choice applied.
#[derive(Debug, Clone, PartialEq)]
pub struct TabContent {
    /// The style hook: the row's `tab` node wears it as a class.
    pub class: Option<String>,
    /// Whether the tab's text wraps onto the lines the row has room
    /// for; false lays one line, cut with an ellipsis.
    pub wrap: bool,
    /// The rows that replace the tab's title and badge.
    pub rows: Option<Vec<PanelItem>>,
}

/// One tab rows entry's failure, typed: the source's bug, one line,
/// and the tab keeps its prior answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabContentError {
    /// The entry was not a table.
    NotATable,
    /// A key outside the three.
    UnknownKey(String),
    /// The `class` key held a value that is not a string.
    ClassNotAString,
    /// The `wrap` key held a value that is not a boolean.
    WrapNotABoolean,
    /// A row was a field: no text input goes inside a tab.
    Field,
    /// A row's own refusal, in the shared rows parse's words.
    Row(PanelError),
}

impl std::fmt::Display for TabContentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotATable => write!(f, "the entry is not a table"),
            Self::UnknownKey(key) => write!(
                f,
                "unknown key '{key}'; the keys are 'class', 'wrap', and 'rows'"
            ),
            Self::ClassNotAString => write!(f, "the 'class' key is not a string"),
            Self::WrapNotABoolean => write!(f, "the 'wrap' key is not a boolean"),
            Self::Field => write!(f, "a row is a field; no text input goes inside a tab"),
            Self::Row(error) => write!(f, "{error}"),
        }
    }
}

/// Parse one tab's `dropterm.tab_rows` entry: a table whose keys are
/// `class` (a string), `wrap` (a boolean), and `rows` (an array the
/// shared rows parse reads, a view's own refusals included; an empty
/// table is no rows). Any other key is refused, as a value of the
/// wrong type is. `None` is an entry carrying nothing effective: no
/// class, the wrap flag off, and no rows or an empty one. The removed
/// styling keys' drop notes land in `drops`, as a view's do.
pub fn parse_tab_content(
    entry: &serde_json::Value,
    drops: &mut Vec<String>,
) -> Result<Option<TabContent>, TabContentError> {
    let Some(map) = entry.as_object() else {
        return Err(TabContentError::NotATable);
    };
    let mut class = None;
    let mut wrap = false;
    let mut raw_rows = None;
    for (key, value) in map {
        match key.as_str() {
            "class" => {
                class = Some(
                    value
                        .as_str()
                        .ok_or(TabContentError::ClassNotAString)?
                        .to_owned(),
                );
            }
            "wrap" => wrap = value.as_bool().ok_or(TabContentError::WrapNotABoolean)?,
            "rows" => raw_rows = Some(value),
            other => return Err(TabContentError::UnknownKey(other.to_owned())),
        }
    }
    // A Lua table with nothing in it crosses as an object, never an
    // array, so a source's empty `rows` arrives as `{}`.
    let raw_rows = raw_rows.filter(|raw| !raw.as_object().is_some_and(serde_json::Map::is_empty));
    let rows = match raw_rows {
        Some(raw) => parse_panel_rows(raw, drops).map_err(TabContentError::Row)?,
        None => Vec::new(),
    };
    if rows.iter().any(|item| matches!(item, PanelItem::Field(_))) {
        return Err(TabContentError::Field);
    }
    let content = TabContent {
        class,
        wrap,
        rows: (!rows.is_empty()).then_some(rows),
    };
    let effective = content.class.is_some() || content.wrap || content.rows.is_some();
    Ok(effective.then_some(content))
}

/// One `dropterm.tabs` verb on its way to the shell (panel-bands
/// decision 16). The port answers a good call `true` and sends this;
/// the shell applies it through the path the strip's own callback
/// takes, and a refusal only the shell can know is said there. A tab
/// is named by its id and a `move` target by its 0-based row: the
/// 1-based index the plugin wrote ends at the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabVerb {
    /// A new tab: the plain default spawn, or the named profile's.
    New {
        /// The profile's name; `None` is the `+`'s own plain spawn.
        profile: Option<String>,
        /// The directory to spawn in, when the plugin named one: an
        /// absolute path the port checked to stand, in place of the
        /// spawn's own directory. The spawn itself is unchanged: a
        /// directory never picks the profile.
        cwd: Option<std::path::PathBuf>,
    },
    /// Activate the tab.
    Select { tab: u32 },
    /// Close the tab through the close gate.
    Close { tab: u32 },
    /// The rename the strip's commit makes: a non-empty title is the
    /// user rename, an empty one clears it.
    Rename { tab: u32, title: String },
    /// Duplicate the tab.
    Duplicate { tab: u32 },
    /// Move the tab to the 0-based row.
    Move { tab: u32, to: usize },
    /// Toggle the tab's pin.
    Pin { tab: u32 },
    /// Write the tab's label (tab-labels): `Some` replaces what
    /// stands, `None` clears it. The text and color are the port's
    /// checked shape; the title never moves.
    Label { tab: u32, label: Option<TabLabel> },
}

/// The ask state of one tab provider (tab-titles spec): the shell
/// holds one for the title provider and one for the strip's
/// decoration source (panel-bands decision 13), each behind its own
/// provider truth, since a plugin may name tabs, decorate them, or
/// both. The tab rows source holds a third, over its own row type
/// (tab-rows spec). Provider presence (the sync report's truth, the
/// only source), the rows its last ask sent, the outbound token, and
/// the arrival arm. Pure state the shell's tick drives, so the ask
/// gating (change-gated, never per-tick) is headless-testable beside
/// the drain it feeds. `A` is the seat's ask row; the gate keys on the
/// tab each row names.
#[derive(Debug)]
pub struct TabTitleAsks<A = TabTitleAsk> {
    /// Whether a provider is registered, per the last sync report.
    provider: bool,
    /// The rows the last ask sent, by tab: a row that differs from
    /// its entry is a change, and a tab with no entry is a spawn (ids
    /// never repeat within a run, so a closed tab's entry lingering
    /// is inert).
    asked: HashMap<TabId, A>,
    /// The outbound match key; replies carry it back, bumped per
    /// dispatch so a superseded reply cannot apply.
    token: u64,
    /// Whether the next ask covers every tab, and no ask has covered
    /// it yet: a provider arrived (panel-bands ruling 14, the mode
    /// flip's replacement), or the shell called [`Self::invalidate`].
    arrived: bool,
}

impl<A: TabAsk> Default for TabTitleAsks<A> {
    fn default() -> Self {
        Self {
            provider: false,
            asked: HashMap::new(),
            token: 0,
            arrived: false,
        }
    }
}

impl<A: TabAsk + Clone + PartialEq> TabTitleAsks<A> {
    /// Apply the host's provider-sync report — present at every
    /// load/reload, absent included. A report naming a provider
    /// where none stood is an arrival, and arms one whole-row ask; a
    /// report naming the same provider again is none (the shell's
    /// titles keep their priors).
    pub fn note_provider(&mut self, present: bool) {
        if present && !self.provider {
            self.arrived = true;
        }
        self.provider = present;
    }

    /// Arms one whole-row ask, a provider's arrival shape: the next
    /// [`Self::ask_due`] sends every tab, seen or not. For a change
    /// the row diff cannot see: a tab's plugin scope can move while
    /// its report, folder, and profile name all stand.
    pub fn invalidate(&mut self) {
        self.arrived = true;
    }

    /// The ask decision (the spec's triggers behind one provider
    /// gate): with no provider known, nobody is asked — there is no
    /// boot ask, since every session boots the host off the pump's
    /// startup mark (panel-bands decision 11). Otherwise one batched
    /// dispatch covers every due tab — every tab on a provider's
    /// arrival, or one whose row differs from the one its last ask
    /// sent (a spawn is a tab with no entry). Change-gated, never
    /// per-tick.
    pub fn ask_due(&mut self, tabs: &[A]) -> Option<(u64, Vec<A>)> {
        if !self.provider {
            return None;
        }
        let arrived = std::mem::take(&mut self.arrived);
        let due: Vec<A> = tabs
            .iter()
            .filter(|ask| arrived || self.asked.get(&ask.tab()) != Some(*ask))
            .cloned()
            .collect();
        if due.is_empty() {
            return None;
        }
        self.asked
            .extend(tabs.iter().map(|ask| (ask.tab(), ask.clone())));
        self.token += 1;
        Some((self.token, due))
    }

    /// Apply a query reply: a stale flag or a superseded token drops
    /// it whole (the stale ladder's keep — every asked tab keeps its
    /// prior); otherwise the values pass to the caller to land per
    /// tab, whichever provider replied.
    pub fn apply_reply<T>(&mut self, token: u64, stale: bool, values: Vec<T>) -> Option<Vec<T>> {
        (token == self.token && !stale).then_some(values)
    }
}

/// The rename policy over a tab's whole title state: a non-empty
/// draft becomes the user rename — displayed immediately and safe
/// from later answers — while committing an empty title is the
/// explicit "clear" that removes the rename. Either way the displayed
/// title re-resolves through [`resolve_title`]: a clear shows the
/// standing answer, or the default, at once instead of parking on the
/// cleared text until the next drain.
pub fn commit_rename(
    script_title: Option<&str>,
    id: TabId,
    title: &mut String,
    title_override: &mut Option<String>,
    new_title: &str,
) {
    if new_title.is_empty() {
        *title_override = None;
    } else {
        *title_override = Some(new_title.to_owned());
    }
    resolve_title(script_title, id, title_override.as_deref()).clone_into(title);
}

/// The plain-data half of an in-place respawn: what every
/// non-terminal field of a tab becomes when its terminal is replaced
/// to run a profile. The app swaps the `Terminal` and applies this
/// plan; keeping the policy here — like `resolve_title` and
/// `commit_rename` — makes the respawn rules unit-testable headless.
pub struct RespawnFields {
    pub title: String,
    pub shell_title: Option<String>,
    pub title_override: Option<String>,
    pub attention: Attention,
    pub bell_notified: bool,
    pub command_notified: bool,
    pub ephemeral: bool,
    pub profile: Option<String>,
}

/// Plans the field half of respawning a tab under `profile_name`: the
/// sticky user rename survives (a respawn is not a title action), the
/// OSC 0/2 tracker resets with the new PTY, and the title re-resolves
/// with no answer yet — the rename wins, else the fresh `Terminal N`
/// default of the tab's id. The tab becomes a persistent profile tab
/// (`ephemeral = false`, id recorded) whatever it was before — the
/// pair `spawn_shell` sets for a profile launch.
pub fn plan_respawn(id: TabId, old_override: Option<&str>, profile_name: &str) -> RespawnFields {
    RespawnFields {
        title: resolve_title(None, id, old_override),
        shell_title: None,
        title_override: old_override.map(str::to_owned),
        attention: Attention::None,
        bell_notified: false,
        command_notified: false,
        ephemeral: false,
        profile: Some(profile_name.to_owned()),
    }
}

#[cfg(test)]
mod tests;
