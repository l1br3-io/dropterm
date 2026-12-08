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

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, Notify, OnResize, WindowSize},
    event_loop::{EventLoop, Msg, Notifier},
    grid::Dimensions,
    index::{Boundary, Column, Direction, Line, Point, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{
        Config, TermDamage, TermMode,
        cell::Flags,
        color::{self, Colors},
        search::{Match, RegexSearch},
        viewport_to_point,
    },
    tty::{self, Options},
    vte::ansi::{Color, CursorShape, NamedColor, Rgb},
};
use cosmic_text::{
    Attrs, AttrsList, Buffer, BufferLine, CacheKeyFlags, Family, LineEnding, Metrics, Shaping,
    Stretch, Weight,
};
use indexmap::IndexSet;
// The command catalog's set: the Linux walk's alone.
#[cfg(unix)]
use std::collections::BTreeSet;
use std::{
    borrow::Cow,
    cell::Cell,
    collections::{HashMap, HashSet, VecDeque},
    fs, io, mem,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

pub use alacritty_terminal::grid::Scroll as TerminalScroll;

use super::host::TextHost;
use crate::core::config::{InputMode, LinkRule};
use crate::core::links::{
    CompiledRule, LinkHit, LinkKind, LinkMatch, compile_rules, resolve_overlaps,
};
use crate::core::tabs::TabId;
use crate::core::terminal::suggest::{self, AcceptKind, Suggest};

mod buffer;

pub use buffer::WINDOW_BG_COLOR;
use buffer::{Metadata, convert_color};
mod generators;
mod images;

pub use images::{ImageStore, decode_image};
use images::{KittyChunk, KittyPlacement, PendingImage};
mod links;
mod menu;
mod status;

use status::CommandTimer;
pub use status::{ProgramState, ProgramStatus, ProgressState, ReportedCwd, ReportedProgress};

pub(crate) use generators::suppress_generator_wakeups;
pub(crate) use links::suppress_path_wakeups;

#[cfg(test)]
pub(crate) use generators::{
    GIT_BRANCHES, GIT_FILES, GIT_TAGS, branch_name, post_filter_names, status_path, tag_name,
};

use generators::GeneratorRunner;
use links::{
    HintPostProcessor, PATH_CHECK_BUDGET, PathLinks, PathStat, PathWorker, grid_range_text,
    url_regex_search, visible_regex_match_iter,
};
use menu::{gates_over, prompt_detection};

#[cfg(test)]
use generators::{GenCached, generator_command, resolve_generator_binary, run_under_deadline};

#[cfg(all(test, target_os = "macos"))]
use status::read_cmdline_argv;
#[cfg(test)]
use status::{
    foreground_child_running, foreground_process_name, foreground_ssh_destination, read_comm,
    zone_is_running,
};

#[cfg(test)]
use images::{
    IMAGE_MAX_ALLOC, IMAGE_MAX_DIMENSION, IMAGE_PAYLOAD_CAP, IMAGE_STORE_BUDGET, ImageArgs,
    SizeUnit, inflate_capped, kitty_error_reply, kitty_feature_list, kitty_query_reply,
    kitty_reply, parse_image_args, parse_kitty_keys, resolve_placement,
};

// TEMPORARY AUTOSUGGEST DEBUG TRACE (dropterm debugging, remove after
// diagnosis): the last printed state line, so the trace prints only on
// change and stays readable across 60 Hz updates.
static ASDBG_LAST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Runtime font and rendering options for a [`Terminal`].
///
/// This is dropterm's local replacement for cosmic-term's `Config`: it
/// carries only the fields the terminal engine itself needs, resolved by
/// the app from [`crate::core::config::DropTermConfig`] plus the active COSMIC
/// theme, rather than cosmic-term's full serialized app config with its
/// profiles and per-scheme-kind theme map.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "options are independent config facts, one field per resolved flag — bright-bold plus one per provider toggle; not a state machine to reshape"
)]
pub struct TerminalOptions {
    pub font_stretch: Stretch,
    pub font_weight: u16,
    pub dim_font_weight: u16,
    pub bold_font_weight: u16,
    pub use_bright_bold: bool,
    pub font_size: u16,
    pub font_size_zoom_step_mul_100: u16,
    /// Whether autosuggestions compute: resolved from the app config's
    /// `autosuggestions_enabled` where options are built, flips apply at
    /// the next `set_config` pass, so a showing suggestion disappears the
    /// moment the kill switch lands.
    pub autosuggestions_enabled: bool,
    /// Whether inline images render: resolved from the app config's
    /// `images_enabled` where options are built, flips apply at the next
    /// `set_config` pass, making the 1337 arm inert end to end while off.
    pub images_enabled: bool,
    /// The program the tab is spawned as: the spawn-resolved program word,
    /// the configured or recorded shell, a command line's leading program,
    /// or a profile command's leading program. Spawn truth: read once at
    /// construction and never rewritten by `set_config` (a respawn is a
    /// fresh terminal), so a mid-run config change cannot repaint a
    /// spawned-as-ssh tab into a shell tab.
    pub spawned_program: String,
    /// The spawn-time HOME: the environment the pty exec inherits, a
    /// profile env override when the preset carries one, else this
    /// process's HOME. `~`-rooted path tokens reduce against it; `None`
    /// leaves them unresolvable (silence). Spawn truth, never rewritten by
    /// `set_config`.
    pub spawn_home: Option<String>,
    /// The spawn-time PATH: the environment the pty exec inherits, a
    /// profile env override when the preset carries one, else this
    /// process's PATH. The command catalog's snapshot walks it once at
    /// construction. Spawn truth, never rewritten by `set_config` (a
    /// respawn is a fresh terminal, and its catalog with it).
    pub spawn_path: Option<String>,
    /// Our own machine's name, read once per process (path-links spec,
    /// criterion 7): the fact an OSC 7 report's host is compared against
    /// to tell a local tab from a remote one. Spawn truth, never
    /// rewritten by `set_config`; `None` (the read failed) takes a named
    /// host at its word, remote.
    pub hostname: Option<String>,
    /// Whether the path provider joins the autosuggest merge: resolved from
    /// the app config's `autosuggestions_paths_enabled`, flips apply at the
    /// next `set_config` pass, so a showing path ghost disappears the
    /// moment the toggle lands while history keeps suggesting.
    pub autosuggestions_paths_enabled: bool,
    /// Whether the command-name provider joins the autosuggest merge:
    /// resolved from the app config's `autosuggestions_commands_enabled`,
    /// engine-`true` until the config key lands; flips apply at the next
    /// `set_config` pass, so a showing catalog ghost disappears the moment
    /// the toggle lands while history keeps suggesting.
    pub autosuggestions_commands_enabled: bool,
    /// Whether the curated-specs provider joins the autosuggest merge:
    /// `autosuggestions_specs_enabled`, engine-`true` until the config key
    /// lands; flips apply at the next `set_config` pass, so a showing specs
    /// ghost disappears the moment the toggle lands while history keeps
    /// suggesting.
    pub autosuggestions_specs_enabled: bool,
    /// Whether the completion menu computes: resolved from the app config's
    /// `autosuggestions_menu_enabled`, a flip applies at the next
    /// `set_config` pass, and an off flip closes a showing menu on the spot
    /// while the ghost keeps suggesting (the ghost and the trigger are
    /// separable).
    pub autosuggestions_menu_enabled: bool,
    /// The auto-popup opt-in: resolved from the app config's
    /// `autosuggestions_menu_auto`, with it on, an idle update whose typed
    /// segment collects two or more candidates opens the menu without the
    /// chord. `false` (the default) is byte-for-byte: the block never runs.
    pub autosuggestions_menu_auto: bool,
    /// The idle-delay display gate: `autosuggestions_delay_ms` as resolved
    /// from the app config, a qualifying suggestion is withheld until the
    /// typed segment has been stable this many milliseconds. Resolved per
    /// update like the toggles: a `set_config` pass applies it live (a
    /// lowered delay can reveal a withheld suggestion at the next update).
    /// `0` is fish parity, nothing is ever withheld.
    pub autosuggestions_delay_ms: u16,
    /// The user-declared alias map: `[autosuggestions.aliases]` as resolved
    /// from the app config, one serialized map field (the
    /// `custom_key_binds` precedent). Re-read at every `set_config`, so a
    /// map change applies live at the next typed prefix; empty (the
    /// default) re-targets nothing, byte-for-byte.
    pub autosuggestions_aliases: HashMap<String, String>,
    /// The specs provider's table: the built-in floor overlaid by
    /// `completions.toml` beside the config and the installed extended
    /// tier, app-loaded and handed down engine-side as a shared slice; the
    /// no-file default is the built-in fallback itself. A changed table
    /// applies at the next `set_config` pass, the next typed prefix
    /// borrowing the fresh rows.
    pub autosuggestions_specs_table: Arc<[suggest::SpecCommand]>,
    /// Whether the completion files still load on a background thread
    /// (async-completions): while `true` the menu prepends a loading
    /// row instead of specs rows, and the ghost's specs tier stays
    /// silent. The app flips it `false` the moment the background
    /// load lands, on the `set_config` pass that hands down the
    /// fresh table.
    pub autosuggestions_specs_loading: bool,
    /// Whether history commits carry their working directory and persist
    /// DropTerm-side: resolved from the app config's
    /// `autosuggestions_history_context`, a flip applies at the next
    /// commit: `false` restores the recency-only ring exactly (no cwd
    /// capture, no store read or write).
    pub autosuggestions_history_context: bool,
    /// The history store's explicit path: `None` resolves the XDG state
    /// seat's `history.ron` at construction; the pty test harness points it
    /// at a temp path so suites never read or write the real seat.
    /// Construction truth, never rewritten by `set_config`.
    pub history_state_path: Option<PathBuf>,
    /// Whether the menu's match ladder carries its fuzzy rung:
    /// engine-default `true`; a flip applies at the next collection.
    pub autosuggestions_menu_fuzzy: bool,
    /// The spawn-time environment-variable names (suggest-depth
    /// spec, LG4): the pty exec's env keys, sorted and deduped at
    /// the options build — names only, values never read. Spawn
    /// truth, never rewritten by `set_config` (the `spawn_path`
    /// contract).
    pub spawn_env_names: Arc<[String]>,
    /// Who shows the suggestions (rich-input spec; the overlay lane
    /// from suggest-overlay): resolved from the app config's
    /// `input_mode` where options are built — `Native` (the default)
    /// keeps every keystroke a PTY byte and paints no suggestion;
    /// `Rich` paints the ghost and the menu over the shell's line at
    /// a live prompt. Flips apply at the next `set_config` pass, so
    /// the mode switch lands live.
    pub input_mode: InputMode,
    /// The menu chrome's toggles: descriptions, badges, icons, the argument
    /// hint line (each default on), and the compact density (default off),
    /// resolved from the config keys, carried for the pane's paint.
    pub input_descriptions: bool,
    pub input_badges: bool,
    pub input_icons: bool,
    pub input_argument_hint: bool,
    pub input_compact_rows: bool,
    /// The configured link rules (link-rules spec): the config's
    /// `link_rules` list as written, carried whole and in config order.
    /// The options only carry them: the engine compiles a list that
    /// differs from the one standing, at construction and at the
    /// `set_config` pass that brings it, and every update's scan then
    /// runs the compiled rules beside the built-in pattern. Empty (the
    /// default) keeps the scan as it was, byte for byte.
    pub link_rules: Vec<LinkRule>,
    /// The WSL tab's seed facts (windows-wsl, P62): the distribution
    /// its `-d` pair named and the inner shell the reads answered.
    /// Spawn truth, never rewritten by `set_config` (a respawn is a
    /// fresh terminal): the history seed's thread starts at
    /// construction when autosuggestions are on, and the ring takes
    /// its answer at the first update that finds the thread finished
    /// — nothing waits on a cold distribution.
    pub spawn_wsl: Option<crate::core::wsl::WslTab>,
}

