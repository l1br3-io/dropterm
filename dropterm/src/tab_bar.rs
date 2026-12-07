// SPDX-License-Identifier: GPL-3.0-only

//! The tab strip on GPUI (gpui-tabs): the bar's view model over
//! [`dropterm::core::tabs`]' unchanged model — every behavior (title
//! resolution and fallback, the title prefix's pin and attention
//! markers, insert positions, activation, attention clearing) is a
//! core call; this module only maps tab state to presentation and
//! renders it. The presentation rules port `src/tab_bar.rs` (the
//! libcosmic bar, read-only reference): the strip's paint derives
//! from the terminal pane's background (a slightly darkened strip, a
//! luminance-readable foreground), and its rows keep the reference
//! bar's shape. The strip is the strip band's section (panel-bands
//! decision 12): the band's frame owns the height, the hairline, and
//! the side (`band.rs`); the rows, the `+`, and the gear lay from one
//! tab on (ruling 23, superseded 2026-12-02 at the owner's call); and
//! the chips of the views docked in the band lay after the last row.
//! A row wears the decoration the strip's source answered
//! for its tab (panel-bands decision 13): a badge, a class its style
//! node carries, and a hover tip. The label is always the record's
//! title. The hide button (close-button spec) is the shell's to hand
//! over: the arrow left of the gear, laid under the gear's own rule,
//! and both corner buttons carry a hover background and a tip.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::AnimationExt as _;
use gpui::prelude::*;
use gpui_component::{
    Icon, Sizable,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    tooltip::Tooltip,
};
use gpui_kit_assets::IconName;

use crate::panels::strip_shows_chrome;
use dropterm::core::config::Edge;
use dropterm::core::context_menu::PluginTabMenuRow;
use dropterm::core::tabs::{
    Attention, CloseDecision, CloseSweep, MoveDirection, TabDecoration, TabId, TabLabel, close_tab,
    commit_rename, insert_new_tab, move_target, next_default_title, one_line, reorder_tabs,
    resolve_title, shell_title_from_report, sweep_targets, title_prefix,
};

// The inline rename's Escape (bound in the strip's key context; the
// Kit's input propagates an Escape it does not consume, so the
// binding reaches the cancellation from the focused input).
gpui::actions!(dropterm_gpui, [CancelTabRename]);

/// A tab row's drag payload (drag-reorder): the dragged tab's id —
/// the drop target's own row decides the landing index.
#[derive(Clone, Copy)]
pub(crate) struct TabDrag(pub(crate) TabId);

// -- the drag preview's model (tab-drag-preview) --------------------------
//
// While a row is dragged the strip shows where it will land: the row
// lifts, the rows between its own slot and the pointer slide one slot
// toward its own place, and the landing slot opens under the pointer.
// The model is pure over what the strip painted last — the rows'
// x-ranges — and the pointer.

/// A tab row's drag as the strip previews it: the lifted tab, its own
/// index, the landing slot, the pointer, and the grip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DragPreview {
    /// The lifted tab.
    pub(crate) dragged: TabId,
    /// The lifted tab's index in the tab list, which stands still for
    /// the drag's whole life (the list changes only at the drop).
    pub(crate) from: usize,
    /// The landing slot: the index the dragged tab takes if the drop
    /// lands now. It starts at the lifted row's own index and follows
    /// the pointer ([`landing_index`]).
    pub(crate) to: usize,
    /// The pointer's x in window pixels: where the floating row floats.
    pub(crate) pointer_x: f32,
    /// Where in its row the pointer holds the lift — its x minus the
    /// row's left edge when the row lifted — so the floating row keeps
    /// the same grip on the pointer.
    pub(crate) grab_x: f32,
}

impl DragPreview {
    /// The preview as a row lifts: the landing slot is the row's own
    /// index until the pointer crosses a neighbor's midpoint.
    pub(crate) fn lift(dragged: TabId, from: usize, pointer_x: f32, grab_x: f32) -> Self {
        Self {
            dragged,
            from,
            to: from,
            pointer_x,
            grab_x,
        }
    }

    /// How far row `index` slides under this drag.
    pub(crate) fn shift(&self, index: usize) -> Shift {
        row_shift(self.from, self.to, index)
    }
}

/// Which way a row slides while a drag stands: one slot toward the
/// lifted row's own slot, or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shift {
    Left,
    None,
    Right,
}

/// How far row `index` slides while the tab at `from` is lifted toward
/// the slot at `to`: the rows between the two move one slot toward the
/// lifted row's own slot, and every other row — the lifted one included
/// — moves none. A slot equal to the lifted row's own moves nothing.
pub(crate) fn row_shift(from: usize, to: usize, index: usize) -> Shift {
    if from < index && index <= to {
        Shift::Left
    } else if to <= index && index < from {
        Shift::Right
    } else {
        Shift::None
    }
}

/// The pixels a displaced row travels: the lifted row's painted width
/// plus the row gap, which leaves the lifted row a gap on each side of
/// its landing.
pub(crate) fn slot_px(lifted_width: f32) -> f32 {
    lifted_width + BUTTON_GAP
}

/// The landing slot for a pointer at `pointer_x`, against `spans`: each
/// non-lifted row's painted x-range in the strip, in strip order. The
/// slot is the number of rows whose center lies left of the pointer, so
/// a row swaps with the slot once per crossing of its midpoint, in
/// either direction, and never again while the pointer rests in the
/// slot the swap opened.
pub(crate) fn landing_index(spans: &[(f32, f32)], pointer_x: f32) -> usize {
    spans
        .iter()
        .filter(|&&(start, end)| start.midpoint(end) < pointer_x)
        .count()
}

/// The drag's floating view: nothing at all. GPUI draws the drag's own
/// view at the cursor; the strip paints the lifted row itself
/// (tab-drag-preview), so this seat stays empty.
struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        gpui::div()
    }
}

/// A color's relative luminance (the WCAG definition) — the reference
/// bar's own one flip formula, ported: the strip's foreground picks by
/// it over the pane background.
pub(crate) fn relative_luminance(r: f32, g: f32, b: f32) -> f32 {
    fn channel(c: f32) -> f32 {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// An 8-bit channel triple as GPUI's color.
pub(crate) fn hsla(r: u8, g: u8, b: u8) -> gpui::Hsla {
    gpui::Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a: 1.,
    }
    .into()
}

/// The strip's paint pair — (background, foreground) — derived from
/// the terminal pane's effective background exactly like the reference
/// bar's `pane_colors`: the strip slightly darkened (×0.92, so the
/// bar reads as its own band instead of blending into the terminal),
/// and a foreground picked near-black or near-white by the
/// *background's* luminance, so labels and glyphs stay readable in
/// either scheme. `None` (no scheme background) falls back to
/// black/near-white — the dark-drawer default.
pub(crate) fn strip_pair(
    background: Option<alacritty_terminal::vte::ansi::Rgb>,
) -> (gpui::Hsla, gpui::Hsla) {
    let Some(bg) = background else {
        return (hsla(0, 0, 0), hsla(0xF5, 0xF5, 0xFF));
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a darkened 0..=255 channel: round keeps the nearest u8 and the value stays in range by construction"
    )]
    let dimmed = |channel: u8| (f32::from(channel) * 0.92).round() as u8;
    let luminance = relative_luminance(
        f32::from(bg.r) / 255.,
        f32::from(bg.g) / 255.,
        f32::from(bg.b) / 255.,
    );
    let foreground = if luminance > 0.5 {
        hsla(0x1B, 0x1B, 0x22)
    } else {
        hsla(0xF5, 0xF5, 0xFF)
    };
    (hsla(dimmed(bg.r), dimmed(bg.g), dimmed(bg.b)), foreground)
}

/// The readable ink over a resolved color: whichever of the strip
/// pair's two constants (#F5F5FF, #1B1B22) contrasts more against
/// this ground. Hosts paint text over mid-tone grounds here — the
/// accent dialog button over the scheme's `BrightBlue` — where the
/// strip's 0.5-luminance split mis-picks (GitHub's #58a6ff sits at
/// 0.37 and wants the dark ink, 6.7:1, not the light one, 2.3:1), so
/// the two WCAG ratios decide instead.
pub(crate) fn readable_on(background: gpui::Hsla) -> gpui::Hsla {
    let ground = background.to_rgb();
    let l = relative_luminance(ground.r, ground.g, ground.b);
    // Each ink's WCAG ratio against this ground (#F5F5FF ≈ 0.925
    // luminance, #1B1B22 ≈ 0.012 — hence the 0.975 and 0.062 terms).
    let light_ratio = 0.975 / (l + 0.05);
    let dark_ratio = (l + 0.05) / 0.062;
    if light_ratio >= dark_ratio {
        hsla(0xF5, 0xF5, 0xFF)
    } else {
        hsla(0x1B, 0x1B, 0x22)
    }
}

/// One rendered tab row: the pure presentation mapping of one tab
/// record (the headless-testable half of the bar).
#[derive(Debug, Clone)]
pub(crate) struct RowVm {
    pub(crate) id: TabId,
    /// The row's whole label: core's title prefix (pin, then
    /// attention marker) composed ahead of the resolved title.
    pub(crate) label: String,
    /// The tab's name (tab-rows spec): the title without its marks. A
    /// replaced tab's hover tip, since it lays no title of its own.
    pub(crate) name: String,
    /// The tab's label (tab-labels), when it has one: the marker a
    /// filled tab's hover tip carries ahead of its name. Distinct from
    /// `label` above, the row's whole painted text.
    pub(crate) tab_label: Option<TabLabel>,
    pub(crate) is_active: bool,
    pub(crate) is_pinned: bool,
    pub(crate) attention: Attention,
    /// The strip's decoration (panel-bands decision 13): the badge,
    /// the class, and the tip the decoration source answered for this
    /// tab.
    pub(crate) decoration: Option<TabDecoration>,
    /// The tab rows source's answer for this tab, laid (tab-rows
    /// spec). `None` on a tab the source did not answer; with no
    /// rows, the app's own tab wears the class and the wrap choice
    /// alone.
    pub(crate) content: Option<RowContent>,
}

/// What a tab rows source answered for one tab, laid (tab-rows spec):
/// the class, the wrap choice, and the rows that replace the app's
/// own title and badge.
#[derive(Debug, Clone)]
pub(crate) struct RowContent {
    pub(crate) class: Option<String>,
    pub(crate) wrap: bool,
    pub(crate) items: Vec<RowItem>,
}

impl RowContent {
    /// Whether the rows replace the app's own title and badge: a tab
    /// with no rows is the app's own, wearing its class and wrap
    /// choice alone.
    pub(crate) fn replaces(&self) -> bool {
        !self.items.is_empty()
    }
}

/// One item of a filled tab's content (tab-rows spec): a text row, or
/// a chip as the band paints it.
#[derive(Debug, Clone)]
pub(crate) enum RowItem {
    Text(RowText),
    Chip(crate::band::ChipVm),
}

/// A filled tab's text row (tab-rows spec), laid as a view's is: the
/// spans' runs, and the `row` node's resolved color and background.
#[derive(Debug, Clone)]
pub(crate) struct RowText {
    pub(crate) runs: Vec<RowRun>,
    pub(crate) color: Option<gpui::Hsla>,
    pub(crate) background: Option<gpui::Hsla>,
}

/// One styled span of a filled tab's text row. A span's color and
/// weight stay open when it set none: the tab's own paint them, and
/// only the row knows the tab ([`run_paint`]).
#[derive(Debug, Clone)]
pub(crate) struct RowRun {
    pub(crate) text: String,
    pub(crate) color: Option<gpui::Hsla>,
    pub(crate) background: Option<gpui::Hsla>,
    pub(crate) weight: Option<dropterm::core::style_engine::FontWeight>,
    pub(crate) slant: Option<dropterm::core::style_engine::FontSlant>,
    pub(crate) decoration: Option<dropterm::core::style_engine::TextDecoration>,
}

/// What a tab's own text wears (tab-rows spec, R10): the row's resolved
/// color, else the look's (full on the active tab, dimmed on the
/// others), and the rule's weight.
#[derive(Debug, Clone, Copy)]
struct TabText {
    color: gpui::Hsla,
    weight: Option<gpui::FontWeight>,
}

/// How one span of a filled tab's text row paints: the span's own color
/// and weight when it set them, else the `row` node's color, else the
/// tab's own. So an inactive tab's rows dim like its siblings' titles,
/// and a `tab.<class>` rule's `color` and `weight` reach a replaced tab.
fn run_paint(run: &RowRun, row: &RowText, tab: &TabText) -> (gpui::Hsla, Option<gpui::FontWeight>) {
    use dropterm::core::style_engine::FontWeight;
    (
        run.color.or(row.color).unwrap_or(tab.color),
        run.weight.map_or(tab.weight, |weight| {
            Some(match weight {
                FontWeight::Bold => gpui::FontWeight::BOLD,
                FontWeight::Normal => gpui::FontWeight::NORMAL,
            })
        }),
    )
}

