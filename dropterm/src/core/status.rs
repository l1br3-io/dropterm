// SPDX-License-Identifier: GPL-3.0-only
//! The status facts the shell gathers and the seats the chips stand
//! on (panel-bands): the framework-free half, with no view in it.
//! [`StatusInputs`] is the mirror, the active tab's gathered facts as
//! plain data, which the host turns into a panel ask's ctx, so every
//! plugin's chip reads the same facts; [`clock_text`] and [`git_branch`]
//! are two of its reads. [`ProgressSeat`] is the one live script
//! progress item behind `dropterm.progress`, and [`ProgressItem`] what
//! its chip shows. [`PasteRefusal`] and [`refusal_display`] carry a
//! refused image paste's verdict to its chip. [`script_runs`] composes
//! a styled answer's painted runs, for the rail's rows, the chips, and
//! the dialog's body. [`SCRIPT_QUERY_INTERVAL`] is the panel ask's
//! interval. The engine's OSC-fed state (`ReportedCwd`,
//! `ReportedProgress`, `ProgramStatus`, in `core::terminal`) is
//! consumed as plain events, never parsed here: OSC stays engine-side.
use crate::core::slots::{SlotColor, SlotContent, SlotEvent};
use std::path::Path;
use std::time::Duration;

/// The panel ask's interval (panel-bands): a shown drop-down re-asks
/// its views once the last dispatch is this old, so a plugin that
/// polls its own state (io.popen, files) refreshes with no input diff
/// — one interpreter trip per elapse. A constant, not a config key
/// (assumption 4's ruling, the lua-host timeout precedent).
pub const SCRIPT_QUERY_INTERVAL: Duration = Duration::from_secs(1);

/// One open script progress item (progress-slot spec): what the
/// chips band's progress chip shows (panel-bands decision 8). One is
/// live at a time: the host replaces a
/// standing item on a different id, so the chip's click names one id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressItem {
    pub id: String,
    pub title: String,
    /// `None` is indeterminate: the chip shows `…`.
    pub total: Option<u32>,
    pub done: u32,
    pub cancellable: bool,
}

impl ProgressItem {
    /// The chip's value without its glyph (the glyph is the shell's
    /// own): `<title> <percent>%` with a total, `<title> …`
    /// without one. The percent is whole-number, floored.
    pub fn display(&self) -> String {
        match self.total {
            Some(total) if total > 0 => format!("{} {}%", self.title, self.percent(total)),
            _ => format!("{} …", self.title),
        }
    }

    /// The chip's hover tip: the fact, then the click verb, which is
    /// the cancel while the item is cancellable and the shell's copy
    /// otherwise.
    pub fn tip(&self) -> String {
        format!(
            "Task progress: {}. Click to {}.",
            self.display(),
            if self.cancellable { "cancel" } else { "copy" }
        )
    }

    /// The done share of `total` as a whole percent, floored. The
    /// product runs in `u64` because `done * 100` overflows `u32` for
    /// a total near its ceiling.
    fn percent(&self, total: u32) -> u32 {
        let share = u64::from(self.done.min(total)) * 100 / u64::from(total);
        u32::try_from(share).expect("the share is at most total * 100 / total")
    }
}

/// What `dropterm.progress.open` was asked for, before the seat's
/// rules apply: the port validates the shapes, the seat keeps the
/// state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProgressOptions {
    /// `None` titles the item with its own id.
    pub title: Option<String>,
    /// `None` is indeterminate: the chip shows `…`.
    pub total: Option<u32>,
    pub cancellable: bool,
}

/// What one [`ProgressSeat::open`] did. The seat's event and its log
/// line hang off which of the two it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressOpen {
    /// Nothing stood: the item is the seat's first.
    Fresh,
    /// The item took another id's place: the prior item, whole, for
    /// the one line that names both.
    Replaced(ProgressItem),
}

/// `open`'s refusal: the id it named is already standing, and the
/// standing item is untouched. One log line at the port, and no event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemStanding(pub String);

/// `advance`'s and `finish`'s refusal: the id they named has no item
/// standing. One log line at the port, and no event. A refusal per
/// verb, so the port's matches name what each verb can refuse and
/// nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemMissing(pub String);

/// The one live script progress item (progress-slot spec): the pure
/// state behind `dropterm.progress`, one seat per interpreter
/// generation. The id addresses the item across dispatches; it never
/// multiplexes items, which is what keeps the chip's click
/// unambiguous.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProgressSeat {
    item: Option<ProgressItem>,
}