impl Default for TerminalOptions {
    fn default() -> Self {
        Self {
            font_stretch: Stretch::Normal,
            font_weight: Weight::NORMAL.0,
            dim_font_weight: Weight::NORMAL.0,
            bold_font_weight: Weight::BOLD.0,
            use_bright_bold: false,
            font_size: 14,
            font_size_zoom_step_mul_100: 100,
            autosuggestions_enabled: true,
            images_enabled: true,
            spawned_program: String::new(),
            spawn_home: None,
            spawn_path: None,
            hostname: None,
            autosuggestions_paths_enabled: true,
            autosuggestions_commands_enabled: true,
            autosuggestions_specs_enabled: true,
            autosuggestions_menu_enabled: true,
            autosuggestions_menu_auto: false,
            autosuggestions_delay_ms: 0,
            autosuggestions_aliases: HashMap::new(),
            autosuggestions_specs_table: suggest::builtin_specs_arc(),
            autosuggestions_specs_loading: false,
            autosuggestions_history_context: true,
            history_state_path: None,
            input_mode: InputMode::default(),
            input_descriptions: true,
            input_badges: true,
            input_icons: true,
            input_argument_hint: true,
            input_compact_rows: false,
            link_rules: Vec::new(),
            autosuggestions_menu_fuzzy: true,
            spawn_env_names: Arc::from(Vec::new()),
            spawn_wsl: None,
        }
    }
}

impl TerminalOptions {
    fn font_size_adjusted(&self, zoom_adj: i8) -> f32 {
        let font_size = f32::from(self.font_size).max(1.0);
        let adj = f32::from(zoom_adj);
        let adj_step = f32::from(self.font_size_zoom_step_mul_100) / 100.0;
        (font_size + adj * adj_step).max(1.0)
    }

    /// Calculate cosmic-text metrics from font size, adjusted for zoom.
    pub fn metrics(&self, zoom_adj: i8) -> Metrics {
        let font_size = self.font_size_adjusted(zoom_adj);
        let line_height = (font_size * 1.4).ceil();
        Metrics::new(font_size, line_height)
    }
}

/// Maximum number of linewraps followed outside of the viewport during search highlighting.
/// Duplicated from alacritty.
/// A regex expression can start or end outside the visible screen. Therefore, without this constant, some regular expressions would not match at the top and bottom.
pub const MAX_SEARCH_LINES: usize = 100;

/// Cell-aware pixel size: the widget's size plus the derived cell
/// metrics, implementing `alacritty_terminal`'s `Dimensions`.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    pub cell_width: f32,
    pub cell_height: f32,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "surface px are < 2^24 (exact in f32); floor is the rows-per-screen contract"
    )]
    fn screen_lines(&self) -> usize {
        ((self.height as f32) / self.cell_height).floor() as usize
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "surface px are < 2^24 (exact in f32); floor is the cols-per-screen contract"
    )]
    fn columns(&self) -> usize {
        ((self.width as f32) / self.cell_width).floor() as usize
    }
}

impl From<Size> for WindowSize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "WindowSize fields are u16; line/col/cell counts are bounded far below 65536"
    )]
    fn from(size: Size) -> Self {
        Self {
            num_lines: size.screen_lines() as u16,
            num_cols: size.columns() as u16,
            cell_width: size.cell_width as u16,
            cell_height: size.cell_height as u16,
        }
    }
}

/// Forwards alacritty terminal events into the app's global event channel,
/// stamping each one with the id of the tab that produced it.
#[derive(Clone)]
pub struct TaggedEventProxy {
    tab_id: TabId,
    tx: mpsc::UnboundedSender<(TabId, Event)>,
}

impl EventListener for TaggedEventProxy {
    fn send_event(&self, event: Event) {
        // TODO: handle error
        let _ = self.tx.send((self.tab_id, event));
    }
}

/// The shell's prompt zone, from the shell's own OSC 133 marks, the one
/// state the rich-input prompt-detection gate reads beside the grid-read.
/// Written only by the event surface ([`Terminal::note_prompt_start`],
/// [`Terminal::note_command_start`]); a `133;D` report flips nothing (the
/// next `A` confirms the prompt), and RIS returns it to `Unfed` with
/// everything else the reset clears.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PromptZone {
    /// No mark seen yet — no integration on this shell, or nothing
    /// reported: the grid-read decides, exactly as today.
    #[default]
    Unfed,
    /// `133;A` seen with no `C` since — the shell is printing its
    /// prompt; the overlays may be live.
    InPrompt,
    /// `133;C` seen — the entered command is running; the
    /// integration arm stands aside to the grid-read.
    InCommand,
}

/// The fresh-prompt latch (autosuggest spec, the settle+finish ruling;
/// the owner's 2026-11-29 report, "autocomplete sometimes stops"): the
/// engine's record that a prompt is due and its anchor not yet read.
/// Armed by the finish edge and by the shell's own prompt-start mark
/// ([`Terminal::note_prompt_start`]), it stands across the empty line
/// a command's output leaves before its prompt — the edge's own
/// update can land on that line, a frame ahead of the prompt — and
/// the first non-empty cursor line spends it: that line is the prompt
/// when the burst coalesced, and never a line the user typed later
/// (the type-ahead guard's own limit stands — a latch that outlived
/// its prompt would key the anchor onto whatever came next). A
/// foreground child, the command-start mark, and a reset spend it:
/// the prompt is over. The settle close keeps its own latch
/// ([`Terminal::settle_prompt_pending`]): a shell's startup banner
/// stands between that close and its first prompt, where nothing but
/// the prompt follows a finish.
#[derive(Debug, Default)]
struct PromptLatch {
    armed: bool,
}