/// The hover tip a filled tab shows (tab-labels): the tab's label
/// ahead of its name, the name alone when it has no label, and nothing
/// for an empty name — an undecorated tab tips nothing either. The
/// label rides ahead because it is the at-a-glance mark and the name
/// the detail.
pub(crate) fn filled_tab_tip(name: &str, label: Option<&TabLabel>) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    Some(match label {
        Some(label) => format!("{} · {name}", label.text),
        None => name.to_owned(),
    })
}

/// One tab's plain state — the GPUI-side record the shell's tab list
/// carries. Deliberately not core's `Tab`: that record owns a live
/// `Terminal` plus the session/paste state the libcosmic app tracks;
/// this frontend's pane owns the engine, so the record keeps only the
/// presentation state, with every transition resolved through core's
/// own calls.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabRecord {
    pub(crate) id: TabId,
    /// The resolved display title (core's `resolve_title` output,
    /// maintained at every apply point).
    pub(crate) title: String,
    /// The last OSC 0/2 report (`None` until the first, cleared by a
    /// reset or an empty payload) — the ask's material and never a
    /// title's (panel-bands ruling 33), stored by core's own rule.
    pub(crate) shell_title: Option<String>,
    /// The last script-resolved title (tab-titles spec): landed by the
    /// shell's drain, read through `resolve_title` (a tab is
    /// `Terminal N` unless a plugin names it), reset with the
    /// terminal on respawn.
    pub(crate) script_title: Option<String>,
    /// The decoration source's answer for this tab (panel-bands
    /// decision 13), landed by the shell's drain: a badge, a class,
    /// and a tip, never a label. The session saves none of it; the
    /// source answers again at the next launch.
    pub(crate) decoration: Option<TabDecoration>,
    /// The tab rows source's answer for this tab (tab-rows spec),
    /// landed by the shell's drain: the style class, the wrap choice,
    /// and the rows that replace the title and the badge. The session
    /// saves none of it; the source answers again at the next launch.
    pub(crate) content: Option<dropterm::core::tabs::TabContent>,
    /// The tab's working directory (the engine's `/proc` cwd read,
    /// the same input the libcosmic retitle path caches) — the cwd
    /// title modes' input.
    pub(crate) cwd: Option<PathBuf>,
    /// The tab's user rename (the inline rename's commit), which
    /// resolution never lets a shell report clobber (core's override
    /// rule).
    pub(crate) title_override: Option<String>,
    pub(crate) pinned: bool,
    /// The tab's label (tab-labels): a short text and the palette word
    /// its badge paints in. Saved with the session and carried by
    /// Duplicate and restore; never part of the title.
    pub(crate) label: Option<TabLabel>,
    pub(crate) attention: Attention,
    /// The last comm sampled running on this tab (gn-2, the frozen
    /// duration's pairing name — command-lifecycle OQ-1): per-tab,
    /// so a switch can never pair one tab's name with another's
    /// duration; an empty name is the honest floor.
    pub(crate) last_running_comm: Option<String>,
    /// The tab's pasted-image ledger (paste-ledger spec; gpui-parity
    /// Task 2): core's row type, one per image paste, existence-
    /// backed and deliberately not serialized (the rows die with the
    /// tab while the files outlive them in the paste cache).
    pub(crate) pasted_images: Vec<dropterm::core::tabs::PastedImage>,
    /// The profile id this tab launched under, if any (py-5): set at
    /// spawn — never on a plain or degraded arm — saved by the
    /// session and re-resolved by id at restore, exactly core's
    /// `Tab::profile` semantics on this frontend's record.
    pub(crate) profile: Option<String>,
    /// The session-ephemeral flag a `--cmd` spawn carries (py-5): the
    /// session saves the profile id and never this, the two facts
    /// being each other's opposite.
    pub(crate) ephemeral: bool,
    /// Whether this tab already posted a bell notification during the
    /// current hide period (gpui-parity Task 3): armed when a
    /// notification is posted, cleared for every tab when the surface
    /// is shown — so a bell storm yields one notification per tab per
    /// hide, and the next bell after a show notifies again.
    pub(crate) bell_notified: bool,
}

/// The shell's tab list: plain records plus the active index, with
/// every list behavior a [`dropterm::core::tabs`] call — insert
/// positions through `insert_new_tab`, activation and attention
/// clearing through core's `Attention` transition, titles through
/// `resolve_title`. The bar renders from it; nothing here duplicates
/// the model.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct TabList {
    tabs: Vec<TabRecord>,
    active: usize,
    next_id: u32,
}

/// Whether one latched working directory is a move a plugin is told
/// of: a known directory that differs from the last value latched for
/// the tab.
pub(crate) fn cwd_moved(previous: Option<&Path>, next: Option<&Path>) -> bool {
    next.is_some_and(|next| previous.is_none_or(|previous| previous != next))
}