impl ProgressSeat {
    /// Stand `id`'s item on the seat. A standing item of another id
    /// is replaced and reported; the standing id itself is refused.
    pub fn open(
        &mut self,
        id: impl Into<String>,
        opts: ProgressOptions,
    ) -> Result<ProgressOpen, ItemStanding> {
        let id = id.into();
        if self.item.as_ref().is_some_and(|item| item.id == id) {
            return Err(ItemStanding(id));
        }
        let item = ProgressItem {
            title: opts.title.unwrap_or_else(|| id.clone()),
            id,
            total: opts.total,
            done: 0,
            cancellable: opts.cancellable,
        };
        Ok(match self.item.replace(item) {
            None => ProgressOpen::Fresh,
            Some(prior) => ProgressOpen::Replaced(prior),
        })
    }

    /// Move `id`'s item forward by `by`, clamped at its total. An
    /// indeterminate item has nothing to move: `Ok(None)`, the quiet
    /// no-op the port answers with neither a line nor an event.
    pub fn advance(&mut self, id: &str, by: u32) -> Result<Option<u32>, ItemMissing> {
        let item = self.standing_mut(id)?;
        let Some(total) = item.total else {
            return Ok(None);
        };
        item.done = item.done.saturating_add(by).min(total);
        Ok(Some(item.done))
    }

    /// Remove `id`'s item from the seat.
    pub fn finish(&mut self, id: &str) -> Result<(), ItemMissing> {
        self.standing_mut(id)?;
        self.item = None;
        Ok(())
    }

    /// The item now standing.
    pub fn item(&self) -> Option<&ProgressItem> {
        self.item.as_ref()
    }

    /// The standing item `id` names: the refusal when nothing stands,
    /// or when another id's item does.
    fn standing_mut(&mut self, id: &str) -> Result<&mut ProgressItem, ItemMissing> {
        self.item
            .as_mut()
            .filter(|item| item.id == id)
            .ok_or_else(|| ItemMissing(id.to_owned()))
    }
}