impl PromptLatch {
    /// A prompt is due.
    fn arm(&mut self) {
        self.armed = true;
    }

    /// The prompt is over, none read.
    fn disarm(&mut self) {
        self.armed = false;
    }

    /// Whether this update owes an adoption, over the cursor line it
    /// scraped: an armed latch answers `true` and stands while the
    /// line is empty, answers `true` once on the first non-empty
    /// line, and answers `false` ever after until re-armed.
    fn moment(&mut self, before_cursor: &str) -> bool {
        if before_cursor.is_empty() {
            self.armed
        } else {
            std::mem::take(&mut self.armed)
        }
    }
}

/// One terminal: the `alacritty_terminal` grid behind a `FairMutex`,
/// its cosmic-text buffer, the PTY notifier, and the state that
/// renders one grid into the other.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is its own engine fact (focus, config, foreground bookkeeping, bright-bold); not a state machine to reshape"
)]
pub struct Terminal {
    pub metadata_set: IndexSet<Metadata>,
    pub needs_update: bool,
    pub term: Arc<FairMutex<Term<TaggedEventProxy>>>,
    pub url_regex_search: RegexSearch,
    /// The scan's spotted links, rebuilt every `update()` (link-hover
    /// spec): each entry carries its range and the address it opens,
    /// the range's own text for the built-in pattern's matches and a
    /// rule's filled template for its matches (link-rules spec). The
    /// one list `link_at` reads — no regex ever runs on a lookup.
    pub regex_matches: Vec<LinkMatch>,
    /// The configured link rules, compiled (link-rules spec): the ones
    /// that compiled, in config order, standing ready for every
    /// update's scan beside the built-in pattern. Replaced by
    /// `compile_link_rules` when the configured list changes.
    link_rules: Vec<CompiledRule>,
    /// The configured list the standing `link_rules` were compiled
    /// from: what a `set_config` pass compares the incoming list
    /// against, so an unchanged list compiles nothing again.
    link_rules_source: Vec<LinkRule>,
    /// The path links' state (path-links spec): the last scan's
    /// candidates, the paths the worker confirmed, the ones standing
    /// queued, and the seam to the worker. Rebuilt in part by every
    /// `update()`'s scan, beside the spotted list.
    path_links: PathLinks,
    pub active_regex_match: Option<alacritty_terminal::term::search::Match>,
    pub active_hyperlink_id: Option<String>,
    bold_font_weight: Weight,
    host: Box<dyn TextHost>,
    is_focused: bool,
    master_fd: Option<fs::File>,
    colors: Colors,
    default_attrs: Attrs<'static>,
    dim_font_weight: Weight,
    notifier: Notifier,
    /// Whether autosuggestions compute, the resolved options flag, re-read
    /// at every `set_config`.
    autosuggestions_enabled: bool,
    /// Whether the path provider joins the merge, the resolved options
    /// flag, re-read at every `set_config`; also stops the listing cache's
    /// reads when off.
    autosuggestions_paths_enabled: bool,
    /// Whether the command-name provider joins the merge, the resolved
    /// options flag, re-read at every `set_config`. The snapshot itself is
    /// spawn truth and never re-walks.
    autosuggestions_commands_enabled: bool,
    /// Whether the curated-specs provider joins the merge, the resolved
    /// options flag, re-read at every `set_config`. The table itself is
    /// static universal knowledge; only the gate is state.
    autosuggestions_specs_enabled: bool,
    /// The user-declared alias map: the resolved
    /// `[autosuggestions.aliases]` table re-targeting the specs provider's
    /// command word, re-read at every `set_config` so a map change applies
    /// live at the next typed prefix. Config truth, never spawn truth:
    /// unlike the catalog snapshot, it follows the config, not the pty's
    /// birth.
    autosuggestions_aliases: HashMap<String, String>,
    /// The specs provider's table: the built-in floor overlaid by
    /// `completions.toml` and the installed extended tier, re-read at every
    /// `set_config` so an edited or dropped file applies live at the next
    /// typed prefix. Config truth beside the config, never spawn truth. A
    /// shared slice, so the whole-table swap is an `Arc` pointer swap.
    autosuggestions_specs_table: Arc<[suggest::SpecCommand]>,
    /// Whether the completion files still load on a background thread
    /// (async-completions): `true` until the app's load lands, the
    /// menu answering with a loading row while the specs tier stays
    /// silent. Set on the same `set_config` pass that swaps in the
    /// table.
    autosuggestions_specs_loading: bool,
    /// Whether history commits carry their working directory and persist
    /// DropTerm-side, the resolved options flag, re-read at every
    /// `set_config`; a flip applies at the next commit.
    autosuggestions_history_context: bool,
    /// The history store's resolved path: the options' explicit path or the
    /// state seat's default, fixed at construction; every later read and
    /// write keys on it.
    history_state_path: PathBuf,
    /// Whether the menu's match ladder carries its fuzzy rung, the resolved
    /// options flag, re-read at every `set_config`.
    autosuggestions_menu_fuzzy: bool,
    /// The spawn-time environment-variable names (suggest-depth
    /// spec, LG4) — spawn truth, fixed at construction, never
    /// rewritten by `set_config`.
    spawn_env_names: Arc<[String]>,
    /// Whether the completion menu computes, the resolved options flag,
    /// re-read at every `set_config`; an off flip closes a showing menu on
    /// the spot.
    autosuggestions_menu_enabled: bool,
    /// The auto-popup opt-in, the resolved options flag, re-read at every
    /// `set_config`.
    autosuggestions_menu_auto: bool,
    /// Who owns the prompt line, the mode truth the routing reads: the
    /// resolved options flag, re-read at every `set_config`, so the mode
    /// switch flips live.
    input_mode: InputMode,
    /// The menu's density (suggest-overlay SO-10): the resolved
    /// `input_compact_rows` flag, re-read at every `set_config`. The
    /// row budget reads it: a compact row is half a comfortable one.
    input_compact_rows: bool,
    /// Whether the argument hint line rides the menu (suggest-overlay
    /// SO-10): the resolved `input_argument_hint` flag, re-read at
    /// every `set_config`. The row budget pays for the line first.
    input_argument_hint: bool,
    /// Whether the open menu's session is auto-managed: an auto-opened menu
    /// closes itself when narrowing leaves one or nothing; a chord-opened
    /// one obeys only its own rules (the press, the lifecycle moments).
    /// Reset on every open, either kind.
    menu_auto_opened: bool,
    /// One-shot accept-echo suppression: a menu accept's write echoes back
    /// as a typed change, and the update that lands it must not re-collect,
    /// or the menu pops over the line the accept just completed. The accept
    /// and fill paths arm it; in rich mode the first update that sees a
    /// typed change on a live pane consumes it, in `native` the popup's own
    /// chain does, so only a genuine new keystroke re-collects.
    menu_accept_echo: bool,
    /// The idle-delay display gate, the resolved options value, re-read at
    /// every `set_config`: the observation carries it per update, so a live
    /// flip applies without a respawn.
    autosuggestions_delay_ms: u16,
    /// When the typed segment last changed, the idle clock the
    /// observation's `typed_idle_ms` resolves from. Reset before the step
    /// whenever this update's `before_cursor` differs from the last seen (a
    /// keystroke's own update reads as just-typed, instant dismiss) and
    /// after the step whenever the model adopted a fresh anchor (a new line
    /// is new typing). An unchanged line keeps its accumulated idle: the
    /// user's typing is the fact, the viewport is not.
    suggest_typed_at: Instant,
    /// The last update's bottom-row text — the change detector the
    /// idle clock resets on.
    suggest_last_before_cursor: String,
    /// The anchor as of the last update — the adoption detector
    /// (first adoption and every re-adoption both change it).
    suggest_last_anchor: Option<String>,
    /// The program the tab is spawned as, spawn truth fixed for the
    /// terminal's life; the path provider's allowlist gate reads it at
    /// every observation build.
    spawned_program: String,
    /// The WSL history seed's thread (windows-wsl, P62): started at
    /// construction when autosuggestions are on and the spawn names a
    /// distribution, drained by [`Terminal::update`] at the first
    /// update that finds it finished — nothing waits on a cold
    /// distribution.
    wsl_history_seed: Option<std::thread::JoinHandle<Vec<String>>>,
    /// The spawn-time HOME, the `~` root, read from spawn-resolved truth at
    /// every listing refresh.
    spawn_home: Option<String>,
    /// Our own machine's name as the options brought it (path-links
    /// spec, criterion 7): what an OSC 7 report's host is compared
    /// against. Spawn truth, never rewritten by `set_config`.
    hostname: Option<String>,
    /// The command catalog's spawn-time snapshot (command-catalog
    /// spec): the sorted executable basenames of the spawn-time
    /// `$PATH` — walked once at construction from the environment
    /// the pty exec inherits, never rescanned (PATH changes
    /// mid-session are rare; a rescan policy is ask-first forever).
    command_catalog: Vec<String>,
    /// The path provider's listing cache (see [`PathListingCache`]);
    /// refreshed inside the synchronous update flow, never from a thread.
    path_cache: PathListingCache,
    /// The generator runner: spawn, deadline, and stale-while-revalidate
    /// cache engine-side; it dies with the terminal, so a respawn starts
    /// its cache empty.
    generator: GeneratorRunner,
    /// The ghost tint: the scheme fg→bg blend, computed at construction and
    /// every `set_config`, never per frame.
    ghost_color: cosmic_text::Color,
    /// The foreground-transition bookkeeping: the foreground check's value
    /// at the previous update; the running→idle edge is the finish that
    /// marks the next observation a fresh prompt.
    last_foreground_child: bool,
    /// The command timer: engine-owned beside the diff that feeds it,
    /// timing always on, an `Option` write per update, display and tick
    /// gated downstream. A fresh terminal (a respawn) carries a fresh
    /// timer: no duration survives either.
    timer: CommandTimer,
    /// The drain-once finish latch: `command-notify`'s seam, armed with the
    /// just-frozen duration on the same edge that froze it, read exactly
    /// once ([`Self::take_command_finished`]). The band's frozen display is
    /// unaffected by the drain: it reads [`Self::command_frozen`], which
    /// serves until the next start.
    command_finished: Option<Duration>,
    /// Output landed on this tab while the surface was hidden and no
    /// interaction has acknowledged it since. Set by the active tab's
    /// wakeup while hidden; cleared by terminal touch or tab activation,
    /// never by the show itself, because a mark cleared on show is never
    /// seen. A `Cell` because the touch funnels ([`Self::input_scroll`],
    /// [`Self::paste`], [`Self::scroll`]) take `&self`. Dies with the
    /// terminal, so a respawn or session restore starts clean by
    /// construction.
    missed_activity: Cell<bool>,
    /// The shell's own cwd report, the path seat's authoritative source,
    /// outranking the `/proc` cwd and the ssh stand-in while it stands.
    /// Written only by the event surface
    /// ([`Self::note_current_directory`]); a malformed report is ignored
    /// whole, a newer one replaces whatever stood. Dies with the terminal,
    /// so a respawn starts clean by construction.
    reported_cwd: Option<ReportedCwd>,
    /// The shell's prompt zone, the `133;A`/`133;C` marks' state machine,
    /// written only by the event surface and read by the rich-input
    /// prompt-detection gate. Dies with the terminal, so a respawn starts
    /// `Unfed` by construction.
    prompt_zone: PromptZone,
    /// The running command's own progress report (osc94-progress
    /// spec) — the OSC 9;4 state and last value, written only by
    /// the event surface ([`Self::note_progress_report`]) and
    /// cleared by state 0, the foreground handoff (`update()`'s
    /// finish edge), and `PROGRESS_DECAY` without a refresh. Dies
    /// with the terminal, so a respawn starts clean by
    /// construction.
    reported_progress: Option<ReportedProgress>,
    /// The program's own status report (OSC 7501, osc7501-status
    /// spec) — the root record alone, `app`/`title`/`msg`/`kind`
    /// ignored by design. Written only by the event surface
    /// ([`Self::note_program_status`]); cleared by the root
    /// `state=clear`, the foreground handoff for `working`/`blocked`
    /// alone ([`Terminal::update`]'s finish edge), a full reset
    /// ([`Self::note_terminal_reset`], RIS), and the terminal's own
    /// death. Dies with the terminal, so a respawn starts clean by
    /// construction.
    program_status: Option<ProgramStatus>,
    /// The inline-image session machine's open half (iterm-images
    /// spec): one `MultipartFile` per terminal (OQ-1 — imgcat never
    /// interleaves), a new header aborting whatever stood. `None` is
    /// idle. Dies with the terminal, so a respawn starts clean by
    /// construction.
    image_session: Option<PendingImage>,
    /// The inline-image id issuer: monotonic per terminal, ids outlive
    /// eviction, and a respawn's ids restart with the fresh store beside
    /// them.
    image_seq: u64,
    /// The decoded-image store: id → pixels, oldest-evicted under the
    /// budget. Shared to the widget through the Arc, the grid carries ids,
    /// this is the pixel side. Dies with the terminal, so a respawn starts
    /// it empty by construction.
    pub images: Arc<Mutex<ImageStore>>,
    /// Whether the inline-image pipeline runs, the resolved
    /// `images_enabled` flag, re-read at every `set_config`; false makes
    /// OSC 1337 inert end to end (the arm never places).
    images_enabled: bool,
    /// The kitty graphics transmissions in flight (kitty-images
    /// spec), keyed by the first chunk's client `i` — `None` is the
    /// anonymous slot, one at a time; a new header replaces whatever
    /// stood under its key. Dies with the terminal, so a respawn
    /// starts clean by construction.
    kitty_chunks: HashMap<Option<u32>, KittyChunk>,
    /// The kitty client-id → store-id map: `i=` remaps on every retransmit;
    /// deletion and queries by `i` resolve through it. `I=` numbers are the
    /// store ids themselves, sequential from 1 by construction.
    kitty_ids: HashMap<u32, u64>,
    /// The kitty placements by placement id: each seats under its own cell
    /// id so the move sweep takes exactly it, while its pixels, copied once
    /// at creation, are reused across every move (the same id, the same
    /// renderer handle, no flicker). Dies with the terminal.
    kitty_placements: HashMap<u32, KittyPlacement>,
    /// The most recently transmitted kitty image's store id, `d=n`/`d=N`'s
    /// target.
    kitty_last: Option<u64>,
    /// The settle-close's fresh-prompt latch: set when the spawn settle
    /// closes, held until an anchor is adopted or a child runs, the shell's
    /// first prompt can land after the settling update.
    settle_prompt_pending: bool,
    /// The finish-edge and prompt-start fresh-prompt latch (autosuggest
    /// spec): armed when a command finishes or the shell reports its
    /// prompt starting, spent by the first line it reads ([`PromptLatch`]).
    prompt_latch: PromptLatch,
    /// The autosuggest state, engine-owned, per the status-glance lesson:
    /// it dies with the terminal, so a respawn (a fresh terminal) resets
    /// history by construction.
    suggest: Suggest,
    /// The completion menu's state: the pure model, owned beside `suggest`
    /// so the collection, the scoped presses, and the accept funnel share
    /// one truth, and die with the terminal, like the ring.
    menu: suggest::MenuState,
    search_regex_opt: Option<RegexSearch>,
    search_value: String,
    shell_pid: Option<u32>,
    size: Size,
    /// The grid recorded at the tab's spawn, the resting grid the status
    /// band's grid segment measures deviation against. Owned by the
    /// [`SpawnSettle`] state machine; dies with the terminal, so a respawn
    /// (a fresh terminal) resets it by construction.
    spawn_grid: (u16, u16),
    spawn_settle: SpawnSettle,
    use_bright_bold: bool,
    zoom_adj: i8,
}