impl TabList {
    /// Spawns a fresh tab record (the id-numbered `Terminal N`
    /// default title) at the configured position and activates it,
    /// returning its id. Insertion and activation are core's
    /// `insert_new_tab` semantics: `after_current` inserts beside the
    /// active tab (clamped to the end), else appends.
    pub(crate) fn spawn(&mut self, after_current: bool) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let tab = TabRecord {
            id,
            title: next_default_title(id),
            shell_title: None,
            script_title: None,
            decoration: None,
            content: None,
            cwd: None,
            title_override: None,
            pinned: false,
            label: None,
            attention: Attention::None,
            last_running_comm: None,
            pasted_images: Vec::new(),
            bell_notified: false,
            profile: None,
            ephemeral: false,
        };
        self.active = insert_new_tab(&mut self.tabs, self.active, after_current, tab);
        id
    }

    /// Records the spawn facts on the tab with `id` (py-5): the
    /// profile id the spawn ran under — `None` on every plain and
    /// degraded arm — and the session-ephemeral flag a `--cmd` spawn
    /// carries. Called by the one spawning body right after the pane
    /// boots; an unknown id records nothing.
    pub(crate) fn note_spawn_facts(&mut self, id: TabId, profile: Option<String>, ephemeral: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.profile = profile;
            tab.ephemeral = ephemeral;
        }
    }

    /// The profile id the tab with `id` launched under, `None` for an
    /// unknown id or a plain spawn — the session capture's and the
    /// band's profile-seat input (the caller resolves the id against
    /// the live config, never a stale name).
    pub(crate) fn profile_id_of(&self, id: TabId) -> Option<&str> {
        self.tabs
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.profile.as_deref())
    }

    /// Applies an in-place respawn's field half (py-5, core's
    /// `plan_respawn` product): the resolved title through the
    /// profile name, the cleared shell-title cache, the kept rename
    /// pin, the cleared attention and bell latch, and the persistent
    /// profile seat. An unknown id applies nothing (the caller keeps
    /// the live tab).
    pub(crate) fn apply_respawn(&mut self, id: TabId, fields: dropterm::core::tabs::RespawnFields) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.title = fields.title;
            tab.shell_title = None;
            tab.script_title = None;
            tab.title_override = fields.title_override;
            tab.attention = Attention::None;
            tab.bell_notified = false;
            tab.profile = fields.profile;
            tab.ephemeral = fields.ephemeral;
        }
    }

    /// The active tab's id, `None` while the list is empty.
    pub(crate) fn active_id(&self) -> Option<TabId> {
        self.tabs.get(self.active).map(|tab| tab.id)
    }

    /// The active tab's position — `(index, total)`, the status
    /// band's tab segment input; `None` while the list is empty.
    pub(crate) fn position(&self) -> Option<(usize, usize)> {
        Some((self.active, self.tabs.len())).filter(|&(_, total)| total > 0)
    }

    /// Records the comm sampled running on `id` (the band's frozen
    /// pairing input); an unknown id records nothing.
    pub(crate) fn note_running_comm(&mut self, id: TabId, comm: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.last_running_comm = Some(comm);
        }
    }

    /// The comm last sampled running on `id`, the frozen duration's
    /// pairing name.
    pub(crate) fn running_comm(&self, id: TabId) -> Option<String> {
        self.tabs
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.last_running_comm.clone())
    }

    /// Activates the tab with `id` — clearing its attention marker
    /// through core's transition — returning whether the active tab
    /// changed. An unknown id, or the already-active tab, changes
    /// nothing.
    pub(crate) fn select(&mut self, id: TabId) -> bool {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        if index == self.active {
            return false;
        }
        self.active = index;
        let tab = &mut self.tabs[index];
        tab.attention = tab.attention.on_activated();
        true
    }

    /// Latches the tab's report and its cwd — the two the tick polls
    /// — and returns whether either moved. The report is the ask's
    /// material and never a title's (panel-bands ruling 33: a tab is
    /// `Terminal N` unless a plugin names it), and no arm reads the
    /// cwd, so this never moves a title: an answer lands through
    /// [`Self::note_script_title`], a rename through
    /// [`Self::commit_rename`]. The shell feeds this on its tick.
    pub(crate) fn sync_title(
        &mut self,
        id: TabId,
        report: Option<String>,
        cwd: Option<PathBuf>,
    ) -> bool {
        // An empty report is a title clear — core's own storage rule.
        let shell_title = report.and_then(shell_title_from_report);
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        if tab.shell_title == shell_title && tab.cwd == cwd {
            return false;
        }
        tab.shell_title = shell_title;
        tab.cwd = cwd;
        true
    }

    /// Lands one script answer on the tab with `id` — the title
    /// drain's write path (tab-titles spec): the field takes the
    /// answer (`None` a nil, the default-title fallback; a string
    /// verbatim, the empty one included) and the display title
    /// re-resolves, returning whether the title moved. The user
    /// rename above it is untouched, and an unknown id lands nothing.
    pub(crate) fn note_script_title(&mut self, id: TabId, title: Option<String>) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        if tab.script_title == title {
            return false;
        }
        tab.script_title = title;
        let title = resolve_title(
            tab.script_title.as_deref(),
            tab.id,
            tab.title_override.as_deref(),
        );
        if tab.title == title {
            return false;
        }
        tab.title = title;
        true
    }

    /// Lands one tab's decoration, the tab-chips drain's write path
    /// (panel-bands decision 13): the field takes the answer (`None`
    /// clears it), and the display title never moves, since a
    /// decoration is a badge, a class, and a tip, and never a label.
    /// Returns whether the decoration moved; an unknown id lands
    /// nothing.
    pub(crate) fn note_decoration(&mut self, id: TabId, decoration: Option<TabDecoration>) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        if tab.decoration == decoration {
            return false;
        }
        tab.decoration = decoration;
        true
    }

    /// Lands one tab's content, the tab rows drain's write path
    /// (tab-rows spec): the field takes the answer (`None` is the
    /// app's own tab and clears it), and the display title never
    /// moves, since what a tab shows inside the row is the source's
    /// while the record's title stays the name the app asks with and
    /// shows on hover. Returns whether the content moved; an unknown
    /// id lands nothing.
    pub(crate) fn note_content(
        &mut self,
        id: TabId,
        content: Option<dropterm::core::tabs::TabContent>,
    ) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        if tab.content == content {
            return false;
        }
        tab.content = content;
        true
    }

    /// Returns every tab to the app's own (tab-rows spec, R11): the
    /// tab rows seat's report of no source clears each record's
    /// content. Returns whether any moved.
    pub(crate) fn clear_content(&mut self) -> bool {
        let mut moved = false;
        for tab in &mut self.tabs {
            moved |= tab.content.take().is_some();
        }
        moved
    }

    /// The tab rows source's ask material: one row per tab in strip
    /// order, [`Self::ask_rows`]' facts plus the tab's `name`, the
    /// title the strip shows (a user rename first, without the pin and
    /// attention marks), and its label.
    pub(crate) fn rows_asks(&self) -> Vec<dropterm::core::tabs::TabRowsAsk> {
        self.tabs
            .iter()
            .map(|tab| dropterm::core::tabs::TabRowsAsk {
                tab: tab.id.0,
                title: tab.shell_title.clone().unwrap_or_default(),
                name: tab.title.clone(),
                cwd: tab
                    .cwd
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned()),
                profile: tab.profile.clone(),
                label: tab.label.clone(),
            })
            .collect()
    }

    /// The tab chips sources' ask material (tab-labels): one row per
    /// tab in strip order, [`Self::ask_rows`]' facts plus the tab's
    /// label. The title provider's own ask keeps [`Self::ask_rows`],
    /// so a label change re-asks the chips sources and never the
    /// title provider.
    pub(crate) fn chips_ask_rows(&self) -> Vec<dropterm::core::tabs::TabChipsAsk> {
        self.tabs
            .iter()
            .map(|tab| dropterm::core::tabs::TabChipsAsk {
                tab: tab.id.0,
                title: tab.shell_title.clone().unwrap_or_default(),
                cwd: tab
                    .cwd
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned()),
                profile: tab.profile.clone(),
                label: tab.label.clone(),
            })
            .collect()
    }

    /// The ask material: one row per tab in strip order (the raw
    /// report, the folder, and the profile name), what the title
    /// provider's ctx and the decoration source's tab list are made
    /// of. The ask states diff each row against what they last sent.
    pub(crate) fn ask_rows(&self) -> Vec<dropterm::core::tabs::TabTitleAsk> {
        self.tabs
            .iter()
            .map(|tab| dropterm::core::tabs::TabTitleAsk {
                tab: tab.id.0,
                title: tab.shell_title.clone().unwrap_or_default(),
                cwd: tab
                    .cwd
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned()),
                profile: tab.profile.clone(),
            })
            .collect()
    }

    /// The bar's view model: one row per tab, active flagged, labels
    /// composed through core's `title_prefix` and `one_line`: the
    /// marks ahead of a title that lays on one line whatever it
    /// carries.
    pub(crate) fn rows(&self) -> Vec<RowVm> {
        let active = self.active;
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| RowVm {
                id: tab.id,
                label: format!(
                    "{}{}",
                    title_prefix(tab.pinned, tab.attention),
                    one_line(&tab.title)
                ),
                name: one_line(&tab.title),
                tab_label: tab.label.clone(),
                is_active: index == active,
                is_pinned: tab.pinned,
                attention: tab.attention,
                decoration: tab.decoration.clone(),
                // The shell lays the content per frame; it needs the
                // engine and the palette.
                content: None,
            })
            .collect()
    }

    /// The tab records in strip order (the shell maps them to their
    /// panes).
    pub(crate) fn records(&self) -> &[TabRecord] {
        &self.tabs
    }

    /// Closes the tab with `id` through core's close decision — the
    /// successor activation and the never-empty respawn signal —
    /// returning `None` for an unknown id. The successor's attention
    /// marker retires through core's activation transition (the close
    /// implies a switch, exactly like a click would). Task 1's use is
    /// the spawn-failure rollback; the close flow layers the confirm
    /// gate and pane teardown around the same core call.
    pub(crate) fn close(&mut self, id: TabId) -> Option<CloseDecision> {
        let index = self.tabs.iter().position(|tab| tab.id == id)?;
        let decision = close_tab(&mut self.tabs, index, self.active)?;
        self.active = decision.next_active;
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.attention = tab.attention.on_activated();
        }
        Some(decision)
    }

    /// Commits an inline rename of the tab with `id` through core —
    /// a non-empty draft becomes the user rename (shown at once, safe
    /// from every later answer), an empty one is the explicit clear
    /// that returns the standing answer, or the default — returning
    /// whether the tab exists.
    pub(crate) fn commit_rename(&mut self, id: TabId, new_title: &str) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        let mut title = std::mem::take(&mut tab.title);
        commit_rename(
            tab.script_title.as_deref(),
            tab.id,
            &mut title,
            &mut tab.title_override,
            new_title,
        );
        tab.title = title;
        true
    }

    /// Applies a completed tab drag: the tab with `id` moves to `to`
    /// through core's reorder, whose identity rule keeps whichever tab
    /// was active active. A pinned tab refuses the move (it stays
    /// put, the reference bar's ruling 4), and a no-op drop — unknown
    /// id, the tab's own slot, an out-of-range target — reports no
    /// change.
    pub(crate) fn move_to(&mut self, id: TabId, to: usize) -> bool {
        let Some(from) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        if self.tabs[from].pinned || from == to || to >= self.tabs.len() {
            return false;
        }
        self.active = reorder_tabs(&mut self.tabs, self.active, from, to);
        true
    }

    /// Nudges the tab with `id` one slot toward `direction` — the
    /// per-tab menu's Move rows — clamping at the edge through core's
    /// own `move_target`, with the same pinned refusal and active
    /// identity rule as a drag.
    pub(crate) fn move_by(&mut self, id: TabId, direction: MoveDirection) -> bool {
        let Some(from) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        if self.tabs[from].pinned {
            return false;
        }
        let Some(to) = move_target(from, self.tabs.len(), direction) else {
            return false;
        };
        self.active = reorder_tabs(&mut self.tabs, self.active, from, to);
        true
    }

    /// Flips the pin of the tab with `id` — the per-tab menu's
    /// Pin/Unpin row, the one surface that arms a pin — returning
    /// whether the tab exists.
    pub(crate) fn toggle_pin(&mut self, id: TabId) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.pinned = !tab.pinned;
        true
    }

    /// Writes the tab's label (tab-labels): `Some` replaces whatever
    /// stood, `None` clears it — one label per tab, never a title
    /// move. Returns whether the tab exists; an unknown id writes
    /// nothing.
    pub(crate) fn set_label(&mut self, id: TabId, label: Option<TabLabel>) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.label = label;
        true
    }

    /// Spawns a duplicate of the tab with `source` — a fresh record
    /// (never the running terminal) in the source's cwd carrying its
    /// rename pin, landing after the *active* tab and activated, the
    /// reference `duplicate-tab` semantics. A missing source spawns
    /// the plain default record (the keybind's empty-list behavior).
    pub(crate) fn spawn_duplicate(&mut self, source: TabId) -> TabId {
        let (cwd, title_override, label) =
            self.tabs
                .iter()
                .find(|tab| tab.id == source)
                .map_or((None, None, None), |tab| {
                    (
                        tab.cwd.clone(),
                        tab.title_override.clone(),
                        tab.label.clone(),
                    )
                });
        let id = TabId(self.next_id);
        self.next_id += 1;
        let mut tab = TabRecord {
            id,
            title: next_default_title(id),
            shell_title: None,
            script_title: None,
            decoration: None,
            content: None,
            cwd,
            last_running_comm: None,
            pasted_images: Vec::new(),
            bell_notified: false,
            title_override,
            pinned: false,
            label,
            attention: Attention::None,
            profile: None,
            ephemeral: false,
        };
        tab.title = resolve_title(
            tab.script_title.as_deref(),
            tab.id,
            tab.title_override.as_deref(),
        );
        self.active = insert_new_tab(&mut self.tabs, self.active, true, tab);
        id
    }

    /// Resolves a close sweep's targets through core — pinned
    /// neighbors skipped — as ids in descending strip order, so the
    /// shell's closes never shift a later target's index. An unknown
    /// anchor sweeps nothing.
    pub(crate) fn close_sweep(&self, id: TabId, sweep: CloseSweep) -> Vec<TabId> {
        let Some(anchor) = self.tabs.iter().position(|tab| tab.id == id) else {
            return Vec::new();
        };
        sweep_targets(&self.tabs, anchor, sweep, |tab| tab.pinned)
            .into_iter()
            .rev()
            .map(|index| self.tabs[index].id)
            .collect()
    }

    /// Lands the pane's polled attention signals on the tab with `id`
    /// through core's transitions — but only while the tab is
    /// inactive: the active tab is the one the user is already
    /// looking at and never accrues a marker.
    pub(crate) fn note_attention(&mut self, id: TabId, bell: bool, output: bool) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        if index == self.active {
            return;
        }
        let tab = &mut self.tabs[index];
        if output {
            tab.attention = tab.attention.on_activity();
        }
        if bell {
            tab.attention = tab.attention.on_bell();
        }
    }

    /// Spawns one restored tab (gpui-parity Task 3, the session
    /// restore's record; py-5 added the profile seat): appended at
    /// the list's end in the plan's order, carrying the saved chrome
    /// verbatim — the resolved title, the rename pin, the saved pin —
    /// and the profile id the plan re-resolved (a saved id the config
    /// no longer carries restores plain, the plan's own rule).
    pub(crate) fn spawn_restored(
        &mut self,
        title: String,
        title_override: Option<String>,
        pinned: bool,
        cwd: Option<PathBuf>,
        profile: Option<String>,
        label: Option<TabLabel>,
    ) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(TabRecord {
            id,
            title,
            shell_title: None,
            script_title: None,
            decoration: None,
            content: None,
            cwd,
            title_override,
            pinned,
            label,
            attention: Attention::None,
            last_running_comm: None,
            pasted_images: Vec::new(),
            bell_notified: false,
            profile,
            ephemeral: false,
        });
        id
    }

    /// Activates the index (the restore plan's clamped active seat):
    /// out of range changes nothing.
    pub(crate) fn activate_index(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    /// The active tab's index — the session capture's `active` input.
    pub(crate) fn active_index(&self) -> usize {
        self.active
    }

    /// Whether the tab with `id` holds its bell-notification latch —
    /// `false` for an unknown id (never a notification for a ghost).
    pub(crate) fn bell_latched(&self, id: TabId) -> bool {
        self.tabs
            .iter()
            .find(|tab| tab.id == id)
            .is_some_and(|tab| tab.bell_notified)
    }

    /// Arms the bell-notification latch on the tab with `id` (one
    /// notification per tab per hide period); an unknown id arms
    /// nothing.
    pub(crate) fn note_bell_notified(&mut self, id: TabId) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.bell_notified = true;
        }
    }

    /// Clears every tab's bell-notification latch — the show
    /// transition's arm (a re-hidden surface notifies again).
    pub(crate) fn clear_bell_latches(&mut self) {
        for tab in &mut self.tabs {
            tab.bell_notified = false;
        }
    }

    /// Records one image paste on the tab with `id` (the
    /// [`PaneSignal::ImagePasted` funnel): core's `PastedImage` row —
    /// the stamp from the pasted filename, the dimensions from a
    /// header-only read of the bytes. An unknown id records nothing.
    pub(crate) fn note_pasted_image(&mut self, id: TabId, path: PathBuf, bytes: &[u8]) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        self.tabs[index]
            .pasted_images
            .push(dropterm::core::tabs::PastedImage::new(path, bytes));
    }

    /// The tab with `id`'s pasted-image ledger (the panel's rows and
    /// the band chip's count), `None` for an unknown id.
    pub(crate) fn pasted_images(&self, id: TabId) -> Option<&[dropterm::core::tabs::PastedImage]> {
        self.tabs
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| tab.pasted_images.as_slice())
    }

    /// Drops the pasted-image row owning `path` from the tab with
    /// `id` (the panel's Delete verb's model half, the reference
    /// `forget_pasted_image`'s record side): the row and nothing else
    /// — the cache file is the caller's best-effort concern. Returns
    /// whether a row dropped; an unknown id or path owns nothing.
    pub(crate) fn forget_pasted_image(&mut self, id: TabId, path: &std::path::Path) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        let before = tab.pasted_images.len();
        tab.pasted_images.retain(|row| row.path != path);
        before != tab.pasted_images.len()
    }

    /// The records mutably — the tests' state seeding (pinned flags,
    /// attention markers); every runtime write goes through a named
    /// core-routed method above.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the tests seed tab state through it; runtime writes are named methods"
        )
    )]
    pub(crate) fn tabs_mut(&mut self) -> &mut Vec<TabRecord> {
        &mut self.tabs
    }
}

// -- the per-tab menu (Task 2's interactions) -------------------------

/// One pick the per-tab context menu can publish, carried with the
/// right-pressed tab's id. The host rows route to a core call through
/// the shell (the reference bar's `TabMenuPick` whole, py-5 landing the
/// Switch Profile section its spawn path was waiting for); a plugin's
/// row rides the shell to the host's `RunCommand`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TabMenuPick {
    /// The default spawn — the `+`'s funnel.
    NewTab,
    /// Inline rename of the clicked tab (no activation side effect).
    Rename,
    /// Duplicate the clicked tab — cwd and rename pin read from it,
    /// after-active landing, the duplicate activated.
    Duplicate,
    /// Flip the clicked tab's pin.
    Pin,
    /// The Switch Profile section's header: muted, non-clickable — a
    /// press only dismisses, like every muted row.
    SwitchProfileHeader,
    /// Respawn the clicked tab in place under the profile at the
    /// config index (slot, activation, and rename pin kept).
    SwitchProfile(usize),
    /// Nudge the clicked tab one slot toward the direction, clamping
    /// at the edge.
    Move(MoveDirection),
    /// Close the clicked tab through the gated front door.
    Close,
    /// Close every tab but the clicked one, through the same gate.
    CloseOthers,
    /// Close every tab right of the clicked one, through the same
    /// gate.
    CloseRight,
    /// A plugin's `tab-menu` row (plugin-tab-menu spec): the command's
    /// name alone, run on the clicked tab. The host dispatches by name,
    /// one live seat per name, so the pick carries nothing else.
    Command(String),
}

/// One rendered row of the per-tab context menu: its label, the pick
/// a press publishes, whether it renders active (edge-clamped moves
/// and refusals render muted — the GNOME disabled-row rule), and
/// whether a separator line renders above it. Plain data, composed
/// headless.
#[derive(Debug, Clone)]
pub(crate) struct TabMenuRow {
    pub(crate) label: String,
    pub(crate) pick: TabMenuPick,
    pub(crate) enabled: bool,
    pub(crate) separated: bool,
}