/// The status mirror: the active tab's facts as the shell gathered
/// them, plain data only. The host turns it into a panel ask's ctx
/// ([`crate::core::lua_host::status_ctx`]), so every view's handler
/// reads the same facts. The shell feeds it the `~`-collapse base,
/// the cwd, the recorded shell, the id-resolved profile name, the
/// zoom adjustment and step, the process-name and branch snapshots,
/// the grid with its spawn record, the tab position, and the stored
/// clock string. Nothing here is gated: every fact is gathered
/// always (panel-bands open question 6), and what a plugin shows of
/// it is the plugin's.
pub struct StatusInputs<'a> {
    /// The `~`-collapse base; `None` (an unset `HOME` — never in a
    /// real desktop session) keeps paths verbatim.
    pub home: Option<&'a Path>,
    /// The active tab's cwd.
    pub cwd: Option<&'a Path>,
    /// The shell's own cwd report (OSC 7, osc7-cwd spec) —
    /// `file://host/path`, decoded. A standing report outranks both
    /// layers it replaces: the ssh stand-in and the `/proc` cwd. The
    /// host renders only when it differs from ours — the remote case
    /// is the one that matters; remote paths never collapse (no
    /// guessed `$HOME`).
    pub reported_cwd: Option<crate::core::terminal::ReportedCwd>,
    /// Our own hostname (osc7-cwd spec) — the host-qualification
    /// base: a reported host renders only when it differs from
    /// this. Gathered once at init, passed every snapshot.
    pub hostname: Option<&'a str>,
    /// The shell the tab's spawn recorded.
    pub shell: &'a str,
    /// The id-resolved profile name.
    pub profile_name: Option<&'a str>,
    /// The terminal's live zoom adjustment.
    pub zoom_adj: i8,
    /// The zoom step the tab's terminal actually zooms by.
    pub zoom_step_mul_100: u16,
    /// The foreground-process snapshot (the app-side comm read).
    pub foreground: Option<&'a str>,
    /// The git-branch snapshot (the app-side `.git` read).
    pub branch: Option<&'a str>,
    /// The terminal's cell dimensions (cols, rows).
    pub grid: Option<(u16, u16)>,
    /// The grid recorded at the tab's spawn (status-glance
    /// criterion 1) — the resting grid the live one measures
    /// deviation against; `None` (no record) shows the live grid,
    /// the honest reading when default was never witnessed.
    pub spawn_grid: Option<(u16, u16)>,
    /// The active tab's position (index, total).
    pub tab_position: Option<(u16, u16)>,
    /// The stored wall-clock string.
    pub clock: Option<&'a str>,
    /// The running command's live elapsed (the engine's timer).
    pub running_elapsed: Option<Duration>,
    /// The last finished command's (name, duration) pair — the
    /// name the app last sampled running on this tab.
    pub frozen: Option<(&'a str, Duration)>,
    /// The last finished command's exit code — the shell's own
    /// 133;D report sampled from the engine's timer.
    pub exit_status: Option<u32>,
    /// The viewport's lines scrolled back from the bottom — the
    /// engine's `scrolled_back_lines()` read at the same lock the
    /// grid and zoom take.
    pub scrolled_back: Option<u16>,
    /// The active tab's pasted-image count (paste-chip spec) — the
    /// ledger's length, pruned at the panel's own moments (open and
    /// remove; a file deleted out from under a row counts until the
    /// next one); ungathered past zero by construction. No toggle
    /// gates it: the chip's visibility is its conditionality
    /// (paste-chip OQ-4).
    pub pasted: Option<usize>,
    /// The running command's own progress report (OSC 9;4,
    /// osc94-progress spec) — the engine's standing fact. `None` (no
    /// integration, a clear, the handoff, or the decay window) shows
    /// nothing: never a guess.
    pub progress: Option<crate::core::terminal::ReportedProgress>,
    /// The program's own status report (OSC 7501, osc7501-status
    /// spec) — the engine's standing root record. `None` (no
    /// integration, a clear, the handoff for its live states, a full
    /// reset) shows nothing: never a guess.
    pub program_status: Option<crate::core::terminal::ProgramStatus>,
    /// The foreground ssh command's destination token (status-remote
    /// spec) — the engine's cmdline read, at the snapshot points;
    /// `None` (not ssh, unreadable, unparseable) keeps the local path
    /// and branch.
    pub ssh_destination: Option<&'a str>,
    /// The engine's missed-activity latch (status-activity spec).
    pub missed_activity: bool,
    /// The live scheme's plain red `(r, g, b)` — the attention
    /// token's source.
    pub attention_red: Option<(f32, f32, f32)>,
    /// The scheme's bright red — [`Self::attention_red`]'s sibling
    /// for dark strips.
    pub attention_bright_red: Option<(f32, f32, f32)>,
    /// The one open script progress item (progress-slot spec) as the
    /// host last reported it: the drain's to store, never a gather;
    /// the shell's chips band paints the progress chip while it
    /// stands (panel-bands decision 8).
    pub script_progress: Option<&'a ProgressItem>,
}

/// Why an image paste refused (the audit's F7): the paste road's
/// visible verdict, a chip of the shell's own on the chips band while
/// its window stands (panel-bands decision 8). A refusal is a paste
/// *action's* verdict: no plugin owns it, no copy payload exists, and
/// its click does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteRefusal {
    /// The image's bytes passed the paste cap; nothing cached,
    /// nothing pasted — never a fallback that pastes a URI where
    /// the user expected their image.
    OverCap,
    /// The image road failed before any bytes could land — an
    /// unreadable offer, a failed read, a paste-cache write
    /// failure. The honest umbrella: the chip names the failure,
    /// never guesses its cause.
    Failed,
}

/// The refusal chip's text. The cap renders as MiB —
/// [`crate::core::paste_cache::PASTE_PAYLOAD_CAP`] is whole MiB by
/// construction.
pub fn refusal_display(refusal: PasteRefusal) -> String {
    match refusal {
        PasteRefusal::OverCap => format!(
            "✗ image over {} MiB cap",
            crate::core::paste_cache::PASTE_PAYLOAD_CAP / (1024 * 1024)
        ),
        PasteRefusal::Failed => "✗ paste failed".to_owned(),
    }
}

/// The cancel a click on the progress chip asks for (progress-slot
/// spec): `Some` while the item is cancellable, `None` for a plain
/// chip, whose click is the copy. The event is an intent: the script
/// decides what stopping means, and the chip stays until the script
/// finishes the item.
pub fn progress_cancel(item: &ProgressItem) -> Option<SlotEvent> {
    item.cancellable.then(|| SlotEvent {
        surface: "band".to_owned(),
        slot: "progress".to_owned(),
        element_id: item.id.clone(),
        kind: "cancel".to_owned(),
        request_id: None,
        value: None,
    })
}