/// The spawn-grid settle: a fresh terminal's first resizes are not user
/// deviations, because the construction default and the granted-size stream
/// land before the resting grid exists, so the record re-baselines through
/// them and freezes only once the surface has settled. The settle's one
/// runtime arm is the paint: a pane's first frame under nonzero granted
/// bounds calls [`Self::settle_spawn_grid_now`] (the `TerminalView`'s
/// `resize_to_bounds`), which is the whole close; no app-side arm exists
/// beside it.
enum SpawnSettle {
    /// The surface is opening: every resize re-baselines the record
    /// (opening churn) until the pane's first granted frame closes
    /// the settle in the paint.
    WaitingAdoption,
    /// A laid-out surface exists (or an adoption just landed): the
    /// next resize is the settling one — it records the resting
    /// grid and closes the settle.
    NextResize,
    /// The resting grid is recorded; every later resize is a
    /// deviation for the band to report.
    Settled,
}

/// The path provider's engine-side listing cache (path-suggest
/// spec): the canonical parent directory of the token being
/// completed — the cache key — paired with its sorted (name,
/// is-a-directory) entries. Refreshed inside the synchronous update
/// flow, only when the key changes (never per keystroke within one
/// parent) and only on an eligible, enabled tab; any read error
/// caches an empty listing, so IO failure degrades to silence,
/// never a panic and never a stale entry after the key changes.
#[derive(Default)]
struct PathListingCache {
    /// The canonical parent the entries belong to; `None` until a
    /// first resolvable path token arrives.
    key: Option<PathBuf>,
    /// The key's entries, sorted by name; empty on any read error.
    entries: Vec<(String, bool)>,
}