/// One entry of the per-tab context menu (plugin-tab-menu spec): one
/// row, or the `Plugins` parent entry, whose flat submenu lays the
/// plugin rows. Plain data, composed headless.
#[derive(Debug, Clone)]
pub(crate) enum TabMenuEntry {
    Row(TabMenuRow),
    Plugins(Vec<TabMenuRow>),
}

impl TabMenuEntry {
    /// Whether a divider renders above this entry: a row's own flag,
    /// and always so for the `Plugins` parent, which stands between the
    /// moves and the Close group.
    fn separated(&self) -> bool {
        match self {
            TabMenuEntry::Row(row) => row.separated,
            TabMenuEntry::Plugins(_) => true,
        }
    }
}

/// The per-tab context menu's entries for the tab at `tab_index` of
/// `tab_count`, `pinned` naming that tab's pin state, `profiles`
/// the config's list and `plugin_rows` the plugin rows the shell
/// composed for this tab's own scope (plugin-tab-menu spec): the
/// reference bar's composition whole (py-5 lands the Switch Profile
/// section): New Tab leads, the clicked-tab cluster follows with
/// Pin/Unpin labeled by the flip in store, the Switch Profile section
/// renders exactly while ≥1 profile exists (the muted header plus one
/// row per profile in config order), moves mute at the edges they
/// clamp at and — a pinned tab staying put — for a pinned target, whose
/// own Close Tab row mutes with them (the close front door's refusal,
/// rendered), and Close Tabs to the Right is omitted at the rightmost
/// tab (the row would always no-op there). One `Plugins` entry stands
/// between the moves and the Close group, behind its own divider, only
/// while a plugin row stands for the tab, so an empty submenu never
/// renders.
pub(crate) fn tab_menu_rows(
    profile_names: &[String],
    tab_count: usize,
    tab_index: usize,
    pinned: bool,
    plugin_rows: &[PluginTabMenuRow],
) -> Vec<TabMenuEntry> {
    let row = |label: &str, pick: TabMenuPick, enabled: bool, separated: bool| {
        TabMenuEntry::Row(TabMenuRow {
            label: label.to_string(),
            pick,
            enabled,
            separated,
        })
    };
    let mut rows = vec![
        row("New Tab", TabMenuPick::NewTab, true, false),
        row("Rename Tab", TabMenuPick::Rename, true, true),
        row("Duplicate Tab", TabMenuPick::Duplicate, true, false),
        row(
            if pinned { "Unpin Tab" } else { "Pin Tab" },
            TabMenuPick::Pin,
            true,
            false,
        ),
    ];
    // The Switch Profile section: the reference composition's own
    // shape — the muted, separated header plus one enabled row per
    // profile, surfacing profiles exactly once.
    if !profile_names.is_empty() {
        rows.push(row(
            "Switch Profile",
            TabMenuPick::SwitchProfileHeader,
            false,
            true,
        ));
        rows.extend(
            profile_names
                .iter()
                .enumerate()
                .map(|(index, name)| row(name, TabMenuPick::SwitchProfile(index), true, false)),
        );
    }
    rows.push(row(
        "Move Tab Left",
        TabMenuPick::Move(MoveDirection::Left),
        !pinned && tab_index > 0,
        true,
    ));
    rows.push(row(
        "Move Tab Right",
        TabMenuPick::Move(MoveDirection::Right),
        !pinned && tab_index + 1 < tab_count,
        false,
    ));
    // The `Plugins` entry's submenu: the tab's plugin rows as they
    // were composed, every one live and none divided from the next.
    if !plugin_rows.is_empty() {
        rows.push(TabMenuEntry::Plugins(
            plugin_rows
                .iter()
                .map(|row| TabMenuRow {
                    label: row.row.label.clone(),
                    pick: TabMenuPick::Command(row.row.command.clone()),
                    enabled: true,
                    separated: false,
                })
                .collect(),
        ));
    }
    rows.push(row("Close Tab", TabMenuPick::Close, !pinned, true));
    rows.push(row(
        "Close Other Tabs",
        TabMenuPick::CloseOthers,
        true,
        false,
    ));
    // The rightmost tab's Close-Right row would always no-op: hidden,
    // not muted (the reference bar's Firefox hide rule).
    if tab_index + 1 < tab_count {
        rows.push(row(
            "Close Tabs to the Right",
            TabMenuPick::CloseRight,
            true,
            false,
        ));
    }
    rows
}

/// The per-tab menu's items from its composed entries: each behind its
/// divider, a press on a row publishing its pick for the tab, and the
/// `Plugins` entry opening a flat submenu on the Kit's path, the way
/// the terminal menu builds its folders.
fn tab_menu_items(
    menu: PopupMenu,
    entries: Vec<TabMenuEntry>,
    tab: TabId,
    on_menu_pick: &MenuPickFn,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<PopupMenu>,
) -> PopupMenu {
    let mut menu = menu;
    for entry in entries {
        if entry.separated() {
            menu = menu.separator();
        }
        menu = match entry {
            TabMenuEntry::Row(row) => tab_menu_item(menu, row, tab, on_menu_pick),
            TabMenuEntry::Plugins(rows) => {
                let on_menu_pick = std::rc::Rc::clone(on_menu_pick);
                let folder = PopupMenu::build(window, cx, |menu, _window, _cx| {
                    rows.into_iter().fold(menu, |menu, row| {
                        tab_menu_item(menu, row, tab, &on_menu_pick)
                    })
                });
                menu.item(PopupMenuItem::submenu("Plugins", folder))
            }
        };
    }
    menu
}

/// One row of the per-tab menu as the Kit lays it: muted where a press
/// would refuse, and a press publishing the row's pick for the tab.
fn tab_menu_item(
    menu: PopupMenu,
    row: TabMenuRow,
    tab: TabId,
    on_menu_pick: &MenuPickFn,
) -> PopupMenu {
    let TabMenuRow {
        label,
        pick,
        enabled,
        ..
    } = row;
    let on_menu_pick = std::rc::Rc::clone(on_menu_pick);
    menu.item(
        PopupMenuItem::new(label)
            .disabled(!enabled)
            .on_click(move |_event, window, cx| on_menu_pick(tab, pick.clone(), window, cx)),
    )
}

/// One row of the `+` affordance's right-press dropdown: the launch a
/// pick publishes — `None` is the plain default spawn (the `+`'s own
/// left-press funnel), `Some(index)` launches the profile at the
/// config index. Plain data, composed headless (the reference
/// `DropdownRow`).
pub(crate) struct DropdownRow {
    pub(crate) label: String,
    pub(crate) profile: Option<usize>,
}

/// The `+` dropdown's rows (py-5): row 0 is the plain `New Tab` (the
/// default spawn — the `+`'s left-press semantics), then one row per
/// profile in config order — the context-menu submenu's composition.
/// An empty profile list yields no rows: zero profiles, no dropdown
/// (the flat-menu ruling; a right press on the `+` no-ops).
pub(crate) fn dropdown_rows(profile_names: &[String]) -> Vec<DropdownRow> {
    if profile_names.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![DropdownRow {
        label: "New Tab".to_string(),
        profile: None,
    }];
    rows.extend(
        profile_names
            .iter()
            .enumerate()
            .map(|(index, name)| DropdownRow {
                label: name.clone(),
                profile: Some(index),
            }),
    );
    rows
}

/// The close gate's decision (the reference bar's criterion 3): the
/// in-surface confirmation waits only when the toggle is on AND a
/// foreground child is running — either input false closes
/// immediately, today's behavior. Pure so the truth table stays
/// headless-testable.
pub(crate) fn confirm_needed(enabled: bool, foreground_running: bool) -> bool {
    enabled && foreground_running
}

// -- the strip element ------------------------------------------------
//
// The presentation constants port the reference bar's `METRICS` (the
// libcosmic bar keeps them constants rather than theme values so its
// pure layout stays deterministic; the same numbers keep the two
// frontends' strips the same size).

/// Horizontal padding inside a tab button, on each side.
const BUTTON_PADDING_X: f32 = 10.0;
/// The bar's breathing above and below its rows: the lane's own room
/// stands only on the edge facing the pane (the hairline and the
/// handle, `band.rs`), so the bar keeps the pills off both of its own
/// edges — and mirrors the frame's own room
/// ([`crate::band::HANDLE_ROOM`]) into the free edge, whose outside
/// has nothing beyond, so both gaps read the same. The strip band's
/// height carries it (`STRIP_BAND_HEIGHT`, its floor too), so the
/// pills never lose the room to it.
const STRIP_PAD_Y: f32 = 6.0;
/// Gap between consecutive tab buttons, and around the corner
/// affordances.
const BUTTON_GAP: f32 = 4.0;
/// Side length of the square close/`+`/gear glyph targets.
const GLYPH_SIZE: f32 = 24.0;
/// The painted icon's size (user-ruled 2026-11-20 at a 16x16 floor,
/// raised to full size 2026-11-22): every icon glyph paints at 24px,
/// never the strip's 14px text size it would otherwise inherit — the
/// glyph fills its target square instead of floating inside it.
const GLYPH_FONT_SIZE: f32 = 24.0;
/// Title text size in logical pixels.
const TITLE_FONT_SIZE: f32 = 14.0;
/// A tab button's width band. A row never squeezes: it lays at the
/// width its own title asks for, inside this band, whatever stands
/// beside it, and the row area scrolls what does not fit. The floor
/// keeps a short title tellable: the row's chrome alone (the two
/// paddings, the gap, the close glyph) takes 50 px, and the rest holds
/// the default title, `Terminal 30`, whole at 14 px in the UI sans
/// (77 px in Noto Sans). An empty title lays at the same floor. Widest
/// no matter how long the title: past the cap the title lays on one
/// line, cut with an ellipsis (owner ruling 2026-12-03).
const MIN_BUTTON_WIDTH: f32 = 128.0;
const MAX_BUTTON_WIDTH: f32 = 200.0;
/// The hairline's alpha — the strip foreground at low strength,
/// hierarchy by alpha, never a new hue (the reference bar's
/// `BORDER_ALPHA`). Every band's frame paints it on the edge facing
/// the pane (`band.rs`), and the close-confirm card on its own edge.
pub(crate) const BORDER_ALPHA: f32 = 0.3;

/// The strip's select callback: one tab id into the shell.
type SelectFn = std::rc::Rc<dyn Fn(TabId, &mut gpui::Window, &mut gpui::App)>;
/// The strip's close callback: one tab id into the shell's gated
/// front door (the `×` glyph's press and the row's middle-click).
type CloseFn = std::rc::Rc<dyn Fn(TabId, &mut gpui::Window, &mut gpui::App)>;
/// The strip's corner-affordance callbacks (`+`, the hide button, gear).
type CornerFn = std::rc::Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>;
/// The strip's rename trigger: one tab id (a double-click on the row).
type RenameFn = std::rc::Rc<dyn Fn(TabId, &mut gpui::Window, &mut gpui::App)>;
/// The strip's drag-start callback (tab-drag-preview): the lifted tab
/// and where in its row the pointer holds it.
type DragStartFn = std::rc::Rc<dyn Fn(TabId, f32, &mut gpui::Window, &mut gpui::App)>;
/// The strip's drag-hover callback (tab-drag-preview): the lifted tab,
/// the landing slot the pointer stands over, and the pointer's x.
type DragHoverFn = std::rc::Rc<dyn Fn(TabId, usize, f32, &mut gpui::Window, &mut gpui::App)>;
/// The strip's completed-drag callback (reorder): the dragged tab id,
/// which lands at the slot its preview showed.
type MoveFn = std::rc::Rc<dyn Fn(TabId, &mut gpui::Window, &mut gpui::App)>;
/// The strip's per-tab menu pick: the right-pressed tab id and the
/// picked row.
type MenuPickFn = std::rc::Rc<dyn Fn(TabId, TabMenuPick, &mut gpui::Window, &mut gpui::App)>;
/// The strip's rename cancellation (the focused input's Escape).
type CancelRenameFn = std::rc::Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>;
/// The strip's `+`-dropdown pick: the row's profile slot — `None` is
/// the plain default spawn (the `+`'s own funnel), `Some(index)`
/// launches the profile at the config index.
type PlusMenuFn = std::rc::Rc<dyn Fn(Option<usize>, &mut gpui::Window, &mut gpui::App)>;

/// The hide button the shell hands the strip (close-button spec, R1,
/// R5, 2026-11-30): a ready icon and tip, or nothing. The strip
/// resolves neither the edge nor the chord; it lays what it is given,
/// left of the gear.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HideButton {
    /// The arrow, by the terminal's edge (R2).
    pub(crate) icon: IconName,
    /// What the hover shows: the hide action's name and its chord.
    pub(crate) tip: gpui::SharedString,
}

/// The hide button's icon (close-button spec, R2): an arrow pointing
/// where the terminal goes, so the button reads the same on either
/// edge. Both icons are in the Kit's default set; nothing ships.
pub(crate) fn hide_button_icon(edge: Edge) -> IconName {
    match edge {
        Edge::Top => IconName::ChevronUp,
        Edge::Bottom => IconName::ChevronDown,
    }
}