/// One painted run of a styled answer (styled-status-slot,
/// style-engine SE2): the span's cascade-resolved style — the text
/// with its `icon` declaration's glyph already composed (the builtin
/// `"{icon} {value}"` idiom, so the measure pass sees the painted
/// width), and the resolved color, background, and font properties
/// riding whole as their wire forms. Theme knowledge stays bin-side:
/// the painter maps the words through the standing palette.
#[derive(Debug, Clone, PartialEq)]
pub struct BandScriptRunVm {
    pub text: String,
    pub color: Option<SlotColor>,
    pub background: Option<SlotColor>,
    pub weight: Option<crate::core::style_engine::FontWeight>,
    pub slant: Option<crate::core::style_engine::FontSlant>,
    pub decoration: Option<crate::core::style_engine::TextDecoration>,
}

/// One styled answer's painted runs (styled-status-slot, style-engine
/// SE2): a string answer is its own single run; a styled answer
/// resolves each span through the engine, the `icon` declaration's
/// glyph composed into the text by the standing idiom — `{icon}
/// {value}` with text, nothing without (a glyph alone narrates a span
/// with nothing to say) — so the measure pass sees the painted width.
/// Public for the bin's painters: the rail's rows, the chips band, and
/// the dialog's body all compose through it.
pub fn script_runs(
    content: &SlotContent,
    engine: &crate::core::style_engine::StyleSet,
) -> Vec<BandScriptRunVm> {
    use crate::core::style_engine::StyleNode;
    match content {
        SlotContent::Text(text) => vec![BandScriptRunVm {
            text: text.clone(),
            color: None,
            background: None,
            weight: None,
            slant: None,
            decoration: None,
        }],
        SlotContent::Styled { spans } => spans
            .iter()
            .map(|span| {
                let classes: Vec<&str> = span
                    .class
                    .as_deref()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                let node = StyleNode {
                    element: "span",
                    classes: &classes,
                    id: span.id.as_deref(),
                    inline: &span.style,
                };
                let resolved = engine.resolve(&node);
                let text = match resolved.icon.as_deref() {
                    Some(icon) if !span.text.is_empty() => format!("{icon} {}", span.text),
                    _ => span.text.clone(),
                };
                BandScriptRunVm {
                    text,
                    color: resolved.color,
                    background: resolved.background,
                    weight: resolved.weight,
                    slant: resolved.slant,
                    decoration: resolved.decoration,
                }
            })
            .collect(),
    }
}

/// The wall clock's text, for the mirror's `clock` fact: 24-hour
/// `HH:MM`, local zone.
pub fn clock_text(now: &jiff::Zoned) -> String {
    now.strftime("%H:%M").to_string()
}

/// The cwd's git branch — bounded file reads, never a subprocess.
/// `<cwd>/.git` a directory reads its `HEAD`; a file (worktrees,
/// submodules) follows its one `gitdir:` indirection — absolute, or
/// relative to the cwd — and reads that `HEAD`. A `ref:
/// refs/heads/<name>` names the branch; anything else is a detached
/// sha whose first 7 hex characters stand in. Unreadable or
/// malformed input resolves `None` — never a wrong name.
pub fn git_branch(cwd: Option<&Path>) -> Option<String> {
    let cwd = cwd?;
    let dot = cwd.join(".git");
    let head_path = if dot.is_dir() {
        dot.join("HEAD")
    } else {
        let gitdir = std::fs::read_to_string(&dot).ok()?;
        let location = gitdir.trim().strip_prefix("gitdir: ")?;
        let dir = Path::new(location);
        let dir = if dir.is_absolute() {
            dir
        } else {
            &*cwd.join(dir)
        };
        dir.join("HEAD")
    };
    parse_head(&std::fs::read_to_string(head_path).ok()?)
}

/// One `HEAD` file's branch: a `ref:` line names the branch after
/// `refs/heads/`; anything else must be a detached sha (hex, at
/// least 7 characters) and shortens to its first 7.
fn parse_head(head: &str) -> Option<String> {
    let head = head.trim_end();
    if let Some(name) = head.strip_prefix("ref: refs/heads/") {
        (!name.is_empty()).then(|| name.to_string())
    } else {
        let sha: String = head.chars().take(7).collect();
        (sha.len() == 7 && sha.chars().all(|c| c.is_ascii_hexdigit())).then_some(sha)
    }
}

#[cfg(test)]
mod tests;