impl PathListingCache {
    /// The reduced listing for `token`'s canonical parent: the
    /// observation's `path_listing` input. `gates_open` is the master
    /// toggle and the spawn allowlist together, a closed gate returns
    /// before any filesystem touch, and `token: None` (no path-shaped word
    /// being entered) is no path-completion context. The filesystem read
    /// happens only when the resolved parent differs from the cached key.
    fn listing_for<'a>(
        &'a mut self,
        gates_open: bool,
        token: Option<&str>,
        home: Option<&str>,
        cwd: Option<&Path>,
    ) -> Option<&'a [(String, bool)]> {
        if !gates_open {
            return None;
        }
        let token = token?;
        let parent = resolve_token_parent(token, home, cwd)?;
        // The canonical parent is the key — same directory under two
        // spellings reads once; the resolved spelling keys the
        // silence when canonicalization itself fails (the directory
        // does not exist, or cannot be walked).
        let key = fs::canonicalize(&parent).unwrap_or(parent);
        if self.key.as_ref() != Some(&key) {
            self.entries = read_sorted_entries(&key);
            self.key = Some(key);
        }
        Some(&self.entries)
    }
}

/// The token's parent directory, resolved absolute (path-suggest
/// spec): everything through the last `/` — or the whole `~` when
/// the token is the HOME root alone — with `~` expanded through the
/// spawn-time HOME and a relative parent joined onto the tab's
/// working directory. `None` when the parent cannot resolve (`~`
/// with no HOME, a relative parent with no cwd): silence, never a
/// guess.
fn resolve_token_parent(token: &str, home: Option<&str>, cwd: Option<&Path>) -> Option<PathBuf> {
    // The parent is everything through the last `/` — or the whole
    // `~` when the token is the HOME root alone.
    let parent = match token.rfind('/') {
        Some(idx) => &token[..=idx],
        None => token,
    };
    let path = if parent == "~" || parent.starts_with("~/") {
        let home = home?;
        let trimmed = home.trim_end_matches('/');
        PathBuf::from(format!("{trimmed}{}", &parent[1..]))
    } else {
        PathBuf::from(parent)
    };
    if path.is_absolute() {
        Some(path)
    } else {
        cwd.map(|cwd| cwd.join(path))
    }
}

/// One directory's sorted (name, is-a-directory) entries: all-or-nothing,
/// any error along the way (unreadable directory, a failed stat, a
/// non-UTF-8 name that could never be safely suggested) yields the empty
/// listing. The is-a-directory bit is readdir's own `d_type` truth: a
/// symlink to a directory completes without the `/`, the honest no-follow
/// answer. The listing is the directory's own entries only: `./` and `../`
/// are never rows; a token typed `../` reaches its parent through
/// `resolve_token_parent`.
fn read_sorted_entries(dir: &Path) -> Vec<(String, bool)> {
    let Some(read_dir) = fs::read_dir(dir).ok() else {
        return Vec::new();
    };
    let mut entries: Vec<(String, bool)> = read_dir
        .map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let is_dir = entry.file_type().ok()?.is_dir();
            Some((name, is_dir))
        })
        .collect::<Option<Vec<(String, bool)>>>()
        .unwrap_or_default();
    entries.sort_unstable();
    entries
}

/// The command catalog's snapshot walk: every executable basename on
/// `path`, regular files carrying an execute bit, symlinks followed (the
/// `python3` → `python3.11` shape PATH abuts in), deduplicated
/// case-sensitively into one sorted set, the shape the candidate logic
/// scans. A missing or unreadable PATH directory contributes nothing, never
/// a guess; a non-UTF-8 name could never be safely suggested, so it is
/// skipped too.
#[cfg(unix)]
fn command_catalog_from_path(path: Option<&str>) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;

    let Some(path) = path else {
        return Vec::new();
    };
    let mut names = BTreeSet::new();
    for dir in std::env::split_paths(path) {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            // `DirEntry::metadata` does not follow symlinks; the
            // joined path's stat does.
            let Ok(meta) = fs::metadata(entry.path()) else {
                continue;
            };
            if meta.is_file()
                && meta.permissions().mode() & 0o111 != 0
                && let Some(name) = entry.file_name().into_string().ok()
            {
                names.insert(name);
            }
        }
    }
    names.into_iter().collect()
}

// Windows has no execute bit to walk by (windows-build, W8; plan
// decision: silence is never a guess), so the catalog is empty there.
#[cfg(not(unix))]
fn command_catalog_from_path(_path: Option<&str>) -> Vec<String> {
    Vec::new()
}

/// The history seed's one-time read: the shell's own persistent history
/// file under its base, the Linux files under the spawn-time HOME, the
/// `PSReadLine` files under %APPDATA% on Windows and read nowhere else,
/// read once at spawn and never written, any IO failure degrading to an
/// empty seed (silence, never a guess). The allowlist is implicit in the
/// file mapping: a program with no standard history file seeds nothing.
fn shell_history_seed(program: &str, home: Option<&str>) -> Vec<String> {
    let Some(file) = suggest::shell_history_file(program) else {
        return Vec::new();
    };
    // The base follows the file: a `Microsoft/`-headed path is
    // PSReadLine's, joined to %APPDATA% (`dirs::config_dir()`) on
    // Windows alone; every other mapped file joins the spawn-time
    // HOME as today.
    let base = if file
        .to_str()
        .is_some_and(|path| path.starts_with("Microsoft/"))
    {
        if cfg!(windows) {
            dirs::config_dir()
        } else {
            None
        }
    } else {
        home.map(PathBuf::from)
    };
    let Some(base) = base else {
        return Vec::new();
    };
    fs::read_to_string(base.join(file))
        .map(|contents| suggest::parse_shell_history(program, &contents))
        .unwrap_or_default()
}

/// The history store's default state-seat path (suggest-depth spec,
/// OQ-2): `history.ron` under the session state directory — history
/// is state, not config. The options' override field resolves here
/// when unset; the pty test harness points its terminals at temp
/// paths so suites never read or write the real seat.
fn default_history_state_path() -> PathBuf {
    crate::core::session::state_dir().join("history.ron")
}

/// The persisted history store's one-time boot read (suggest-depth
/// spec, OQ-2): `DropTerm`'s own committed commands with their cwds,
/// read once at spawn and handed to the ring seed before the
/// contextless shell-history file. A missing file is a silent first
/// run; anything invalid — unreadable, unparseable, or a wrong
/// version — quarantines to a `.bak` sibling (the session store's
/// pattern) and seeds nothing. Never panics on bad input.
fn history_store_seed(path: &Path) -> Vec<(String, Option<String>)> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        // A missing file is the silent first run, not an error.
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            log::warn!("failed to read history store {}: {err}", path.display());
            return quarantine_history_store(path);
        }
    };
    if let Some(store) = suggest::parse_history_store(&text) {
        store.into_seed_pairs()
    } else {
        log::warn!("failed to parse history store {}", path.display());
        quarantine_history_store(path)
    }
}

/// Moves an invalid history store aside so the next save cannot be
/// blocked by (or silently merge with) the bad file — the session
/// store's own quarantine pattern, `history.ron.bak` replacing an
/// older backup.
fn quarantine_history_store(path: &Path) -> Vec<(String, Option<String>)> {
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".bak");
    // A failed rename is logged and survived: the bad file stays,
    // the boot still seeds fresh, and the next save overwrites it.
    if let Err(err) = fs::rename(path, &backup) {
        log::warn!(
            "failed to move history store {} aside: {err}",
            path.display()
        );
    }
    Vec::new()
}

/// Merges one committed command into the app-global history store and
/// writes it back atomically: load (a bad standing file quarantines and a
/// fresh store starts), commit, then the shared tmp-sibling + fsync +
/// rename dance. Every tab commits into the same union, so a write merges
/// rather than clobbers its peers' entries.
fn save_history_store_commit(path: &Path, command: &str, cwd: Option<&str>) -> io::Result<()> {
    let mut store = match fs::read_to_string(path) {
        Ok(text) => suggest::parse_history_store(&text).unwrap_or_else(|| {
            log::warn!(
                "history store {} was invalid; quarantining and starting fresh",
                path.display()
            );
            quarantine_history_store(path);
            suggest::HistoryStore::new()
        }),
        Err(err) if err.kind() == io::ErrorKind::NotFound => suggest::HistoryStore::new(),
        Err(err) => return Err(err),
    };
    suggest::commit_store(&mut store, command, cwd);
    let text = suggest::history_store_text(&store).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "history store serialization failed",
        )
    })?;
    crate::core::session::write_text_atomic(path, &text)
}

impl Terminal {
    // TODO: error handling
    pub fn new(
        host: Box<dyn TextHost>,
        tab_id: TabId,
        event_tx: mpsc::UnboundedSender<(TabId, Event)>,
        term_config: Config,
        pty_options: &Options,
        options: &TerminalOptions,
        colors: &Colors,
    ) -> Result<Self, io::Error> {
        Self::with_path_stat(
            host,
            tab_id,
            event_tx,
            term_config,
            pty_options,
            options,
            colors,
            Some(Arc::new(Path::exists)),
        )
    }