/// One frame's resolved strip styles (style-engine SE3): the
/// `tabstrip` background and each row's `tab`/`tab.active` paint —
/// the render seam's pure half, the headless pins' entry.
fn resolve_strip_styles(
    engine: &std::cell::Ref<dropterm::core::style_engine::StyleSet>,
    palette: &crate::band::ScriptPalette,
    rows: &[RowVm],
) -> (Option<gpui::Hsla>, Vec<TabStyle>) {
    use dropterm::core::slots::SlotColor;
    let resolve_color = |value: &SlotColor| match value {
        SlotColor::Token(token) => palette.color(token),
        SlotColor::Hex(hex) => crate::band::parse_hex(hex),
    };
    let strip_style = engine.resolve(&dropterm::core::style_engine::StyleNode {
        element: "tabstrip",
        classes: &[],
        id: None,
        inline: &[],
    });
    let strip_background = strip_style.background.as_ref().and_then(resolve_color);
    let tab_styles = rows
        .iter()
        .map(|row| {
            // The active row's class, the decoration's (panel-bands
            // decision 13), and the content's (tab-rows spec, R10) all
            // ride the node, so a `tab.<class>` rule reaches that row
            // alone. A replaced tab wears no badge and none of the
            // badge hook's class (R9).
            let mut classes: Vec<&str> = Vec::with_capacity(3);
            if row.is_active {
                classes.push("active");
            }
            if !row.content.as_ref().is_some_and(RowContent::replaces)
                && let Some(class) = row
                    .decoration
                    .as_ref()
                    .and_then(|decoration| decoration.class.as_deref())
            {
                classes.push(class);
            }
            if let Some(class) = row
                .content
                .as_ref()
                .and_then(|content| content.class.as_deref())
            {
                classes.push(class);
            }
            let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "tab",
                classes: &classes,
                id: None,
                inline: &[],
            });
            // The badge's own node (tab-labels) wears the row's
            // classes, so a `tab-badge.<class>` rule colors the badge
            // alone; unresolved leaves the Tag's look.
            let badge = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "tab-badge",
                classes: &classes,
                id: None,
                inline: &[],
            });
            TabStyle {
                color: resolved.color.as_ref().and_then(resolve_color),
                weight: resolved.weight.map(|weight| match weight {
                    dropterm::core::style_engine::FontWeight::Bold => gpui::FontWeight::BOLD,
                    dropterm::core::style_engine::FontWeight::Normal => gpui::FontWeight::NORMAL,
                }),
                background: resolved.background.as_ref().and_then(resolve_color),
                badge_color: badge.color.as_ref().and_then(resolve_color),
                badge_background: badge.background.as_ref().and_then(resolve_color),
            }
        })
        .collect();
    (strip_background, tab_styles)
}

/// One tab row's resolved style (SE3): the cascade's answer for
/// that row's `tab` node — `None` leaves today's look — and for its
/// `tab-badge` node (tab-labels), which colors the badge alone.
#[derive(Debug, Clone, Copy)]
struct TabStyle {
    color: Option<gpui::Hsla>,
    weight: Option<gpui::FontWeight>,
    background: Option<gpui::Hsla>,
    badge_color: Option<gpui::Hsla>,
    badge_background: Option<gpui::Hsla>,
}

/// The lines a wrapping tab has room for (TR12): the row's height over
/// a title line's, never under one.
fn lines_that_fit(row_height: f32, line_height: f32) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a line count off a floor that is at least one"
    )]
    #[expect(
        clippy::cast_sign_loss,
        reason = "the same floor, clamped at one, is positive by construction"
    )]
    {
        (row_height / line_height).floor().max(1.) as usize
    }
}

/// What fills a tab row's background (tab-rows spec, TR13): the active
/// row keeps its highlight over a class fill, an inactive row wears
/// the fill its class resolved, and any other row paints none.
fn row_fill(is_active: bool, style: TabStyle, active_pill: gpui::Hsla) -> Option<gpui::Hsla> {
    if is_active {
        Some(active_pill)
    } else {
        style.background
    }
}

/// The rows the strip last brought into view: the active row, and the
/// row hosting the open rename (whose editor claims the full max width,
/// so a row at the right edge would otherwise grow out of the
/// viewport). `None` while the strip has no such row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Revealed {
    active: Option<usize>,
    renaming: Option<usize>,
}

/// The strip's scroll state, the shell's across frames and across the
/// band's hides: the row area's handle and the rows it last revealed —
/// the memory that keeps a reveal to a change of those rows, never a
/// per-frame snap that would fight the user's own scrolling.
#[derive(Debug, Default)]
pub(crate) struct StripScroll {
    handle: gpui::ScrollHandle,
    revealed: std::cell::Cell<Option<Revealed>>,
}

impl StripScroll {
    /// The landing slot for a pointer at `pointer_x` while `lifted` is
    /// dragged, read against the rows as the scroller last laid them
    /// (its tracked handle's own child bounds): [`landing_index`] over
    /// every other row's painted span. `None` before the scroller's
    /// first prepaint.
    fn landing_for(&self, rows: &[TabId], lifted: TabId, pointer_x: gpui::Pixels) -> Option<usize> {
        let mut spans = Vec::with_capacity(rows.len().saturating_sub(1));
        for (index, id) in rows.iter().enumerate() {
            if *id == lifted {
                continue;
            }
            let bounds = self.handle.bounds_for_item(index)?;
            spans.push((
                f32::from(bounds.origin.x),
                f32::from(bounds.origin.x + bounds.size.width),
            ));
        }
        Some(landing_index(&spans, f32::from(pointer_x)))
    }

    /// Row `index`'s painted bounds as the scroller last laid them, and
    /// the row area's own bounds: the floating row's seat and its clip.
    fn row_bounds(&self, index: usize) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.handle.bounds_for_item(index)
    }

    fn area(&self) -> gpui::Bounds<gpui::Pixels> {
        self.handle.bounds()
    }

    /// Whether the scroller has painted once: GPUI answers a
    /// `scroll_to_item` in prepaint from a flag the scroller's own
    /// paint raises, so a reveal asked before that first paint is
    /// dropped.
    fn painted(&self) -> bool {
        self.handle.bounds().size.width > gpui::px(0.)
    }

    /// Bring a row into view when it is new to its seat: the renamed
    /// row while a rename just opened, else the active one when the
    /// activation just moved. The scroller moves the least that shows
    /// the row whole. A rename that ends moves nothing — the view
    /// stays where the user left it. Returns `true` while the ask
    /// waits on the scroller's first paint, so the caller renders one
    /// more frame and asks again.
    fn reveal(&self, now: Revealed) -> bool {
        let before = self.revealed.get();
        let renamed_now = now
            .renaming
            .is_some_and(|row| before.is_none_or(|before| before.renaming != Some(row)));
        let moved = now
            .active
            .is_some_and(|row| before.is_none_or(|before| before.active != Some(row)));
        let target = if renamed_now {
            now.renaming
        } else if moved {
            now.active
        } else {
            None
        };
        let Some(row) = target else {
            self.revealed.set(Some(now));
            return false;
        };
        if !self.painted() {
            return true;
        }
        self.revealed.set(Some(now));
        self.handle.scroll_to_item(row);
        false
    }
}

/// The tab strip element, the strip band's section (panel-bands
/// decision 12): one row filling the band's frame — the tab buttons
/// and the chips of the views docked in the band, in a row area that
/// scrolls once they outgrow it, then the `+` and gear pinned at the
/// right corner. The frame owns the height, the hairline, and the
/// side (`band.rs`); the rows, the `+`, and the gear lay from two tabs
/// on. A row never squeezes: each lays at the width its own title asks
/// for, inside [`MIN_BUTTON_WIDTH`]..=[`MAX_BUTTON_WIDTH`], and once the
/// rows outgrow the row area it scrolls (a wheel, a trackpad, or the
/// reveal that brings the active row into view) while the corner never
/// leaves the strip. Built per frame by the shell from the tab list's view
/// model; every behavior is a callback into the shell, and the scroll
/// state is the shell's [`StripScroll`].
#[derive(IntoElement)]
pub(crate) struct TabBarView {
    rows: Vec<RowVm>,
    strip: gpui::Hsla,
    fg: gpui::Hsla,
    /// The row area's scroll state, shared with the shell that owns
    /// it across frames.
    scroll: std::rc::Rc<StripScroll>,
    /// The docked views' chips (panel-bands decision 14): one slot,
    /// after the last tab row and before the `+`. The shell builds
    /// the chips; the section lays them.
    docked: Vec<gpui::AnyElement>,
    on_select: SelectFn,
    on_close: CloseFn,
    on_rename: RenameFn,
    /// The strip's drag-start, drag-hover, and drop callbacks
    /// (tab-drag-preview): the shell owns the drag, the strip reports.
    on_drag_start: DragStartFn,
    on_drag_hover: DragHoverFn,
    on_move: MoveFn,
    on_menu_pick: MenuPickFn,
    on_cancel_rename: CancelRenameFn,
    on_new_tab: CornerFn,
    on_settings: CornerFn,
    /// The hide button, when the shell hands one (close-button R1,
    /// R4): the arrow left of the gear, laid under the gear's own rule.
    hide_button: Option<HideButton>,
    on_hide: CornerFn,
    /// The gear's hover tip (close-button R5): the shell's own text.
    settings_tip: Option<gpui::SharedString>,
    /// The `+` dropdown's pick (py-5), routed like every corner
    /// affordance.
    on_plus_menu: PlusMenuFn,
    /// The config's profile names in order, the menus' composition
    /// input (the per-tab Switch Profile section and the `+`
    /// dropdown's rows — empty keeps both absent, the flat shape).
    profile_names: Vec<String>,
    /// Each tab's plugin rows for its right-click menu (plugin-tab-menu
    /// spec), composed by the shell under that tab's own scope: the
    /// `Plugins` entry's submenu. A tab the map leaves out has none, and
    /// its menu stays the host rows whole.
    plugin_menu_rows: HashMap<TabId, Vec<PluginTabMenuRow>>,
    /// The drag in flight (tab-drag-preview), when one is: the lifted
    /// row's slot paints as a bare spacer, the rows it crossed slide
    /// one slot toward its own place, and a copy of it floats at the
    /// pointer. `None` whenever no row is lifted.
    drag: Option<DragPreview>,
    /// The open inline rename, if any: the renamed tab and the Kit
    /// input state it edits through (hosted in the row's label slot).
    rename: Option<(TabId, gpui::Entity<gpui_component::input::InputState>)>,
    /// The style engine (style-engine SE3): the shell's one
    /// `StyleSet`, borrowed per frame — `tabstrip` and per-tab
    /// `tab`/`tab.active` rules resolve here.
    engine: std::rc::Rc<std::cell::RefCell<dropterm::core::style_engine::StyleSet>>,
    /// The strip's palette (the band's own shape): the scheme words
    /// the rules' colors resolve through.
    palette: crate::band::ScriptPalette,
    /// What a tab row's chip paints with (tab-rows spec).
    chips: ChipPaint,
    /// The row's height in pixels, the lane the band leaves its rows
    /// (tab-rows spec, TR12): a wrapping tab lays the lines that fit.
    /// `None` when the host names none: one line.
    row_height: Option<f32>,
    /// The column edge the band lays at: the bar's breathing keeps the
    /// pills equidistant from the lane's own room, which stands only
    /// on the edge facing the pane.
    edge: crate::panels::BandEdge,
}

/// What a tab row's chip paints with (tab-rows spec): the band's font
/// it is measured in, the chip flashing its `✓`, and where a press
/// goes.
#[derive(Clone)]
struct ChipPaint {
    font: gpui::Font,
    copied: Option<crate::band::ChipKey>,
    on_press: std::rc::Rc<crate::band::ChipPressFn>,
}

impl Default for ChipPaint {
    fn default() -> Self {
        Self {
            font: gpui::Font::default(),
            copied: None,
            on_press: std::rc::Rc::new(|_, _, _, _| {}),
        }
    }
}

impl TabBarView {
    pub(crate) fn new(
        rows: Vec<RowVm>,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        scroll: std::rc::Rc<StripScroll>,
    ) -> Self {
        Self {
            rows,
            strip,
            fg,
            scroll,
            docked: Vec::new(),
            on_select: std::rc::Rc::new(|_, _, _| {}),
            on_close: std::rc::Rc::new(|_, _, _| {}),
            on_rename: std::rc::Rc::new(|_, _, _| {}),
            on_drag_start: std::rc::Rc::new(|_, _, _, _| {}),
            on_drag_hover: std::rc::Rc::new(|_, _, _, _, _| {}),
            on_move: std::rc::Rc::new(|_, _, _| {}),
            on_menu_pick: std::rc::Rc::new(|_, _, _, _| {}),
            on_cancel_rename: std::rc::Rc::new(|_, _| {}),
            on_new_tab: std::rc::Rc::new(|_, _| {}),
            on_settings: std::rc::Rc::new(|_, _| {}),
            hide_button: None,
            on_hide: std::rc::Rc::new(|_, _| {}),
            settings_tip: None,
            on_plus_menu: std::rc::Rc::new(|_, _, _| {}),
            profile_names: Vec::new(),
            plugin_menu_rows: HashMap::new(),
            drag: None,
            rename: None,
            engine: std::rc::Rc::new(std::cell::RefCell::default()),
            palette: crate::band::ScriptPalette::resolve(
                &alacritty_terminal::term::color::Colors::default(),
                fg,
                strip,
            ),
            chips: ChipPaint::default(),
            row_height: None,
            edge: crate::panels::BandEdge::Bottom,
        }
    }

    /// What a tab row's chip paints with (tab-rows spec): the band's
    /// font, the chip flashing its `✓`, and where a press goes.
    pub(crate) fn chip_press(
        mut self,
        font: gpui::Font,
        copied: Option<crate::band::ChipKey>,
        on_press: std::rc::Rc<crate::band::ChipPressFn>,
    ) -> Self {
        self.chips = ChipPaint {
            font,
            copied,
            on_press,
        };
        self
    }

    /// The row's height in pixels (tab-rows spec, TR12): the lane the
    /// band leaves its rows, from which a wrapping tab takes the lines
    /// it has room for.
    pub(crate) fn row_height(mut self, row_height: f32) -> Self {
        self.row_height = Some(row_height);
        self
    }

    /// The column edge the band lays at: the pane-facing one carries
    /// the frame's own room (the hairline and the handle,
    /// [`crate::band::HANDLE_ROOM`]), and the bar mirrors it into the
    /// free edge's breathing, so the pills stand equidistant.
    pub(crate) fn edge(mut self, edge: crate::panels::BandEdge) -> Self {
        self.edge = edge;
        self
    }

    /// The shell's style engine and the strip's palette (SE3): the
    /// one color source, the rules resolving through it.
    pub(crate) fn styled(
        mut self,
        engine: std::rc::Rc<std::cell::RefCell<dropterm::core::style_engine::StyleSet>>,
        palette: crate::band::ScriptPalette,
    ) -> Self {
        self.engine = engine;
        self.palette = palette;
        self
    }