    /// [`Terminal::new`] over a chosen existence read, the path worker's
    /// (path-links spec, criterion 3): the production read is
    /// `Path::exists`; a test hands in one that never answers; `None`
    /// builds no worker at all.
    #[expect(
        clippy::similar_names,
        reason = "fg/bg pair is terminal color vocabulary"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "Terminal::new's signature and the read it hands the worker: one construction, not two shapes of it"
    )]
    fn with_path_stat(
        mut host: Box<dyn TextHost>,
        tab_id: TabId,
        event_tx: mpsc::UnboundedSender<(TabId, Event)>,
        term_config: Config,
        pty_options: &Options,
        options: &TerminalOptions,
        colors: &Colors,
        stat: Option<PathStat>,
    ) -> Result<Self, io::Error> {
        let font_stretch = options.font_stretch;
        let font_weight = options.font_weight;
        let dim_font_weight = options.dim_font_weight;
        let bold_font_weight = options.bold_font_weight;
        let use_bright_bold = options.use_bright_bold;

        let metrics = options.metrics(0);

        let default_bg = convert_color(colors, Color::Named(NamedColor::Background));
        let default_fg = convert_color(colors, Color::Named(NamedColor::Foreground));

        // The history store's resolved seat (suggest-depth spec,
        // OQ-2): the options' explicit path or the state default,
        // resolved once — the boot seed and every later write key on
        // the same file.
        let history_state_path = options
            .history_state_path
            .clone()
            .unwrap_or_else(default_history_state_path);
        let mut metadata_set = IndexSet::new();
        let default_metada = Metadata::new(default_bg, default_fg);
        let (default_metada_idx, _) = metadata_set.insert_full(default_metada);

        // TODO: set color to default fg
        let default_attrs = Attrs::new()
            .family(Family::Monospace)
            .weight(Weight(font_weight))
            .stretch(font_stretch)
            .color(default_fg)
            .metadata(default_metada_idx);

        // The host owns the buffer and measures the cell through its
        // toolkit's font system (the shared-core seam): everything
        // above is plain cosmic-text data, everything below is grid
        // arithmetic on the measured answer.
        let (cell_width, cell_height) = host.init_and_measure(&default_attrs, &metrics);

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "default 80x24 grid in px: ceil is the min-size contract, far below u32::MAX"
        )]
        let size = Size {
            width: (80.0 * cell_width).ceil() as u32,
            height: (24.0 * cell_height).ceil() as u32,
            cell_width,
            cell_height,
        };
        // The generator runner: spawn truth only, the shell gate, the
        // spawn-PATH git binary, the spawn HOME, plus the wakeup channel
        // the landed fetches nudge (the clone; the proxy owns the
        // original).
        let generator = GeneratorRunner::new(
            &options.spawned_program,
            options.spawn_path.as_deref(),
            options.spawn_home.as_deref(),
            tab_id,
            event_tx.clone(),
        );
        // The path links' worker (path-links spec, criterion 3): the
        // coordinator thread over the engine's own channel halves, its
        // handle held by the path state. A thread that cannot start
        // costs its one line and a terminal whose file paths are no
        // links; `None` builds none at all.
        let path_links = match stat {
            Some(stat) => {
                let (checks, checks_rx) = mpsc::channel(PATH_CHECK_BUDGET);
                let (answers, answers_rx) = mpsc::unbounded_channel();
                match PathWorker::start(tab_id, event_tx.clone(), checks_rx, answers, stat) {
                    Some(worker) => PathLinks::attached(checks, answers_rx, worker),
                    None => PathLinks::detached(),
                }
            }
            None => PathLinks::detached(),
        };
        let event_proxy = TaggedEventProxy {
            tab_id,
            tx: event_tx,
        };
        let term = Arc::new(FairMutex::new(Term::new(
            term_config,
            &size,
            event_proxy.clone(),
        )));

        let window_id = 0;
        let pty = tty::new(pty_options, size.into(), window_id)?;
        #[cfg(not(windows))]
        let shell_pid = Some(pty.child().id());
        #[cfg(windows)]
        let shell_pid = pty.child_watcher().pid().map(std::num::NonZero::get);

        // The dup'd master handle foreground-process detection reads:
        // cloned before `pty` moves into the EventLoop, the same
        // construction-time window that captures `shell_pid`. Non-unix
        // keeps `None`, the check fails open there. A clone failure also
        // reads as "no process".
        #[cfg(unix)]
        let master_fd = pty.file().try_clone().ok();
        #[cfg(not(unix))]
        let master_fd = None;

        let pty_event_loop = EventLoop::new(
            term.clone(),
            event_proxy,
            pty,
            pty_options.drain_on_exit,
            false,
        )?;
        let notifier = Notifier(pty_event_loop.channel());
        let _pty_join_handle = pty_event_loop.spawn();

        // The construction grid is the spawn record's honest starting
        // value: the default the pty opened at, replaced by the
        // resting grid once the surface's opening settles.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "cell counts fit u16 by construction — a screen beyond 65k cells does not exist"
        )]
        let spawn_grid = (size.columns() as u16, size.screen_lines() as u16);

        let mut terminal = Self {
            active_regex_match: None,
            active_hyperlink_id: None,
            url_regex_search: url_regex_search(),
            regex_matches: Vec::new(),
            link_rules: Vec::new(),
            link_rules_source: options.link_rules.clone(),
            path_links,
            bold_font_weight: Weight(bold_font_weight),
            host,
            colors: *colors,
            default_attrs,
            dim_font_weight: Weight(dim_font_weight),
            metadata_set,
            needs_update: true,
            notifier,
            autosuggestions_enabled: options.autosuggestions_enabled,
            images_enabled: options.images_enabled,
            autosuggestions_paths_enabled: options.autosuggestions_paths_enabled,
            autosuggestions_commands_enabled: options.autosuggestions_commands_enabled,
            autosuggestions_specs_enabled: options.autosuggestions_specs_enabled,
            autosuggestions_aliases: options.autosuggestions_aliases.clone(),
            autosuggestions_specs_table: options.autosuggestions_specs_table.clone(),
            autosuggestions_specs_loading: options.autosuggestions_specs_loading,
            autosuggestions_history_context: options.autosuggestions_history_context,
            history_state_path: history_state_path.clone(),
            autosuggestions_menu_fuzzy: options.autosuggestions_menu_fuzzy,
            spawn_env_names: options.spawn_env_names.clone(),
            autosuggestions_menu_enabled: options.autosuggestions_menu_enabled,
            autosuggestions_menu_auto: options.autosuggestions_menu_auto,
            input_mode: options.input_mode,
            input_compact_rows: options.input_compact_rows,
            input_argument_hint: options.input_argument_hint,
            menu_auto_opened: false,
            menu_accept_echo: false,
            autosuggestions_delay_ms: options.autosuggestions_delay_ms,
            suggest_typed_at: Instant::now(),
            suggest_last_before_cursor: String::new(),
            suggest_last_anchor: None,
            spawned_program: options.spawned_program.clone(),
            wsl_history_seed: options
                .spawn_wsl
                .as_ref()
                .filter(|_| options.autosuggestions_enabled)
                // A bare inner shell's seed stays silent at the read —
                // the thread is never started for one (the review's
                // fix): no wasted read.
                .filter(|tab| tab.inner != crate::core::wsl::InnerShell::Other)
                .map(|tab| {
                    let distro = tab.distro.clone();
                    let inner = tab.inner;
                    std::thread::spawn(move || crate::core::wsl::wsl_history_read(&distro, inner))
                }),
            spawn_home: options.spawn_home.clone(),
            hostname: options.hostname.clone(),
            command_catalog: command_catalog_from_path(options.spawn_path.as_deref()),
            path_cache: PathListingCache::default(),
            generator,
            ghost_color: suggest::ghost_color(colors),
            last_foreground_child: false,
            reported_progress: None,
            program_status: None,
            image_session: None,
            image_seq: 0,
            images: Arc::new(Mutex::new(ImageStore::default())),
            kitty_chunks: HashMap::new(),
            kitty_ids: HashMap::new(),
            kitty_placements: HashMap::new(),
            kitty_last: None,
            timer: CommandTimer::default(),
            command_finished: None,
            missed_activity: Cell::new(false),
            reported_cwd: None,
            prompt_zone: PromptZone::default(),
            settle_prompt_pending: false,
            prompt_latch: PromptLatch::default(),
            suggest: {
                // The history seed: read once at spawn, only on a tab whose
                // autosuggestions are on, a disabled feature never touches
                // the file, and only via the shell-gated default location.
                // The persisted context store seeds first: DropTerm's own
                // committed history with its cwds, so the shell file's
                // cross-session order wins collisions (commit's promote)
                // while the cwds ride through the map, and only while the
                // context key is on, so an off run never touches the file
                // (the session store's disabled-run ruling).
                let mut suggest = Suggest::new();
                if options.autosuggestions_enabled {
                    if options.autosuggestions_history_context {
                        suggest.seed_history_contexted(history_store_seed(&history_state_path));
                    }
                    suggest.seed_history(shell_history_seed(
                        &options.spawned_program,
                        options.spawn_home.as_deref(),
                    ));
                }
                suggest
            },
            menu: suggest::MenuState::new(),
            search_regex_opt: None,
            search_value: String::new(),
            shell_pid,
            size,
            spawn_grid,
            spawn_settle: SpawnSettle::WaitingAdoption,
            term,
            use_bright_bold,
            zoom_adj: Default::default(),
            is_focused: true,
            master_fd,
        };
        // The generators' eligibility onset (suggest-generators
        // spec): an eligible tab's first revalidation pre-warms the
        // cache at the spawn cwd, so the first Ctrl+Space serves
        // real rows — background workers under the deadline, never
        // blocking construction, never per keystroke. The master
        // suggest flag gates the onset: a suggest-off tab never
        // spawns the workers (a later menu open revalidates lazily
        // if one ever comes), which also keeps the machinery's
        // threads out of determinism-gated gpui pane pins.
        if options.autosuggestions_enabled {
            terminal
                .generator
                .revalidate(terminal.working_directory().as_deref());
        }
        // The rules compile once here; a `set_config` pass whose list
        // differs compiles them again.
        terminal.compile_link_rules();
        Ok(terminal)
    }

    pub fn buffer_weak(&self) -> Weak<Buffer> {
        self.host.buffer_weak()
    }

    /// Get the internal [`Buffer`]
    pub fn with_buffer<F: FnOnce(&Buffer) -> T, T>(&self, f: F) -> T {
        f(self.host.buffer())
    }

    /// Get the internal [`Buffer`], mutably
    pub fn with_buffer_mut<F: FnOnce(&mut Buffer) -> T, T>(&mut self, f: F) -> T {
        f(self.host.buffer_mut())
    }

    pub fn colors(&self) -> &Colors {
        &self.colors
    }

    pub fn effective_color(&self, index: usize) -> Rgb {
        if index == NamedColor::Background as usize {
            self.colors[index].unwrap_or_else(|| {
                // Allow using an unset background
                let [r, g, b, _] =
                    cosmic_text::Color(WINDOW_BG_COLOR.load(Ordering::SeqCst)).as_rgba();
                Rgb { r, g, b }
            })
        } else {
            self.colors[index].unwrap_or_default()
        }
    }

    pub fn default_attrs(&self) -> &Attrs<'static> {
        &self.default_attrs
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// The terminal's cell dimensions (cols, rows) — an in-memory
    /// derivation from the live [`Size`], read at view assembly
    /// under the same lock as [`Self::zoom_adj`], so the status
    /// band's grid segment tracks resizes without any snapshot or
    /// syscall discipline of its own.
    pub fn grid(&self) -> (u16, u16) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "cell counts fit u16 by construction — a screen beyond 65k cells does not exist"
        )]
        let (cols, rows) = (self.size.columns() as u16, self.size.screen_lines() as u16);
        (cols, rows)
    }

    /// The screen's rows at the bottom of the scrollback, trailing
    /// blanks trimmed, for the toggle-dump trace's read (the
    /// prompt-duplication repro's missing half): the same cell-walk
    /// the repro pin drives, shared here so the pin guards the reader
    /// the dump uses. The rows read are `0..screen_lines` whatever
    /// the display offset is, so under a scrolled-back view this is
    /// the last screen of output, not the rows the viewport shows
    /// ([`Terminal::links_on_screen`] reads those).
    pub fn visible_rows(&self) -> Vec<String> {
        use alacritty_terminal::index::Column;
        let term = self.term.lock();
        let grid = term.grid();
        let columns = grid.columns();
        // `0..screen_lines`: the rows the grid keeps below the
        // history. A viewport scrolled back reaches its top rows in
        // the history, at negative lines, which the grid indexes too
        // (the two link scans start there); this read leaves them.
        let lines = grid.screen_lines();
        let mut rows = Vec::with_capacity(lines);
        for line in 0..lines {
            let line = alacritty_terminal::index::Line(
                i32::try_from(line)
                    .expect("grid line indices are bounded by total_lines, far below i32::MAX"),
            );
            let row = &grid[line];
            let mut text = String::new();
            for column in 0..columns {
                text.push(row[Column(column)].c);
            }
            rows.push(text.trim_end().to_string());
        }
        rows
    }

    /// The grid recorded at the tab's spawn, the resting grid the status
    /// band's grid segment measures deviation against: the band narrates a
    /// grid only while the live one differs from this. Recorded through the
    /// spawn-settle machinery ([`Self::settle_spawn_grid_now`], the pane
    /// paint's first granted frame); a respawn is a fresh terminal, so its
    /// settle and record start over.
    pub fn spawn_grid(&self) -> (u16, u16) {
        self.spawn_grid
    }

    /// Arms the spawn-grid settle's close: the terminal's next
    /// resize records the resting grid and freezes the record.
    /// Test seam only — the runtime close rides
    /// [`Self::settle_spawn_grid_now`] in the pane's paint (the
    /// first granted frame is itself the settling moment, so no
    /// arm exists beside it); this entry keeps the `NextResize`
    /// state reachable for the suite. Arming a settled record is a
    /// no-op: a later adoption (every re-show) must never
    /// re-snapshot a frozen record.
    pub fn arm_spawn_grid_next_resize(&mut self) {
        if matches!(self.spawn_settle, SpawnSettle::WaitingAdoption) {
            self.spawn_settle = SpawnSettle::NextResize;
        }
    }

    /// Closes the spawn-grid settle at the grid the terminal already
    /// holds — records the resting grid, freezes the record, and
    /// marks the settle's close a fresh-prompt moment (autosuggest
    /// spec) so the next update may adopt the shell's first prompt.
    /// For the adoption-after-apply shape the pin funnel runs: the
    /// granted size applies first (the draw resized before the
    /// granted-size echo arrived), and `resize` no-ops on unchanged
    /// sizes — so an arm at that point would wait for a changed
    /// resize that never comes, the settle would never close, and
    /// the fresh-prompt latch would never arm (the 2026-10-24
    /// fresh-start trace: no tab ever adopted its anchor). A no-op
    /// on settled records, so a re-show's adoption can never
    /// re-snapshot a frozen record. `true` is the close itself — the
    /// fresh-prompt latch armed and the caller may owe the adoption
    /// one update; `false` is an already-settled record.
    pub fn settle_spawn_grid_now(&mut self) -> bool {
        if matches!(self.spawn_settle, SpawnSettle::Settled) {
            return false;
        }
        self.spawn_grid = self.grid();
        self.spawn_settle = SpawnSettle::Settled;
        // The settle's close is a fresh-prompt moment (autosuggest
        // spec): the update that follows may adopt the shell's
        // first prompt.
        self.settle_prompt_pending = true;
        true
    }

    pub fn zoom_adj(&self) -> i8 {
        self.zoom_adj
    }

    pub fn set_zoom_adj(&mut self, value: i8) {
        self.zoom_adj = value;
    }

    /// Substitute the host's concrete render family (a live
    /// `font_name` edit's resolved pick — the engine's own attrs stay
    /// `Family::Monospace`). A real change re-measures the cell
    /// through the host (`update_cell_size`, the zoom pass's own
    /// shape); `false` when the host's family is fixed at
    /// construction or the substitution was a no-op.
    pub fn set_font_family(&mut self, family: &str) -> bool {
        if !self.host.set_family(family) {
            return false;
        }
        self.update_cell_size();
        true
    }

    pub fn set_focused(&mut self, is_focused: bool) {
        let focus_changed = self.is_focused != is_focused;
        self.is_focused = is_focused;

        if focus_changed {
            // The completion menu closes on focus loss: an unfocused
            // surface must not hold an interaction overlay over a grid it
            // is not attending to.
            if !is_focused {
                self.menu.close();
            }
            // The caret rides the buffer build — the cursor cell's
            // fg/bg swap keys on this flag — so a real focus change
            // must arm a rebuild, or the swap only lands when
            // unrelated pty output next rebuilds the lines and a
            // re-shown surface paints no caret at all until then
            // (a non-focus-reporting shell like bash never emits
            // any).
            self.needs_update = true;

            let report_focus = self.term.lock().mode().contains(TermMode::FOCUS_IN_OUT);
            if report_focus {
                const FOCUS_IN: &[u8] = b"\x1b[I";
                const FOCUS_OUT: &[u8] = b"\x1b[O";

                let input = if is_focused { FOCUS_IN } else { FOCUS_OUT };
                self.input_no_scroll(input);
            }
        }
    }

    pub fn redraw(&self) -> bool {
        self.host.redraw()
    }

    pub fn set_redraw(&mut self, redraw: bool) {
        self.with_buffer_mut(|buffer| buffer.set_redraw(redraw));
    }

    pub fn input_no_scroll<I: Into<Cow<'static, [u8]>>>(&self, input: I) {
        self.notifier.notify(input);
    }

    pub fn input_scroll<I: Into<Cow<'static, [u8]>>>(&self, input: I) {
        self.clear_missed_activity();
        self.input_no_scroll(input);
        self.scroll(TerminalScroll::Bottom);
    }

    pub fn paste(&self, value: &str) {
        self.clear_missed_activity();
        // This code is ported from alacritty
        let bracketed_paste = {
            let term = self.term.lock();
            term.mode().contains(TermMode::BRACKETED_PASTE)
        };
        if bracketed_paste {
            self.input_no_scroll(&b"\x1b[200~"[..]);
            self.input_no_scroll(value.replace('\x1b', "").into_bytes());
            self.input_scroll(&b"\x1b[201~"[..]);
        } else {
            // In non-bracketed (ie: normal) mode, terminal applications cannot distinguish
            // pasted data from keystrokes.
            // In theory, we should construct the keystrokes needed to produce the data we are
            // pasting... since that's neither practical nor sensible (and probably an impossible
            // task to solve in a general way), we'll just replace line breaks (windows and unix
            // style) with a single carriage return (\r, which is what the Enter key produces).
            self.input_scroll(value.replace("\r\n", "\r").replace('\n', "\r").into_bytes());
        }
    }

    /// The shared spawn gate: the spawned program is an allowlisted shell,
    /// computed from spawn-resolved truth that never changes over the
    /// terminal's life, read at every observation build. Every static local
    /// provider (paths, catalog) gates on it; history never does.
    fn paths_eligible(&self) -> bool {
        suggest::is_allowlisted_shell(&self.spawned_program)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width != self.size.width || height != self.size.height {
            let instant = Instant::now();

            // The completion menu closes on resize (suggest-menu
            // spec): the panel is anchored to the cursor's cell, and
            // a reflow moves that anchor under a panel sized for the
            // old geometry.
            self.menu.close();

            // Clamp dimensions to ensure at least 1 row and 1 column,
            // preventing index-out-of-bounds panics in alacritty_terminal.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "one-cell minimum: cell px are positive and far below u32::MAX"
            )]
            let min_width = self.size.cell_width.ceil() as u32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "one-cell minimum: cell px are positive and far below u32::MAX"
            )]
            let min_height = self.size.cell_height.ceil() as u32;
            self.size.width = width.max(min_width);
            self.size.height = height.max(min_height);

            // The spawn-grid settle's only write site: opening churn
            // re-baselines, the settling resize records the resting
            // grid and freezes, and everything after is a deviation.
            match self.spawn_settle {
                SpawnSettle::WaitingAdoption => self.spawn_grid = self.grid(),
                SpawnSettle::NextResize => {
                    self.spawn_grid = self.grid();
                    self.spawn_settle = SpawnSettle::Settled;
                    // The settle's close is a fresh-prompt moment: the
                    // update that follows may adopt the shell's first
                    // prompt.
                    self.settle_prompt_pending = true;
                }
                SpawnSettle::Settled => {}
            }

            self.notifier.on_resize(self.size.into());
            self.term.lock().resize(self.size);

            #[expect(
                clippy::cast_precision_loss,
                reason = "surface px are < 2^24, exact in f32"
            )]
            self.with_buffer_mut(|buffer| {
                buffer.set_size(Some(width as f32), Some(height as f32));
            });

            self.needs_update = true;

            log::debug!("resize {:?}", instant.elapsed());
        }
    }

    pub fn scroll(&self, scroll: TerminalScroll) {
        self.clear_missed_activity();
        self.term.lock().scroll_display(scroll);
    }

    pub fn scroll_to(&self, ratio: f32) {
        let mut term = self.term.lock();
        let grid = term.grid();
        let total = grid.history_size() + grid.screen_lines();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "display offset and line counts are bounded by grid capacity (< i32::MAX)"
        )]
        let old_display_offset = grid.display_offset() as i32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            clippy::cast_precision_loss,
            reason = "total lines < 2^24 (exact in f32); the ratio math is the scroll contract"
        )]
        let new_display_offset =
            ((total as f32) * (1.0 - ratio)) as i32 - grid.screen_lines() as i32;
        term.scroll_display(TerminalScroll::Delta(
            new_display_offset - old_display_offset,
        ));
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "line counts < 2^24, exact in f32"
    )]
    pub fn scrollbar(&self) -> Option<(f32, f32)> {
        let term = self.term.lock();
        let grid = term.grid();
        if grid.history_size() > 0 {
            let total = grid.history_size() + grid.screen_lines();
            let start = total - grid.display_offset() - grid.screen_lines();
            let end = total - grid.display_offset();
            Some((
                (start as f32) / (total as f32),
                (end as f32) / (total as f32),
            ))
        } else {
            None
        }
    }

    /// The viewport's lines scrolled back from the bottom: `display_offset`
    /// under the same term lock the scrollbar's math takes, saturated into
    /// `u16`. Zero at the bottom, the band's chip filters it to absence
    /// downstream.
    pub fn scrolled_back_lines(&self) -> u16 {
        let term = self.term.lock();
        u16::try_from(term.grid().display_offset()).unwrap_or(u16::MAX)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "history and screen line counts are bounded by grid capacity (< i32::MAX)"
    )]
    pub fn search(&mut self, value: &str, forwards: bool) {
        // TODO: set max lines, run in thread?
        {
            let mut term = self.term.lock();

            if self.search_value != value {
                match RegexSearch::new(value) {
                    Ok(search_regex) => {
                        self.search_regex_opt = Some(search_regex);
                        self.search_value = value.to_string();
                        term.selection = None;
                    }
                    Err(err) => {
                        log::warn!("failed to parse regex {value:?}: {err}");
                        return;
                    }
                }
            }

            let Some(search_regex) = &mut self.search_regex_opt else {
                return;
            };

            // Determine search origin
            let grid = term.grid();
            let search_origin = match term
                .selection
                .as_ref()
                .and_then(|selection| selection.to_range(&term))
            {
                Some(range) => {
                    // TODO: determine correct search_origin, along with side below
                    if forwards {
                        range.end.add(grid, Boundary::Grid, 1)
                    } else {
                        range.start.sub(grid, Boundary::Grid, 1)
                    }
                }
                None => {
                    if forwards {
                        Point::new(Line(-(grid.history_size() as i32)), Column(0))
                    } else {
                        Point::new(
                            Line(grid.screen_lines() as i32 - 1),
                            Column(grid.columns() - 1),
                        )
                    }
                }
            };

            // Find next search match
            if let Some(search_match) = term.search_next(
                search_regex,
                search_origin,
                if forwards {
                    Direction::Right
                } else {
                    Direction::Left
                },
                // TODO: determine correct side, along with search_origin above
                if forwards { Side::Left } else { Side::Right },
                None,
            ) {
                // Scroll to match
                if forwards {
                    term.scroll_to_point(*search_match.end());
                } else {
                    term.scroll_to_point(*search_match.start());
                }

                // Set selection to match
                let mut selection =
                    Selection::new(SelectionType::Simple, *search_match.start(), Side::Left);
                selection.update(*search_match.end(), Side::Right);
                term.selection = Some(selection);
            }
        }

        self.update();
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "history and screen line counts are bounded by grid capacity (< i32::MAX)"
    )]
    pub fn select_all(&mut self) {
        {
            let mut term = self.term.lock();
            let grid = term.grid();
            let start = Point::new(Line(-(grid.history_size() as i32)), Column(0));
            let mut end_line = grid.bottommost_line();
            while end_line.0 > 0 {
                if !grid[end_line].is_clear() {
                    break;
                }
                end_line.0 -= 1;
            }
            let end = Point::new(end_line, Column(grid.columns() - 1));
            let mut selection = Selection::new(SelectionType::Lines, start, Side::Left);
            selection.update(end, Side::Right);
            term.selection = Some(selection);
        }
        self.update();
    }

    pub fn viewport_to_point(&self, point: Point<usize>) -> Point {
        let term = self.term.lock();
        viewport_to_point(term.grid().display_offset(), point)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // Ensure shutdown on terminal drop
        if let Err(err) = self.notifier.0.send(Msg::Shutdown) {
            log::warn!("Failed to send shutdown message on dropped terminal: {err}");
        }
    }
}

#[cfg(test)]
mod tests;