    /// The `+` dropdown's pick (py-5): `None` runs the plain default
    /// spawn (the `+`'s own funnel), `Some(index)` launches the
    /// profile at the config index.
    pub(crate) fn on_plus_menu(
        mut self,
        on_plus_menu: impl Fn(Option<usize>, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_plus_menu = std::rc::Rc::new(on_plus_menu);
        self
    }

    /// The config's profile names in order — the Switch Profile
    /// section's and the `+` dropdown's composition input; empty keeps
    /// both menus in their flat shape.
    pub(crate) fn profile_names(mut self, names: Vec<String>) -> Self {
        self.profile_names = names;
        self
    }

    /// Each tab's plugin rows for its right-click menu (plugin-tab-menu
    /// spec): the composition input of the `Plugins` entry, which only
    /// a tab the map lists shows.
    pub(crate) fn plugin_menu_rows(mut self, rows: HashMap<TabId, Vec<PluginTabMenuRow>>) -> Self {
        self.plugin_menu_rows = rows;
        self
    }

    /// The drag in flight (tab-drag-preview): the shell hands its
    /// preview over each frame while the gesture lives, and `None`
    /// once it ends.
    pub(crate) fn drag(mut self, drag: Option<DragPreview>) -> Self {
        self.drag = drag;
        self
    }

    /// The docked views' chips (panel-bands decision 14): one slot,
    /// after the last tab row and before the `+`.
    pub(crate) fn docked(mut self, docked: Vec<gpui::AnyElement>) -> Self {
        self.docked = docked;
        self
    }

    pub(crate) fn on_select(
        mut self,
        on_select: impl Fn(TabId, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_select = std::rc::Rc::new(on_select);
        self
    }

    /// The strip's close callback — the gated front door's address
    /// (the `×` glyph and the row's middle-click ride it).
    pub(crate) fn on_close(
        mut self,
        on_close: impl Fn(TabId, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_close = std::rc::Rc::new(on_close);
        self
    }

    /// The strip's rename trigger — a double-click on a row's body.
    pub(crate) fn on_rename(
        mut self,
        on_rename: impl Fn(TabId, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_rename = std::rc::Rc::new(on_rename);
        self
    }

    /// The strip's drag-start callback (tab-drag-preview): the lifted
    /// tab and where in its row the pointer holds it.
    pub(crate) fn on_drag_start(
        mut self,
        on_drag_start: impl Fn(TabId, f32, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_drag_start = std::rc::Rc::new(on_drag_start);
        self
    }

    /// The strip's drag-hover callback (tab-drag-preview): each move of
    /// a lifted row over the strip reports the landing slot under the
    /// pointer.
    pub(crate) fn on_drag_hover(
        mut self,
        on_drag_hover: impl Fn(TabId, usize, f32, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_drag_hover = std::rc::Rc::new(on_drag_hover);
        self
    }

    /// The strip's completed-drag callback (reorder): the dragged tab
    /// id, which lands at the slot its preview showed.
    pub(crate) fn on_move(
        mut self,
        on_move: impl Fn(TabId, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_move = std::rc::Rc::new(on_move);
        self
    }

    /// The strip's per-tab menu pick callback (the context menu's
    /// rows ride it).
    pub(crate) fn on_menu_pick(
        mut self,
        on_menu_pick: impl Fn(TabId, TabMenuPick, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_menu_pick = std::rc::Rc::new(on_menu_pick);
        self
    }

    /// The strip's rename cancellation (the focused input's Escape —
    /// the Kit's input propagates an Escape it does not consume).
    pub(crate) fn on_cancel_rename(
        mut self,
        on_cancel_rename: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_cancel_rename = std::rc::Rc::new(on_cancel_rename);
        self
    }

    /// The open inline rename: the Kit input state takes the renamed
    /// row's label slot while the rename runs.
    pub(crate) fn renaming(
        mut self,
        tab: TabId,
        state: gpui::Entity<gpui_component::input::InputState>,
    ) -> Self {
        self.rename = Some((tab, state));
        self
    }

    pub(crate) fn on_new_tab(
        mut self,
        on_new_tab: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_new_tab = std::rc::Rc::new(on_new_tab);
        self
    }

    pub(crate) fn on_settings(
        mut self,
        on_settings: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_settings = std::rc::Rc::new(on_settings);
        self
    }

    /// The hide button the shell hands over, or nothing (close-button
    /// R1): the arrow lays left of the gear, and only while the strip
    /// lays its corner buttons (R4).
    pub(crate) fn hide_button(mut self, hide_button: Option<HideButton>) -> Self {
        self.hide_button = hide_button;
        self
    }

    /// The hide button's press, reported like every other corner press.
    pub(crate) fn on_hide(
        mut self,
        on_hide: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        self.on_hide = std::rc::Rc::new(on_hide);
        self
    }

    /// The gear's hover tip (close-button R5), in the shell's words;
    /// nothing leaves the gear without a tip.
    pub(crate) fn settings_tip(mut self, tip: Option<gpui::SharedString>) -> Self {
        self.settings_tip = tip;
        self
    }

    /// The spring a displaced row slides on (tab-drag-preview):
    /// critically damped, about a quarter second to its target, settled
    /// within half a pixel — the Kit's `spring_move` feel, and a snap
    /// under the app's reduced-motion setting.
    fn row_spring(target: f32) -> gpui::SpringAnimation<gpui::Pixels> {
        const RESPONSE_SECONDS: f32 = 0.24;
        let frequency = std::f32::consts::TAU / RESPONSE_SECONDS;
        gpui::SpringAnimation::new(gpui::SpringConfig::new(
            frequency * frequency,
            2. * frequency,
            1.,
        ))
        .with_epsilon(0.5)
        .to(gpui::px(target))
    }

    /// A lifted row's copy, floating over the rows (tab-drag-preview):
    /// the row's look with no handler at all — no id, no press, no
    /// drag, no menu — wearing the active pill and a shadow so it
    /// reads as lifted.
    fn floating_row(row: &RowVm, fg: gpui::Hsla, style: TabStyle) -> gpui::Div {
        let number = row.id.0;
        let replaced = row.content.as_ref().is_some_and(RowContent::replaces);
        let label = if replaced {
            row.name.clone()
        } else {
            row.label.clone()
        };
        let text = style.color.unwrap_or(fg);
        gpui::div()
            .debug_selector(move || format!("tab-float-{number}"))
            .flex()
            .items_center()
            .gap(gpui::px(6.0))
            .px(gpui::px(BUTTON_PADDING_X))
            .rounded_sm()
            .overflow_hidden()
            .bg(gpui::Hsla { a: 0.30, ..fg })
            .text_color(text)
            .shadow(vec![
                gpui::BoxShadow::new(
                    gpui::px(0.),
                    gpui::px(2.),
                    gpui::Hsla {
                        a: 0.35,
                        ..gpui::black()
                    },
                )
                .blur_radius(gpui::px(8.)),
            ])
            .child(
                gpui::div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .truncate()
                    .child(label),
            )
            .child(
                gpui::div()
                    .size(gpui::px(GLYPH_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(gpui::Hsla { a: 0.7, ..fg })
                    .text_size(gpui::px(GLYPH_FONT_SIZE))
                    .child("×"),
            )
    }

    /// The tab rows, in strip order, each wired to the shell's
    /// callbacks and wearing its resolved style; under a drag
    /// (tab-drag-preview) the lifted row's slot becomes a bare spacer
    /// and every other row rides a spring toward the slot it yields.
    fn row_elements(
        &self,
        fg: gpui::Hsla,
        tab_styles: Vec<TabStyle>,
        wrap_lines: usize,
        drag: Option<DragPreview>,
        slot: f32,
    ) -> impl Iterator<Item = gpui::AnyElement> + '_ {
        let count = self.rows.len();
        self.rows.iter().enumerate().map(move |(index, row)| {
            if drag.is_some_and(|preview| preview.dragged == row.id) {
                // The lifted row's own slot keeps the flow's place and
                // paints nothing: the floating copy stands in for it.
                let width = self
                    .scroll
                    .row_bounds(index)
                    .map_or(gpui::px(MIN_BUTTON_WIDTH), |bounds| bounds.size.width);
                return gpui::div()
                    .debug_selector(|| format!("tab-slot-{}", row.id.0))
                    .flex_none()
                    .h_full()
                    .w(width)
                    .into_any_element();
            }
            let target = drag.map_or(0., |preview| match preview.shift(index) {
                Shift::Left => -slot,
                Shift::Right => slot,
                Shift::None => 0.,
            });
            Self::row_element(
                row,
                index,
                count,
                fg,
                tab_styles[index],
                &self.profile_names,
                self.plugin_menu_rows
                    .get(&row.id)
                    .map_or(&[], Vec::as_slice),
                std::rc::Rc::clone(&self.on_select),
                std::rc::Rc::clone(&self.on_close),
                std::rc::Rc::clone(&self.on_rename),
                std::rc::Rc::clone(&self.on_drag_start),
                &self.on_menu_pick,
                self.rename
                    .as_ref()
                    .filter(|(tab, _)| *tab == row.id)
                    .map(|(_, state)| state),
                &self.chips,
                wrap_lines,
                target,
            )
            .into_any_element()
        })
    }

    /// The strip's corner, after the row area and never pushed off
    /// it: the `+`, the hide button, then the gear. The `+`'s right
    /// press opens the profile dropdown (py-5, the reference `+`
    /// dropdown): New Tab first, then one row per profile in config
    /// order, on the Kit's popover path. Zero profiles keep the flat
    /// shape: no context menu arms, a right press no-ops. The hide
    /// button lays between the `+` and the gear only while the shell
    /// hands one over (close-button R1, R4), and it and the gear
    /// carry the shell's tips (R5).
    #[expect(
        clippy::too_many_arguments,
        reason = "the corner's whole gesture surface beside the strip's: one element, one wiring block, uniform across the three buttons"
    )]
    fn corner(
        fg: gpui::Hsla,
        profile_names: Vec<String>,
        on_new_tab: CornerFn,
        on_plus_menu: PlusMenuFn,
        hide_button: Option<HideButton>,
        on_hide: CornerFn,
        settings_tip: Option<gpui::SharedString>,
        on_settings: CornerFn,
    ) -> impl gpui::IntoElement {
        let plus: gpui::AnyElement = if profile_names.is_empty() {
            Self::glyph_button("+", fg, on_new_tab).into_any_element()
        } else {
            Self::glyph_button("+", fg, on_new_tab)
                .context_menu(move |menu, _window, _cx| {
                    let mut menu = menu;
                    for entry in dropdown_rows(&profile_names) {
                        let pick_profile = entry.profile;
                        let on_plus_menu = std::rc::Rc::clone(&on_plus_menu);
                        menu = menu.item(PopupMenuItem::new(entry.label).on_click(
                            move |_event, window, cx| {
                                on_plus_menu(pick_profile, window, cx);
                            },
                        ));
                    }
                    menu
                })
                .into_any_element()
        };
        gpui::div()
            .debug_selector(|| "strip-corner".to_owned())
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(gpui::px(BUTTON_GAP))
            .child(
                gpui::div()
                    .debug_selector(|| "strip-plus".to_owned())
                    .child(plus),
            )
            .when_some(hide_button, |corner, hide| {
                corner.child(
                    gpui::div()
                        .debug_selector(|| "strip-hide".to_owned())
                        .child(Self::tip_button(
                            "strip-hide",
                            Icon::new(hide.icon).with_size(gpui::px(GLYPH_FONT_SIZE)),
                            fg,
                            Some(hide.tip),
                            on_hide,
                        )),
                )
            })
            .child(
                gpui::div()
                    .debug_selector(|| "strip-gear".to_owned())
                    .child(Self::tip_button(
                        "strip-gear",
                        "⚙",
                        fg,
                        settings_tip,
                        on_settings,
                    )),
            )
    }

    /// One tab button: pill background and brighter text when active,
    /// the composed label (or the Kit input, while its inline rename
    /// runs), and the close glyph — whose press rides the shell's
    /// gated front door, never selecting the row beneath it; a
    /// middle-click on the row closes the same way, a double-click on
    /// the body starts the rename, a drag of the row lifts it (the
    /// strip's own root hears the drop — pinned rows never arm one,
    /// they stay put), and a right-press opens the per-tab menu
    /// through the Kit's popover path.
    #[expect(
        clippy::too_many_arguments,
        reason = "the row's whole gesture surface beside its view model: one element, one wiring block, uniform per row"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "one row, one wiring block — the pill, the close glyph, the press/double-press/middle press trio, the drag lift, and the menu"
    )]
    fn row_element(
        row: &RowVm,
        index: usize,
        count: usize,
        fg: gpui::Hsla,
        style: TabStyle,
        profile_names: &[String],
        plugin_rows: &[PluginTabMenuRow],
        on_select: SelectFn,
        on_close: CloseFn,
        on_rename: RenameFn,
        on_drag_start: DragStartFn,
        on_menu_pick: &MenuPickFn,
        rename: Option<&gpui::Entity<gpui_component::input::InputState>>,
        chips: &ChipPaint,
        wrap_lines: usize,
        slide: f32,
    ) -> impl gpui::IntoElement {
        let active_pill = gpui::Hsla { a: 0.18, ..fg };
        // Today's look stands where the rules leave unset (SE3): the
        // active row full, the quiet row dimmed — a resolved color
        // replaces it per tab.
        let text = style.color.unwrap_or(if row.is_active {
            fg
        } else {
            gpui::Hsla { a: 0.65, ..fg }
        });
        let id = row.id;
        let row_number = id.0;
        // A replaced tab's rows stand in for the app's own title and
        // badge (tab-rows spec); a tab that only wraps or wears a
        // class is the app's own still.
        let replaced = row.content.as_ref().is_some_and(RowContent::replaces);
        let wrap = row.content.as_ref().is_some_and(|content| content.wrap);
        let on_close_middle = std::rc::Rc::clone(&on_close);
        // The drag's floating chip shows the tab's name, a replaced
        // tab's without its marks.
        // The strip's decoration (panel-bands decision 13): the badge
        // after the label, the hover tip on the row. The label is the
        // record's title, never the source's. A replaced tab wears no
        // badge and no badge tip (tab-rows spec, R9): its hover tip is
        // its name, since it lays no title (TR6).
        let badge = (!replaced)
            .then(|| {
                row.decoration
                    .as_ref()
                    .and_then(|decoration| decoration.badge.as_deref())
            })
            .flatten()
            .map(|badge| {
                // The `tab-badge` node's answer (tab-labels) refines
                // the Tag after its own colors; unset leaves the look.
                let tag = crate::band::badge_tag(badge);
                let tag = match style.badge_color {
                    Some(color) => tag.text_color(color),
                    None => tag,
                };
                match style.badge_background {
                    Some(background) => tag.bg(background),
                    None => tag,
                }
            });
        let tip: Option<std::rc::Rc<str>> = if replaced {
            // A tab with no name (a script's empty title) tips nothing,
            // as an undecorated tab does; the label rides ahead of it.
            filled_tab_tip(&row.name, row.tab_label.as_ref()).map(Into::into)
        } else {
            row.decoration
                .as_ref()
                .and_then(|decoration| decoration.tip.clone())
                .map(Into::into)
        };
        // The pill: the renamed row hosts the Kit input in the label's
        // slot, a replaced tab lays its content there, and the plain
        // row keeps its composed label.
        let label_slot = if let Some(state) = rename {
            gpui::div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(gpui_component::input::Input::new(state).appearance(false))
                .into_any_element()
        } else if let Some(content) = row.content.as_ref().filter(|_| replaced) {
            Self::content_slot(
                content,
                row,
                fg,
                chips,
                wrap_lines,
                TabText {
                    color: text,
                    weight: style.weight,
                },
            )
        } else {
            // One line, cut with an ellipsis (owner ruling 2026-12-03):
            // gpui's default wraps a label wider than its slot, and a
            // row has room for one line in the default strip, so the
            // row would clip every line past the first. `min_w_0`
            // states outright the minimum the engine otherwise infers
            // from `truncate`'s clip, so the shrink does not hang on
            // that rule. A tab asked to wrap (TR12) lays the lines the
            // row has room for instead, the last ending in the
            // ellipsis.
            let mut label = gpui::div()
                .flex_shrink(1.)
                .min_w_0()
                .debug_selector(move || format!("tab-label-{row_number}"))
                .child(row.label.clone())
                .text_color(text);
            if wrap {
                label = label
                    .whitespace_normal()
                    .text_ellipsis()
                    .line_clamp(wrap_lines);
            } else {
                label = label.truncate();
            }
            if let Some(weight) = style.weight {
                label = label.font_weight(weight);
            }
            label.into_any_element()
        };
        // The per-tab menu's rows, composed at open time from the
        // clicked row's own state (the muted rows a pick would refuse
        // render disabled — the GNOME rule).
        let menu_tab = id;
        let menu_index = index;
        let menu_count = count;
        let menu_pinned = row.is_pinned;
        let menu_profiles = profile_names.to_vec();
        let menu_plugin_rows = plugin_rows.to_vec();
        let menu_pick = std::rc::Rc::clone(on_menu_pick);
        let row_element = gpui::div()
            .id(gpui::ElementId::Name(format!("tab-{}", id.0).into()))
            .debug_selector(move || format!("tab-row-{row_number}"))
            .h_full()
            // A row never shrinks. The flex row's default would re-size
            // every row together whenever the row area is narrower than
            // the rows at their own widths, down to the floor below;
            // `flex_none` leaves each row at the width its title asks
            // for, so the scroller takes what does not fit.
            .flex_none()
            // The renamed row claims the full max width: its slot's
            // Kit input has no intrinsic width of its own (size_full
            // against a content-sized parent collapses), so a
            // content-sized row starves the editor into a clipped
            // sliver — the blank-input report's whole story. A
            // definite row width is what gives the flex_1 slot a
            // real span (the strip's caret walk pins this).
            .min_w(gpui::px(if rename.is_some() {
                MAX_BUTTON_WIDTH
            } else {
                MIN_BUTTON_WIDTH
            }))
            .max_w(gpui::px(MAX_BUTTON_WIDTH))
            .px(gpui::px(BUTTON_PADDING_X))
            .rounded_sm()
            .flex()
            .items_center()
            .gap(gpui::px(6.0))
            .when_some(
                row_fill(row.is_active, style, active_pill),
                gpui::Styled::bg,
            )
            .text_color(text)
            .overflow_hidden()
            .child(label_slot)
            .when_some(badge, |button, badge| {
                button.child(
                    gpui::div()
                        .debug_selector(move || format!("tab-badge-{row_number}"))
                        .flex_none()
                        .child(badge),
                )
            })
            .child(
                gpui::div()
                    .size(gpui::px(GLYPH_SIZE))
                    .debug_selector(move || format!("tab-close-{row_number}"))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .text_color(gpui::Hsla { a: 0.7, ..fg })
                    .text_size(gpui::px(GLYPH_FONT_SIZE))
                    .child("×")
                    // The glyph's press closes its tab through the
                    // gated front door, and never also selects it
                    // (the row's own handler sits beneath).
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        move |_, window: &mut gpui::Window, cx: &mut gpui::App| {
                            cx.stop_propagation();
                            on_close(id, window, cx);
                        },
                    ),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                move |event: &gpui::MouseDownEvent,
                      window: &mut gpui::Window,
                      cx: &mut gpui::App| {
                    // A double-click on the body starts the inline
                    // rename (the first press already selected); a
                    // single press selects.
                    if event.click_count >= 2 {
                        on_rename(id, window, cx);
                    } else {
                        on_select(id, window, cx);
                    }
                },
            )
            // A middle-click on the row closes whichever part of the
            // button it lands on (the reference bar's rule).
            .on_mouse_down(
                gpui::MouseButton::Middle,
                move |_, window: &mut gpui::Window, cx: &mut gpui::App| {
                    on_close_middle(id, window, cx);
                },
            )
            // The drag: unpinned rows arm one, and the lift reports to
            // the shell with the grip — the pointer's x minus the
            // row's left edge — so the floating row keeps its hold on
            // the pointer. The strip paints the lifted row itself
            // (tab-drag-preview), so GPUI's cursor-riding view is
            // empty; the drop is the strip root's own.
            .when(!row.is_pinned, |button| {
                button.on_drag(
                    TabDrag(id),
                    move |_drag: &TabDrag,
                          offset: gpui::Point<gpui::Pixels>,
                          window: &mut gpui::Window,
                          cx: &mut gpui::App| {
                        on_drag_start(id, f32::from(offset.x), window, cx);
                        cx.new(|_| DragGhost)
                    },
                )
            })
            // The decoration's hover tip is the Kit Tooltip, through
            // gpui's own (panel-bands decision 13).
            .when_some(tip, |button, tip| {
                button.tooltip(move |window, cx| {
                    let tip = std::rc::Rc::clone(&tip);
                    Tooltip::element(move |_, _| {
                        gpui::div()
                            .debug_selector(|| format!("tab-tip-{row_number}"))
                            .child(tip.as_ref().to_owned())
                    })
                    .build(window, cx)
                })
            })
            // The per-tab menu, on the Kit's popover path: rows
            // composed at open time from the clicked row's own state
            // (the muted rows a pick would refuse render disabled —
            // the GNOME rule).
            .context_menu(move |menu, window, cx| {
                tab_menu_items(
                    menu,
                    tab_menu_rows(
                        &menu_profiles,
                        menu_count,
                        menu_index,
                        menu_pinned,
                        &menu_plugin_rows,
                    ),
                    menu_tab,
                    &menu_pick,
                    window,
                    cx,
                )
            });
        // The row rides a spring (tab-drag-preview): while a drag
        // stands its target is the one slot it yields, and it settles
        // back at rest otherwise — a stable id per tab keeps the state
        // (position and velocity) across every retarget.
        row_element.with_spring(
            gpui::ElementId::NamedInteger("tab-row-slide".into(), u64::from(id.0)),
            Self::row_spring(slide),
            |row, offset| row.relative().left(offset),
        )
    }

    /// A replaced tab's content (tab-rows spec, R9, R13): the marks
    /// ahead as one text span, then the rows. Text rows are the part
    /// that gives, a chip keeps its width, and the row's cap clips
    /// what does not fit. `tab` is what the tab's own text wears, the
    /// paint of a span that set none of its own.
    fn content_slot(
        content: &RowContent,
        row: &RowVm,
        fg: gpui::Hsla,
        chips: &ChipPaint,
        wrap_lines: usize,
        tab: TabText,
    ) -> gpui::AnyElement {
        let row_number = row.id.0;
        let mut slot = gpui::div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(gpui::px(6.0));
        let marks = title_prefix(row.is_pinned, row.attention);
        if !marks.is_empty() {
            slot = slot.child(
                gpui::div()
                    .debug_selector(move || format!("tab-marks-{row_number}"))
                    .flex_none()
                    .child(marks),
            );
        }
        let mut text_index = 0;
        for item in &content.items {
            slot = slot.child(match item {
                RowItem::Text(text) => {
                    let element =
                        Self::text_row(text, row_number, text_index, content.wrap, wrap_lines, tab);
                    text_index += 1;
                    element
                }
                RowItem::Chip(chip) => crate::band::TabChip::new(
                    row_number,
                    chip.clone(),
                    chips.copied.as_ref() == Some(&chip.key),
                    chips.font.clone(),
                    fg,
                    std::rc::Rc::clone(&chips.on_press),
                )
                .into_any_element(),
            });
        }
        slot.into_any_element()
    }

    /// A filled tab's text row, the `index`-th of the tab's text rows:
    /// its spans side by side on one line, each cut with an ellipsis,
    /// or, on a wrapping tab, each wrapped onto the lines the row has
    /// room for. The spans are flex items: a plain `div` is
    /// `display: block` in gpui, and block children stack, one line
    /// per span.
    fn text_row(
        text: &RowText,
        row_number: u32,
        index: usize,
        wrap: bool,
        wrap_lines: usize,
        tab: TabText,
    ) -> gpui::AnyElement {
        let mut row = gpui::div()
            .flex_shrink(1.)
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .debug_selector(move || format!("tab-text-{row_number}-{index}"));
        if let Some(background) = text.background {
            row = row.bg(background);
        }
        row.children(
            text.runs
                .iter()
                .cloned()
                .map(|run| Self::run_span(run, text, tab, wrap, wrap_lines)),
        )
        .into_any_element()
    }

    /// One styled span of a filled tab's text row: a shrinking item
    /// that gives its room up, on one line cut with an ellipsis or, on a
    /// wrapping tab, on the lines the row has room for. A span wraps
    /// within its own box, so a row of several spans wraps span by
    /// span; the pinned toolkit has no text element that flows one
    /// wrapped text across styled runs. Its paint is [`run_paint`]'s.
    fn run_span(
        run: RowRun,
        text: &RowText,
        tab: TabText,
        wrap: bool,
        wrap_lines: usize,
    ) -> gpui::Div {
        use dropterm::core::style_engine::{FontSlant, TextDecoration};
        let (color, weight) = run_paint(&run, text, &tab);
        let mut child = gpui::div()
            .flex_shrink(1.)
            .min_w_0()
            .child(run.text)
            .text_color(color);
        child = if wrap {
            child
                .whitespace_normal()
                .text_ellipsis()
                .line_clamp(wrap_lines)
        } else {
            child.truncate()
        };
        if let Some(background) = run.background {
            child = child.bg(background);
        }
        if let Some(weight) = weight {
            child = child.font_weight(weight);
        }
        if run.slant == Some(FontSlant::Italic) {
            child = child.italic();
        }
        match run.decoration {
            Some(TextDecoration::Underline) => child = child.underline(),
            Some(TextDecoration::LineThrough) => child = child.line_through(),
            Some(TextDecoration::None) => child = child.text_decoration_none(),
            None => {}
        }
        child
    }

    /// One corner affordance, the `+`: a square glyph target at the
    /// strip's right corner, with no id, no hover, and no tip.
    fn glyph_button(glyph: &'static str, fg: gpui::Hsla, on_press: CornerFn) -> gpui::Div {
        gpui::div()
            .size(gpui::px(GLYPH_SIZE))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .text_color(fg)
            .text_size(gpui::px(GLYPH_FONT_SIZE))
            .child(glyph)
            .on_mouse_down(
                gpui::MouseButton::Left,
                move |_, window: &mut gpui::Window, cx: &mut gpui::App| on_press(window, cx),
            )
    }

    /// One tip-carrying corner affordance, the hide button or the gear
    /// (close-button spec, R5): the [`glyph_button`](Self::glyph_button)
    /// shape made stateful, so it takes an id, a hover background,
    /// and a hover tip. The tip is the Kit's `Tooltip`, through
    /// gpui's own, like a row's decoration: an element carrying the
    /// `<id>-tip` selector, so a test can see where it stands.
    fn tip_button(
        id: &'static str,
        content: impl IntoElement,
        fg: gpui::Hsla,
        tip: Option<gpui::SharedString>,
        on_press: CornerFn,
    ) -> gpui::Stateful<gpui::Div> {
        gpui::div()
            .id(gpui::ElementId::Name(id.into()))
            .size(gpui::px(GLYPH_SIZE))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .text_color(fg)
            .text_size(gpui::px(GLYPH_FONT_SIZE))
            .rounded_full()
            .cursor_pointer()
            .hover(|style| style.bg(gpui::Hsla { a: 0.12, ..fg }))
            .when_some(tip, |button, tip| {
                let tip = std::rc::Rc::new(tip);
                button.tooltip(move |window, cx| {
                    let tip = std::rc::Rc::clone(&tip);
                    Tooltip::element(move |_, _| {
                        gpui::div()
                            .debug_selector(move || format!("{id}-tip"))
                            .child(tip.as_ref().to_owned())
                    })
                    .build(window, cx)
                })
            })
            .child(content)
            .on_mouse_down(
                gpui::MouseButton::Left,
                move |_, window: &mut gpui::Window, cx: &mut gpui::App| on_press(window, cx),
            )
    }
}

impl gpui::RenderOnce for TabBarView {
    #[expect(
        clippy::too_many_lines,
        reason = "the section's whole frame in one composition: the rules, the reveal, the scroller, and the corner"
    )]
    fn render(self, window: &mut gpui::Window, _cx: &mut gpui::App) -> impl gpui::IntoElement {
        let fg = self.fg;
        let hide_button = self.hide_button.clone();
        let on_hide = std::rc::Rc::clone(&self.on_hide);
        let settings_tip = self.settings_tip.clone();
        let on_settings = std::rc::Rc::clone(&self.on_settings);
        let count = self.rows.len();
        let on_cancel_rename = std::rc::Rc::clone(&self.on_cancel_rename);
        let on_drag_hover = std::rc::Rc::clone(&self.on_drag_hover);
        let on_drop = std::rc::Rc::clone(&self.on_move);
        let drag_scroll = std::rc::Rc::clone(&self.scroll);
        let drag_rows: Vec<TabId> = self.rows.iter().map(|row| row.id).collect();
        // The strip's rules resolve once per frame (style-engine
        // SE3): `tabstrip` background, per-tab `tab`/`tab.active`
        // color and weight. Unset values leave the section's own look.
        let (strip_background, tab_styles) =
            resolve_strip_styles(&self.engine.borrow(), &self.palette, &self.rows);
        let strip = strip_background.unwrap_or(self.strip);
        let chrome = strip_shows_chrome(count);
        // The drag in flight (tab-drag-preview): the lifted row's seat
        // and the one-slot travel every crossed row takes, read off the
        // rows as the scroller last laid them. No preview before that
        // first layout: the rows stand and nothing floats.
        let drag = self.drag;
        let lifted = drag.and_then(|preview| {
            self.scroll
                .row_bounds(preview.from)
                .map(|bounds| (preview, bounds))
        });
        let slot = lifted.map_or(MIN_BUTTON_WIDTH, |(_, bounds)| {
            slot_px(f32::from(bounds.size.width))
        });
        // The lifted row's copy: at the pointer's grip on its own lane,
        // clamped to the row area's clip.
        let float = lifted.and_then(|(preview, bounds)| {
            let area = self.scroll.area();
            if area.size.width <= gpui::px(0.) || area.size.height <= gpui::px(0.) {
                return None;
            }
            let width = f32::from(bounds.size.width);
            let min = f32::from(area.origin.x);
            let max = (f32::from(area.origin.x + area.size.width) - width).max(min);
            let left = (preview.pointer_x - preview.grab_x).clamp(min, max);
            let index = self.rows.iter().position(|row| row.id == preview.dragged)?;
            Some(
                Self::floating_row(&self.rows[index], fg, tab_styles[index])
                    .absolute()
                    .left(gpui::px(left - min))
                    .top(gpui::px(
                        f32::from(bounds.origin.y) - f32::from(area.origin.y),
                    ))
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .into_any_element(),
            )
        });
        // The lines a wrapping tab has room for (TR12): a title line's
        // height as the text element takes it, the row's style over
        // the row's own font size, against the lane's height the shell
        // handed over, less the bar's own breathing.
        let line_height = window
            .text_style()
            .line_height
            .to_pixels(gpui::px(TITLE_FONT_SIZE).into(), window.rem_size());
        let wrap_lines = self.row_height.map_or(1, |height| {
            lines_that_fit(
                height - STRIP_PAD_Y * 2.0 - crate::band::HANDLE_ROOM,
                f32::from(line_height),
            )
        });
        // The reveal, before the rows move into the scroller: the
        // renamed row while a rename stands, else the active one, each
        // on its change (`StripScroll::reveal`). An ask the scroller
        // cannot answer before its first paint comes again next frame.
        let renaming = self
            .rename
            .as_ref()
            .and_then(|(tab, _)| self.rows.iter().position(|row| row.id == *tab));
        let now = Revealed {
            active: self.rows.iter().position(|row| row.is_active),
            renaming,
        };
        if self.scroll.reveal(now) {
            let view = window.current_view();
            window.on_next_frame(move |_, cx| cx.notify(view));
        }
        // The band's frame owns the height, the hairline, and the side
        // (panel-bands decision 12): the section fills it, one row of
        // the row area, then the corner buttons.
        // The bar's breathing per side (the free edge mirrors the
        // lane's own room): the pills stand `STRIP_PAD_Y` off the
        // pane-facing edge, whose hairline and handle stand beyond
        // it, and as far off the free edge, whose outside has nothing.
        let (pad_top, pad_bottom) = match self.edge {
            crate::panels::BandEdge::Bottom => {
                (STRIP_PAD_Y, STRIP_PAD_Y + crate::band::HANDLE_ROOM)
            }
            crate::panels::BandEdge::Top => (STRIP_PAD_Y + crate::band::HANDLE_ROOM, STRIP_PAD_Y),
        };
        let bar = gpui::div()
            .debug_selector(|| "strip-section".to_owned())
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(gpui::px(BUTTON_GAP))
            .px(gpui::px(BUTTON_PADDING_X))
            .pt(gpui::px(pad_top))
            .pb(gpui::px(pad_bottom))
            .bg(strip)
            .text_size(gpui::px(TITLE_FONT_SIZE))
            .overflow_hidden()
            // The drag's two reports (tab-drag-preview): every move of a
            // lifted row over the strip names the landing slot under the
            // pointer, read against the rows as the scroller last laid
            // them; a release anywhere over the strip lands the preview.
            .on_drag_move(
                move |event: &gpui::DragMoveEvent<TabDrag>,
                      window: &mut gpui::Window,
                      cx: &mut gpui::App| {
                    if !event.bounds.contains(&event.event.position) {
                        return;
                    }
                    let lifted = event.drag(cx).0;
                    let Some(to) =
                        drag_scroll.landing_for(&drag_rows, lifted, event.event.position.x)
                    else {
                        return;
                    };
                    on_drag_hover(lifted, to, f32::from(event.event.position.x), window, cx);
                },
            )
            .on_drop(
                move |dragged: &TabDrag, window: &mut gpui::Window, cx: &mut gpui::App| {
                    on_drop(dragged.0, window, cx);
                },
            );
        // The row area's scroller: the tab rows, then the docked views'
        // chips (panel-bands decision 14: one slot, after the last tab
        // row). A row never shrinks, whatever stands beside it (another
        // row, a chip, a narrower window), and the scroller takes the
        // rest. The axis lock hands a trackpad's
        // gesture to the scroller's own listener by its dominant axis;
        // a plain wheel has no horizontal axis, so the Kit's mask below
        // turns its vertical lines into the scroll.
        let mut scroller = gpui::div()
            .id("strip-rows-scroller")
            .flex_1()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(gpui::px(BUTTON_GAP))
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.scroll.handle);
        if chrome {
            scroller = scroller.children(self.row_elements(fg, tab_styles, wrap_lines, drag, slot));
        }
        bar.child(
            gpui::div()
                .debug_selector(|| "strip-rows".to_owned())
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_row()
                .relative()
                .child(
                    scroller.child(
                        gpui::div()
                            .debug_selector(|| "strip-docked".to_owned())
                            .flex()
                            .flex_row()
                            .items_center()
                            .children(self.docked),
                    ),
                )
                // The lifted row's copy over the rows, inside the row
                // area's clip and under the wheel mask (tab-drag-preview).
                .child(
                    gpui::div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .when_some(float, gpui::ParentElement::child),
                )
                .child(gpui_component::scroll::ScrollableMask::vertical_wheel(
                    &self.scroll.handle,
                )),
        )
        // The rename's Escape: the focused input propagates an Escape
        // it does not consume, and this context, on the input's own
        // ancestor, catches it (the context only ever matches while a
        // rename's input holds the keyboard inside the section).
        .key_context("tab-rename")
        .on_action(
            move |_: &CancelTabRename, window: &mut gpui::Window, cx: &mut gpui::App| {
                on_cancel_rename(window, cx);
            },
        )
        .when(chrome, |bar| {
            bar.child(Self::corner(
                fg,
                self.profile_names,
                self.on_new_tab,
                self.on_plus_menu,
                hide_button,
                on_hide,
                settings_tip,
                on_settings,
            ))
        })
    }
}

#[cfg(test)]
mod tests;
