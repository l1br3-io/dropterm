// SPDX-License-Identifier: GPL-3.0-only

//! The on-disk config: the [`DropTermConfig`] model — itself the
//! store's settings section — with the profiles and keybinds
//! sections beside it (one plain-RON file per writer, see
//! [`store`]), its setting enums, and the clamping that guards stale
//! or hand-edited values.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::keybinds::Binding;
use crate::core::profile::Profile;

/// Default surface height, in percent of the output height. `50`
/// (owner ruling, 2026-11-30): half the output leaves Settings room to
/// fit on a 1080p screen. The default reaches a config that never
/// saved only, because every save writes every key.
pub const DEFAULT_HEIGHT_PERCENT: u8 = 50;
/// Inclusive lower bound for `height_percent`.
pub const MIN_HEIGHT_PERCENT: u8 = 10;
/// Inclusive upper bound for `height_percent`.
pub const MAX_HEIGHT_PERCENT: u8 = 100;

/// Default surface width, in percent of the output width.
pub const DEFAULT_WIDTH_PERCENT: u8 = 100;
/// Inclusive lower bound for `width_percent`.
pub const MIN_WIDTH_PERCENT: u8 = 30;
/// Inclusive upper bound for `width_percent`.
pub const MAX_WIDTH_PERCENT: u8 = 100;

/// The rail's width floor - a rail the user cannot shrink into
/// nothing (rail-resize spec). Lives here because the config clamp
/// and the rail model's resize both need it and core must not import
/// shell code; `panels` re-exports it.
pub const MIN_RAIL_WIDTH: u32 = 160;

/// Each edge rail's declared width - the per-edge size memory's
/// birth value (panel-containers PC3, left-rail spec): the width
/// both rails stand at unless a key says otherwise. A settled rail
/// drag writes the key; a restart builds the rail from it.
pub const DEFAULT_RAIL_WIDTH: u32 = 280;

/// The default terminal font, per OS (SPEC macos-parity decision
/// 2): `Menlo` ships with every stock macOS install, `Noto Sans
/// Mono` with the Linux distributions the plan validates against.
/// A user-set `font_name` is honored identically everywhere, and a
/// name the renderer does not hold still falls back through it on
/// either platform.
#[cfg(target_os = "macos")]
pub const DEFAULT_FONT: &str = "Menlo";
// The Windows seat (windows-boot, P30): Consolas, which every
// Windows has (the code's own fallback walk names it).
#[cfg(target_os = "windows")]
pub const DEFAULT_FONT: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub const DEFAULT_FONT: &str = "Noto Sans Mono";

// The summon key's default, per system (windows-hotkey P60, W11 as
// amended): Ctrl+` on Windows; the Mac branch's Alt+Space
// (macos-hotkey decision 2, iTerm2's familiar default) on the Mac
// and elsewhere. Inertness is the registration shell's property,
// not the value's — Linux parses the key and registers nothing.
// The parser's truth table (`core::hotkey`) always accepts each
// arm, and the docs gates sample the literals.
#[cfg(target_os = "windows")]
pub const DEFAULT_HOTKEY: &str = "Ctrl+`";
#[cfg(target_os = "macos")]
pub const DEFAULT_HOTKEY: &str = "Alt+Space";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub const DEFAULT_HOTKEY: &str = "Alt+Space";

/// Which screen edge the drop-down is anchored to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    #[default]
    Top,
    Bottom,
}

impl std::fmt::Display for Edge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Top => write!(f, "top"),
            Self::Bottom => write!(f, "bottom"),
        }
    }
}

/// Horizontal placement of the surface within the output.
///
/// Moot while `width_percent` is 100 (the surface fills the output);
/// meaningful the moment the width is lowered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Which wlr-layer-shell layer the surface is created on.
///
/// `Top` — the default — sits below fullscreen windows but tends to behave
/// better with input methods; `Overlay` sits above them (see the README's
/// known-risks section).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    Overlay,
    #[default]
    Top,
}

/// How the surface asks for keyboard focus.
///
/// `Exclusive` always grabs the keyboard while shown, even over a fullscreen
/// window. `OnDemand` is gentler but may not be focused automatically by
/// every compositor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyboardMode {
    #[default]
    Exclusive,
    OnDemand,
}

/// Whether the app follows the system light/dark mode or pins one.
///
/// `System` — the default — lets the OS setting drive scheme
/// selection, the window background, and chrome. `Dark`/`Light` pin
/// the app to the user's own system palette for that mode,
/// independent of the OS setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
}

/// How the background image fills the pane
/// ([`DropTermConfig::background_image`]). `Cover` — the default —
/// scales to fill and crops the overflow at the pane's clip;
/// `Contain` scales to fit whole and centers, the scheme background
/// showing beside it; `Stretch` fills the pane exactly, ignoring the
/// image's own proportions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundImageMode {
    #[default]
    Cover,
    Contain,
    Stretch,
}

/// Where a plain new tab's working directory comes from (the
/// `new_tab_cwd` Behavior dropdown): `Inherit` — the default — keeps
/// today's exact chain (explicit `--cwd` → the active tab's cwd → the
/// pty's default directory), while `Default` *replaces* the inherited
/// leg with the live-checked `default_cwd` (dead or unset → the pty
/// default). An explicit `--cwd` wins in both modes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewTabCwd {
    #[default]
    Inherit,
    Default,
}

impl std::fmt::Display for NewTabCwd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Inherit => write!(f, "inherit"),
            Self::Default => write!(f, "default"),
        }
    }
}

/// Who shows the suggestions (rich-input spec; the overlay lane from
/// suggest-overlay): `Native` — the default — is the bare shell,
/// every keystroke forwarded to the PTY verbatim and the whole
/// suggest lane dark; `Rich` keeps the shell's own line and paints
/// the ghost and the completion menu over it at a live prompt.
/// Per-profile through
/// [`Profile::input_mode`](crate::core::profile::Profile::input_mode),
/// `None` following the global pick (the `color_scheme` pattern).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputMode {
    #[default]
    Native,
    Rich,
}
/// One custom link rule (link-rules spec): a pattern and an address
/// template, both the user's own words, so a match can become any
/// address, `dropterm://` included. The engine compiles the pattern
/// when the config loads. A rule that does not compile costs one warn
/// line and is skipped, never the config: an invalid rule is data
/// like any other here.
///
/// No `Default`: all three fields empty is a rule that never
/// compiles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRule {
    /// The rule's name, which its warn line carries.
    pub name: String,
    /// The regex the visible text is scanned for.
    pub pattern: String,
    /// The address a match links to: `$0` is the whole match, `$1` to
    /// `$9` its capture groups, `$$` a literal `$`.
    pub template: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Whole-struct serde is the store's settings section (`config.ron`):
// a key the file lacks loads as its default, so the key list stays
// additive across versions — an older file simply lacks the newer
// keys. The three keys owned by the other two sections are skipped
// below and overlaid by `load_from`.
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "config-file schema contract: each bool is its own serialized RON field; regrouping changes the on-disk format"
)]
pub struct DropTermConfig {
    /// Height of the surface as a percentage of the output height.
    pub height_percent: u8,
    /// Width of the surface as a percentage of the output width,
    /// 30-100. 100 (the default) fills the output.
    pub width_percent: u8,
    /// Horizontal placement within the output (moot at full width).
    pub h_align: HAlign,
    /// Screen edge the surface is anchored to.
    pub edge: Edge,
    /// Layer-shell layer the surface is created on.
    pub layer: Layer,
    /// Keyboard interactivity mode requested for the surface. While
    /// `hide_on_focus_loss` is `false` the shown surface always runs
    /// `OnDemand` regardless (the `surface` module's
    /// `shown_keyboard_mode` resolution): cosmic-comp's focus fixup
    /// hands the keyboard back to an exclusive layer surface on every
    /// refresh cycle, so `Exclusive` held by a stay-open surface
    /// would stop any other input from ever keeping focus.
    pub keyboard_mode: KeyboardMode,
    /// Place the drop-down below panels and docks instead of covering them,
    /// by requesting exclusive zone `0` (see the panel-visibility ruling).
    /// Applies on the next show. Defaults to `true`.
    pub respect_panel: bool,
    /// Name of the Wayland output to show on. `None` follows the
    /// compositor's notion of the "active" output (usually the one under
    /// the cursor).
    pub output: Option<String>,
    /// Shell binary to run. `None` falls back to `$SHELL`, then `/bin/sh`.
    /// A PowerShell path integrates, on Windows.
    pub shell: Option<String>,
    /// Extra arguments passed to the shell.
    pub args: Vec<String>,
    /// Font family name.
    pub font_name: String,
    /// Font size in points.
    pub font_size: u16,
    /// Color scheme name used in dark mode.
    pub color_scheme_dark: String,
    /// Color scheme name used in light mode.
    pub color_scheme_light: String,
    /// Background opacity, 0-100.
    pub opacity: u8,
    /// Path to an image painted under the terminal grid. `None` (the
    /// default) is the flat scheme background. Resolved at boot and on
    /// the tick — a dead or undecodable path logs one line and degrades
    /// to the flat background, never an error surface.
    pub background_image: Option<std::path::PathBuf>,
    /// How the image fills the pane when one is set (see
    /// [`BackgroundImageMode`]). Defaults to `Cover`.
    pub background_image_mode: BackgroundImageMode,
    /// How much of the image shows, 0-100 — the readability knob over
    /// an image; the scheme background stays behind it. Defaults to
    /// `100`, and clamps at use (the `opacity` rule): the store is
    /// never rewritten to fix a value.
    pub background_image_opacity: u8,
    /// Number of scrollback lines kept per terminal.
    pub scrollback_lines: u32,
    /// Whether the terminal pane shows its scrollbar (the
    /// terminal-scrollbar spec): an 8 px strip at the pane's right
    /// edge whose thumb tracks the viewport's place in the
    /// scrollback, draggable to move through it, drawn only while
    /// there is scrollback. Defaults to `true`; `false` removes the
    /// strip and the pane's grid takes the width back. Flips apply
    /// live — the grid reflowing to the new width, one resize.
    pub scrollbar_visible: bool,
    /// Hide the terminal when it loses keyboard focus. Defaults to
    /// `false` (owner ruling, 2026-11-30): the terminal stays open when
    /// it loses focus, shares keyboard focus like a normal window
    /// (click away to type elsewhere, click the terminal to take focus
    /// back) instead of holding an exclusive grab, and is put away by
    /// the summon key, the tray, the close button, or `Ctrl+Shift+Q`.
    /// The default reaches a config that never saved only, because
    /// every save writes every key.
    pub hide_on_focus_loss: bool,
    /// The summon hotkey, a `Modifier+…+Key` string parsed by
    /// [`crate::core::hotkey::parse_hotkey`] — `"Alt+Space"` by
    /// default on the Mac and Linux, `` "Ctrl+`" `` on Windows (P60). On
    /// macOS the registration shell binds it as the
    /// native global summon key and live re-registers on an edit;
    /// on Linux the key parses and is documented as inert (the
    /// compositor's external binding stays the summon path). An
    /// unparsable value keeps the last registered chord and the
    /// drawer's field refuses the edit.
    pub hotkey: String,
    /// Run at login (windows-hotkey P58, mac-login): with the switch
    /// on, the login entry runs the binary `--hidden` at sign-in, so
    /// the summon key works after a reboot. On Windows (the Run key)
    /// and macOS (the `LaunchAgents` plist) the General page's Dropdown
    /// section switch drives the entry, and on Windows the setup wizard
    /// asks once too. On Linux the key loads, serializes, and does nothing.
    /// Defaults to `false`.
    pub start_at_login: bool,
    /// Save the session on change and restore it on launch.
    /// Defaults to `true` — always-on persistence. `false` is
    /// symmetric: saves stop and launch restore is skipped, while the
    /// state file itself is left untouched to wait for a re-enable.
    pub session_persistence_enabled: bool,
    /// Animate show/hide with the 150 ms slide. Defaults to `false`
    /// (instant show/hide); `true` opts into the animation. A running
    /// animation is never aborted by the toggle.
    pub slide_animation_enabled: bool,
    /// Post a desktop notification when a bell rings while the
    /// terminal is hidden — one notification per
    /// tab per hide period, delivered over the freedesktop
    /// notification interface. Defaults to `true`; `false` silences
    /// notifications (the tab-bar 🔔 marker is unaffected).
    pub bell_notification_enabled: bool,
    /// Post a desktop notification when a command finishes while the
    /// terminal is hidden (command-notify spec) — one notification per
    /// tab per hide period, carrying the command's duration and its
    /// name when one was sampled. Defaults to `true`; `false` silences
    /// them (the frozen-duration segment and the activity marker are
    /// unaffected).
    pub command_finish_notification_enabled: bool,
    /// The minimum command duration, in seconds, that posts a
    /// finished-command notification (command-notify spec, OQ-1) — a
    /// hidden `ls` never pings. A finish exactly at the threshold
    /// counts (the gate's `>=`, OQ-3). Defaults to 5 s.
    pub command_finish_notification_after_secs: u16,
    /// Whether a new tab lands directly after the active tab (`true`,
    /// the default — `DropTerm`'s shipped behavior, so existing users
    /// keep it) or at the end of the tab list (Guake's default, its
    /// `new-tab-after` false). Applies to the keybind new-tab and the
    /// remote `new-tab`; `duplicate-tab` always lands after the active
    /// tab regardless, and session restore keeps saved order.
    pub new_tab_after_current: bool,
    /// Whether closing a tab whose terminal runs a foreground process
    /// asks first through an in-surface modal (close-confirm spec).
    /// Defaults to `true` — the guardrail ships on for fresh and
    /// pre-existing configs alike (criterion 1); `false` restores
    /// instant, unconfirmed closes. Shell exits never confirm
    /// regardless of this key (`TermEvent::Exit` closes are never
    /// gated), and the decision reads this key at request time, so a
    /// mid-session flip applies to the very next close.
    pub close_confirmation_enabled: bool,
    /// Whether the tab strip shows its hide button (close-button
    /// spec, R3 and R4, 2026-11-30): the arrow left of the gear whose
    /// press puts the terminal away, the `Ctrl+Shift+Q` action.
    /// Defaults to `true`, so a fresh install carries the one door
    /// that needs no chord; `false` (the Tabs page's "Show the hide
    /// button" switch) removes the button on the next frame. Like the
    /// gear, it renders only while the strip lays its corner buttons.
    pub hide_button_enabled: bool,
    /// Whether the app follows the system light/dark mode or pins
    /// one. Defaults to `System`: no override is ever issued and
    /// system flips keep driving the app.
    pub theme_preference: ThemePreference,
    /// Named spawn presets (the `profile` module). Defaults to
    /// empty — managed on the settings drawer's Profiles page.
    /// Persisted in the profiles section ([`ProfilesSection`]), not
    /// the settings section.
    #[serde(skip)]
    pub profiles: Vec<Profile>,
    /// Name of the profile plain new tabs launch. `None` (the
    /// default) keeps the configured shell; a name the `profiles`
    /// list no longer carries also resolves to the plain shell —
    /// loading never rewrites the config to drop it. Persisted in
    /// the profiles section ([`ProfilesSection`]).
    #[serde(skip)]
    pub default_profile: Option<String>,
    /// Where a plain new tab's working directory comes from (see
    /// [`NewTabCwd`]). Defaults to `Inherit` — today's chain
    /// byte-identical. Applies only to the no-`default_profile`
    /// plain spawns: a set, existing default profile still owns the
    /// cwd outright.
    pub new_tab_cwd: NewTabCwd,
    /// The directory [`NewTabCwd::Default`] opens plain new tabs in.
    /// `None` (the default) leaves the pty's default directory. The
    /// path is live-checked at spawn — a dead value warns once and
    /// degrades to the pty default, never an error surface, and the
    /// store is never rewritten to drop it.
    pub default_cwd: Option<std::path::PathBuf>,
    /// Custom key bindings, one per action, keyed by the stable action
    /// id (`keybinds::action_id` — the id set is this field's
    /// vocabulary, the field name its spelling; both are file-format
    /// contract, pinned by test). A binding replaces *all* of that
    /// action's default chords; an empty key clears the action (no
    /// chord fires it) until the entry is removed, which reverts to
    /// the defaults. Absent (the default) means all defaults. Entries
    /// with stale ids skip with a warn, never fatal
    /// (`keybinds::effective_key_binds`). Persisted in the keybinds
    /// section ([`KeybindsSection`]), not the settings section.
    #[serde(skip)]
    pub custom_key_binds: BTreeMap<String, Binding>,
    /// Whether the right edge rail stands (panel-containers PC3): a
    /// host-owned panel container at the drawer's right edge, the
    /// seam `panel-slot` docks plugin views into. Defaults to
    /// `false` — dormant until a tenant exists; with the gate off,
    /// nothing in the composition changes (the byte-identical pin),
    /// with it on, an empty rail stands beside the column. The
    /// rail's width is the shared per-edge size memory (the model's
    /// own default; nothing resizes it until a tenant needs to).
    /// A write from the Settings window lands on the running config
    /// at once and the rail stands or leaves on the next frame; a
    /// hand edit applies on the config echo's next view pass.
    pub panel_rail_enabled: bool,
    /// The right rail's section list (rail-sections spec): `None`
    /// (the default) shows every standing section, the panel views in
    /// registration order and then the output channels in creation
    /// order; `Some(list)` shows exactly the listed sections that
    /// stand, in list order, with the two kinds interleaved as
    /// listed. Omission is the toggle: an unlisted section hides on
    /// the paint side and keeps its seat and its content. A view is
    /// named by its view id and a channel by `plugin-id/name`. A
    /// listed id nothing stands behind, and a standing section the
    /// list leaves out, each cost at most one quiet log line. A write
    /// from the Settings window lands on the running config at once; a
    /// hand edit applies on the config echo. `panel_rail_enabled`
    /// stands above it.
    pub panel_rail_sections: Option<Vec<String>>,
    /// Whether the left edge rail stands (left-rail spec): a second
    /// host-owned panel container at the drawer's left edge, for the
    /// plugin views an author seats with `container = 'left-rail'`.
    /// The author's container word decides the rail; the user decides
    /// whether it stands. Defaults to `false` - with the gate off,
    /// nothing in the composition changes whatever
    /// `left_rail_sections` says; with it on, the rail stands left of
    /// the drawer's column, beside the right rail or alone. Output
    /// channels stay on the right rail. A write from the Settings
    /// window lands on the running config at once and the rail stands
    /// or leaves on the next frame; a hand edit applies on the config
    /// echo's next view pass.
    pub left_rail_enabled: bool,
    /// The left rail's section list (left-rail spec), the right
    /// rail's `panel_rail_sections` semantics one rail over: `None`
    /// (the default) shows every standing left-seated view in
    /// registration order; `Some(list)` shows exactly the listed
    /// views that stand, in list order. A view is named by its view id
    /// alone, since no channel stands on the left rail. Omission is
    /// the toggle: an unlisted view hides on the paint side and keeps
    /// its seat and its content. A listed id nothing stands behind,
    /// and a standing view the list leaves out, each cost at most one
    /// quiet log line. A write from the Settings window lands on the
    /// running config at once; a hand edit applies on the config echo.
    /// `left_rail_enabled` stands above it.
    pub left_rail_sections: Option<Vec<String>>,
    /// The right rail's width in pixels (rail-resize spec): the
    /// per-edge size memory's persisted half. A settled drag on the
    /// rail's inner strip writes it automatically when the width
    /// changed; a restart builds the rail from this key. Floor-clamped
    /// at load - no ceiling lives here, because the ceiling is the
    /// window's room, a render-time fact the drag's target math owns.
    /// A write lands on the running config at once (the rail keys'
    /// echo exception); a hand edit applies on the config echo's next
    /// view pass.
    pub panel_rail_width_px: u32,
    /// The left rail's width in pixels (rail-resize spec), the
    /// right rail's `panel_rail_width_px` semantics one rail over.
    pub left_rail_width_px: u32,
    /// The terminal context menu's plugin rows (context-menu-rows
    /// spec): `None` (the default) shows every row a plugin's manifest
    /// declares whose `when` holds at the open, plugin by plugin in
    /// directory order and each plugin's rows as declared;
    /// `Some(list)` shows exactly the listed rows that stand, in list
    /// order. A row is addressed as `plugin-id/command-id`. An address
    /// nothing declares costs one quiet log line; a row whose `when`
    /// does not hold at an open is simply absent. A hand edit applies
    /// on the config echo. No script writes it: the list is the
    /// user's.
    pub context_menu_rows: Option<Vec<String>>,
    /// The user's own link rules (link-rules spec), in config order.
    /// Each is a pattern and an address template; a match of the
    /// pattern becomes a link to the filled template, beside the
    /// built-in web-address scan, which no rule removes. Defaults to
    /// empty, so no rule stands until one is written. The engine
    /// compiles the rules when the config loads: one that does not
    /// compile costs one warn line and is skipped, and the rest
    /// stand. A hand edit applies on the config echo. No script
    /// writes the list: the rules are the user's.
    pub link_rules: Vec<LinkRule>,
    /// Who shows the suggestions (rich-input spec): `Native` — the
    /// default, the no-regression ruling (no v1 yet) — forwards
    /// every keystroke to the PTY verbatim with the whole suggest
    /// lane dark; `Rich` keeps the shell's line and paints the ghost
    /// and the completion menu over it at a live prompt (an unsure
    /// prompt stands the overlays aside, and every key is the
    /// shell's). Per-profile through
    /// [`Profile::input_mode`](crate::core::profile::Profile::input_mode),
    /// `None` following this global. Flips apply live on the config
    /// echo.
    pub input_mode: InputMode,
    /// Whether ghost text computes (rich-input spec): the dim
    /// rest-of-command after the cursor on the shell's line, Right
    /// accepting it whole, Alt+Right one word, and Escape darkening
    /// it until the line changes — the old
    /// `autosuggestions_enabled` role under its decoupled name.
    /// Defaults to `true` (the fish/Warp default-on precedent);
    /// `false` darkens the ghost alone. Flips apply live.
    pub input_ghost: bool,
    /// Whether the completion menu computes (rich-input spec): the
    /// candidate list over the owned line, opened by `Ctrl+Space`,
    /// left standing by a Tab that types letters, and — per
    /// `input_auto_popup` — as you type — the old
    /// `autosuggestions_menu_enabled` role. Defaults to `true`;
    /// `false` removes the menu surface exactly, the ghost untouched.
    /// Flips apply live: a showing menu closes the moment the switch
    /// lands.
    pub input_menu: bool,
    /// Whether the menu also opens as you type (rich-input spec, the
    /// parity gates: single row, two-char floor, line-end cursor) —
    /// the old `autosuggestions_menu_auto` role. Defaults to `true`
    /// — the suggest-parity OQ-4 ruling carried over (the record
    /// keeps our default, rejecting Warp's
    /// `completions_open_while_typing: false`); `false` leaves the
    /// list to Tab and the chord. Flips apply live.
    pub input_auto_popup: bool,
    /// Whether menu rows carry the corpus descriptions (rich-input
    /// spec). Defaults to `true`; `false` hides the description
    /// column. Flips apply live.
    pub input_descriptions: bool,
    /// Whether menu rows carry their type badges — cmd/flag/folder/
    /// file/hist/env/sub (rich-input spec). Defaults to `true`; `false`
    /// hides the badges. Flips apply live.
    pub input_badges: bool,
    /// Whether menu rows carry their icons (rich-input spec).
    /// Defaults to `true`; `false` hides the icons. Flips apply
    /// live.
    pub input_icons: bool,
    /// Whether the argument hint line renders above the menu
    /// (rich-input spec). Defaults to `true`; `false` hides the hint.
    /// Flips apply live.
    pub input_argument_hint: bool,
    /// The menu's density switch (rich-input spec): `false` (the
    /// default) renders comfortable rows, `true` compact — the
    /// approved mock's two densities. Flips apply live.
    pub input_compact_rows: bool,
    /// Whether the path provider joins the autosuggest merge
    /// (path-suggest spec): filesystem completion of the typed
    /// token's final component — first sorted match in the parent's
    /// listing, directories suffixed `/`, backslash-escaped where the
    /// shell needs it, silent over ssh and on any entry that cannot
    /// be safely written. Local-machine knowledge only; history
    /// suggestions are unaffected. Defaults to `true`; `false`
    /// restores history-only behavior exactly. Flips apply live on
    /// the next typed prefix.
    pub autosuggestions_paths_enabled: bool,
    /// Whether the command-name provider joins the autosuggest merge
    /// (command-catalog spec): the command word at the command
    /// position completes from the executables on the tab's
    /// spawn-time `$PATH` — shortest match wins, ties alphabetical,
    /// the match must extend the word — so a fresh tab with an empty
    /// history ring still finishes `gi` → `git`, and after one real
    /// run history takes over invisibly. A snapshot taken at spawn,
    /// never rescanned; local-machine knowledge, silent over ssh;
    /// history suggestions are unaffected. Defaults to `true`;
    /// `false` restores history-only behavior exactly. Flips apply
    /// live at the next typed prefix.
    pub autosuggestions_commands_enabled: bool,
    /// Whether history commits remember their working directory and
    /// persist DropTerm-side (suggest-depth spec, OQ-1/OQ-2): with
    /// the key on, an Enter-committed command records the shell's
    /// cwd beside it, merges into the app-global `history.ron` under
    /// the XDG state seat (capped and deduped like the ring), and
    /// seeds back at boot before the shell's own history file — so
    /// suggestions from history can rank by where you are (the
    /// context-first ranking rides its own task). Defaults to `true`
    /// (OQ-1); `false` restores the recency-only ring exactly: no
    /// cwd capture, and an off run never touches the store file (a
    /// corrupt one waits untouched for the key to come back). Flips
    /// apply live at the next commit.
    pub autosuggestions_history_context: bool,
    /// The idle-delay display gate for autosuggestions (suggest-delay
    /// spec): a qualifying suggestion is withheld until the typed
    /// segment has been stable this many milliseconds — the
    /// twice-proven ghost-text knob (VS Code's `minShowDelay`,
    /// ble.sh's `complete_auto_delay`), fish parity at `0` (the
    /// default, today's behavior bit-for-bit: the ghost appears on
    /// the same update the candidate computes). Any keystroke
    /// restarts the wait and dismisses a showing ghost instantly;
    /// Right/Alt+Right are unchanged the moment the ghost shows. The
    /// knob changes *when* a suggestion is seen, never *which*
    /// suggestion wins. Applies live; 200–300 ms suits the churn
    /// complaint.
    pub autosuggestions_delay_ms: u16,
    /// The user-declared alias map (suggest-aliases spec): alias →
    /// expansion (`gc = "git checkout"`), re-targeting the specs
    /// and catalog providers at the expansion's words — a mapped
    /// alias ghosts what its expansion ghosts (`gc --dr` ghosts
    /// git's `--dry-run`). Authoritative for exactly what the user
    /// declares; nothing is guessed past it, no shell rc file is
    /// ever read or parsed, and nothing runs in the session — the
    /// expansion is completion-time knowledge, never input: an
    /// accept still writes only the suggestion's suffix. Chains
    /// resolve recursively (depth cap 3, cycle-safe); history
    /// outranks the map always; silent on a tab spawned as ssh.
    /// Config-file first (the map is author-sized, not
    /// toggle-sized); defaults to empty — no alias re-targets, today
    /// byte-for-bit. Applies live at the next typed prefix.
    pub autosuggestions_aliases: HashMap<String, String>,
    /// The installed extended completions tier (suggest-embed spec,
    /// the 2026-11-07 generous-default amendment): the packaged
    /// `completions-extended.toml` — every corpus command beyond the
    /// embedded floor's core tranche, seated in the XDG data dirs —
    /// adds beside the floor while the key is on. Defaults to `true`
    /// (the file ships inside the package, so generosity costs no
    /// download and no network; the toggle is the kill switch, not
    /// the opt-in); `false` answers the embedded floor and the
    /// user's `completions.toml` alone. An absent, unreadable, or
    /// invalid file answers the floor whatever the key says.
    /// Flips apply live on the config echo.
    pub autosuggestions_completions_extended: bool,
    /// Whether inline images render (iterm-images spec): OSC 1337
    /// sequences — iTerm2's `imgcat` both forms, `wezterm imgcat`,
    /// forced-mode `chafa`/`timg`/`viu` — decode in place and ride
    /// the grid like text, scrolling and reflowing with it. Defaults
    /// to `true` (kitty and Ghostty ship images on); `false` makes
    /// the whole pipeline inert: the fork's arm stays parsed but
    /// nothing ever decodes or places. Sixel stays deferred — DA1
    /// answers honestly without `;4` — and `inline=0` sequences
    /// render nothing either way. Flips apply live on the config
    /// echo.
    pub images_enabled: bool,
    /// The wizard's summon page's settled flag (onboarding-wizard
    /// spec, R9, 2026-11-29): set when the page is answered, by its
    /// own button or by Skip. The binding itself lives in the
    /// system's shortcut config — this key owns only the question.
    /// Defaults to `false`: the wizard opens at cold startup while
    /// the page is owed, and a bound key satisfies the page without
    /// writing this flag.
    pub onboarding_dismissed: bool,
    /// Whether the setup wizard's GNOME extension page is settled
    /// (onboarding-extension R4). Either of the page's two answers —
    /// **Turn on** or **Skip** — sets it, so the page is asked once
    /// per identity and never again at a cold start. It owns only the
    /// question: whether the extension is on is the Shell's to say.
    /// Defaults to `false`.
    pub gnome_extension_asked: bool,
    /// The setup wizard's suggestions page, settled
    /// (onboarding-autocomplete R6, 2026-11-29): either of the page's
    /// two answers — **Turn on suggestions** or **Skip** — sets it, so
    /// the page is asked once and never again at a cold start. It owns
    /// only the question: whether the suggestions show is
    /// `input_mode`'s to say, whose default stays `native`. Defaults
    /// to `false`.
    pub onboarding_autocomplete_settled: bool,
    /// The setup wizard's Start with Windows page, settled
    /// (windows-hotkey P58): the page's answer — switch on or
    /// **Skip** — sets it, so the page is asked once and never
    /// again at a cold start. It owns only the question: whether
    /// the entry stands is `start_at_login`'s to say. Defaults to
    /// `false`.
    pub onboarding_start_at_login_settled: bool,
    /// The setup wizard's plugins page, settled
    /// (onboarding-plugins R5, 2026-12-01): the footer's forward
    /// button, **Skip** or **Next**, sets it, so the page is asked
    /// once and never again at a cold start. It owns only the
    /// question: plugins themselves need no switch. Defaults to
    /// `false`.
    pub onboarding_plugins_settled: bool,
    /// The shell-integration kill switch (shell-integration spec):
    /// with it on — the default — every spawned bash/zsh/fish, and a
    /// PowerShell path on Windows, is injected with `DropTerm`'s own
    /// emitters (argv/env only, never an
    /// rc file edited), so prompt marks, exit codes, and cwd reports
    /// arrive with no user configuration and the rich-input prompt
    /// truth reads the shell's own marks. `false` skips the whole
    /// path — no materialization, no argv/env change — and today's
    /// passive behavior stands byte-identical. Read once per spawn:
    /// a flip governs the shells spawned after it.
    pub shell_integration: bool,
    /// The namespaces other programs may send in a `dropterm://` link
    /// (scheme-registration spec): the allow-list at the outside door,
    /// read when a link arrives from another program, never at a click.
    /// Empty by default, so nothing from outside runs until a name is
    /// listed; listing `dropterm` lets palette actions through from
    /// outside, `quit` and the close sweeps included. An entry that is
    /// not a lowercase slug (letters, digits, hyphens, the grammar's
    /// namespace rule) costs one `dropterm:` line at load and is
    /// dropped. A hand edit applies on the config echo. No script
    /// writes the list: it is the user's.
    pub outside_link_namespaces: Vec<String>,
}

impl Default for DropTermConfig {
    fn default() -> Self {
        Self {
            height_percent: DEFAULT_HEIGHT_PERCENT,
            width_percent: DEFAULT_WIDTH_PERCENT,
            h_align: HAlign::default(),
            edge: Edge::default(),
            layer: Layer::default(),
            keyboard_mode: KeyboardMode::default(),
            respect_panel: true,
            output: None,
            shell: None,
            args: Vec::new(),
            font_name: DEFAULT_FONT.to_string(),
            font_size: 14,
            color_scheme_dark: crate::core::theme_source::GITHUB_THEME_DARK.to_string(),
            color_scheme_light: crate::core::theme_source::GITHUB_THEME_LIGHT.to_string(),
            opacity: 100,
            background_image: None,
            background_image_mode: BackgroundImageMode::default(),
            background_image_opacity: 100,
            scrollback_lines: 10_000,
            scrollbar_visible: true,
            hide_on_focus_loss: false,
            hotkey: DEFAULT_HOTKEY.to_string(),
            start_at_login: false,
            session_persistence_enabled: true,
            slide_animation_enabled: false,
            bell_notification_enabled: true,
            command_finish_notification_enabled: true,
            command_finish_notification_after_secs: 5,
            new_tab_after_current: true,
            close_confirmation_enabled: true,
            hide_button_enabled: true,
            theme_preference: ThemePreference::default(),
            profiles: Vec::new(),
            default_profile: None,
            new_tab_cwd: NewTabCwd::default(),
            default_cwd: None,
            custom_key_binds: BTreeMap::new(),
            panel_rail_enabled: false,
            panel_rail_sections: None,
            panel_rail_width_px: DEFAULT_RAIL_WIDTH,
            left_rail_enabled: false,
            left_rail_sections: None,
            left_rail_width_px: DEFAULT_RAIL_WIDTH,
            context_menu_rows: None,
            link_rules: Vec::new(),
            input_mode: InputMode::default(),
            input_ghost: true,
            input_menu: true,
            input_auto_popup: true,
            input_descriptions: true,
            input_badges: true,
            input_icons: true,
            input_argument_hint: true,
            input_compact_rows: false,
            autosuggestions_paths_enabled: true,
            autosuggestions_commands_enabled: true,
            autosuggestions_history_context: true,
            autosuggestions_delay_ms: 0,
            autosuggestions_aliases: HashMap::new(),
            autosuggestions_completions_extended: true,
            images_enabled: true,
            onboarding_dismissed: false,
            gnome_extension_asked: false,
            onboarding_autocomplete_settled: false,
            onboarding_start_at_login_settled: false,
            onboarding_plugins_settled: false,
            shell_integration: true,
            outside_link_namespaces: Vec::new(),
        }
    }
}

impl DropTermConfig {
    /// Clamp fields that come from a config file (which may hold stale or
    /// hand-edited values) into their valid ranges.
    #[must_use]
    pub fn clamped(mut self) -> Self {
        self.height_percent = self
            .height_percent
            .clamp(MIN_HEIGHT_PERCENT, MAX_HEIGHT_PERCENT);
        self.width_percent = self
            .width_percent
            .clamp(MIN_WIDTH_PERCENT, MAX_WIDTH_PERCENT);
        // The rails' widths floor only (rail-resize spec): the
        // ceiling is the window's room, a render-time fact the drag's
        // target math owns, so a huge stored value rides the file
        // whole and the painter clamps at draw.
        self.panel_rail_width_px = self.panel_rail_width_px.max(MIN_RAIL_WIDTH);
        self.left_rail_width_px = self.left_rail_width_px.max(MIN_RAIL_WIDTH);
        self.opacity = self.opacity.min(100);
        self
    }

    /// Resolve the shell to run: the configured shell, else `$SHELL`,
    /// else `/bin/sh` — each leg kept only if its program can exec
    /// today, so a stale or hand-edited value degrades down the chain
    /// instead of arming every spawn to fail. A configured value
    /// naming WSL stays whole under the same guard's WSL leg
    /// (windows-wsl): [`wsl_value_kept`] holds it when the loader
    /// word runs. The skip itself is silent: resolution feeds
    /// placeholder text as well as spawns, and the spawn-side
    /// degradation carries the warning. On Windows the chain is the
    /// configured shell, else the first of `pwsh.exe` and
    /// `powershell.exe` on `PATH`, else the literal (windows-boot,
    /// P46).
    pub fn resolved_shell(&self) -> String {
        #[cfg(not(target_os = "windows"))]
        {
            self.shell
                .clone()
                .filter(|s| {
                    program_is_runnable(s) || wsl_value_kept(s, program_is_runnable).is_some()
                })
                .or_else(|| {
                    std::env::var("SHELL")
                        .ok()
                        .filter(|s| program_is_runnable(s))
                })
                .unwrap_or_else(|| "/bin/sh".to_string())
        }
        #[cfg(target_os = "windows")]
        {
            windows_shell_chain(
                self.shell.as_deref().unwrap_or(""),
                &["pwsh.exe", "powershell.exe"],
                program_is_runnable,
            )
        }
    }

    /// Loads the whole config from the three section files under
    /// `dir`: the settings keys from `config.ron`, the profile keys
    /// from `profiles.ron`, the binding map from `keybinds.ron`. A
    /// missing section file is that section's silent first run and
    /// an unreadable one is quarantined to a `.bak` sibling
    /// ([`store::load`]) — either way the section's defaults apply
    /// and the other two sections are unaffected. Clamping is the
    /// caller's step.
    pub fn load_from(dir: &Path) -> Self {
        Self::composed(
            store::load(&dir.join(store::SETTINGS_FILE)).unwrap_or_default(),
            store::load(&dir.join(store::PROFILES_FILE)).unwrap_or_default(),
            store::load(&dir.join(store::KEYBINDS_FILE)).unwrap_or_default(),
        )
    }

    /// The live-reload twin of [`Self::load_from`], for a store
    /// being edited while the app runs: each section that parses
    /// right now replaces `last`'s, and a section that is missing or
    /// unreadable at this instant — an editor mid-write, a
    /// delete-then-recreate save — keeps `last`'s values and is left
    /// untouched on disk ([`store::peek`]). Nothing is quarantined
    /// and nothing flashes to defaults; a deleted section resets at
    /// the next start. Clamping is the caller's step.
    pub fn reload_from(dir: &Path, last: &Self) -> Self {
        Self::composed(
            store::peek(&dir.join(store::SETTINGS_FILE)).unwrap_or_else(|| last.clone()),
            store::peek(&dir.join(store::PROFILES_FILE)).unwrap_or_else(|| last.profiles_section()),
            store::peek(&dir.join(store::KEYBINDS_FILE)).unwrap_or_else(|| last.keybinds_section()),
        )
    }

    /// One config out of its three sections: the settings section's
    /// own keys with the other two sections' overlaid. The outside
    /// namespaces are filtered here, where a load and a reload both
    /// pass, so the list is slugs or nothing on either road.
    fn composed(settings: Self, profiles: ProfilesSection, keybinds: KeybindsSection) -> Self {
        let outside_link_namespaces = settings
            .outside_link_namespaces
            .into_iter()
            .filter(|entry| {
                // Printed, the app's lines' shape: the app installs no
                // `log` logger, and a logged line would be dropped.
                let slug = crate::core::links::is_slug(entry);
                if !slug {
                    println!(
                        "dropterm: outside_link_namespaces entry '{entry}' is dropped: a namespace is a lowercase name of letters, digits and hyphens"
                    );
                }
                slug
            })
            .collect();
        Self {
            profiles: profiles.profiles,
            default_profile: profiles.default_profile,
            custom_key_binds: keybinds.custom_key_binds,
            outside_link_namespaces,
            ..settings
        }
    }

    /// This config's profiles section — what a profile write
    /// serializes into `profiles.ron`.
    pub fn profiles_section(&self) -> ProfilesSection {
        ProfilesSection {
            profiles: self.profiles.clone(),
            default_profile: self.default_profile.clone(),
        }
    }

    /// This config's keybinds section — what a binding write
    /// serializes into `keybinds.ron`.
    pub fn keybinds_section(&self) -> KeybindsSection {
        KeybindsSection {
            custom_key_binds: self.custom_key_binds.clone(),
        }
    }
}

/// The WSL keep-whole rule's pure core (windows-wsl), every input
/// explicit so the rules are table-testable (`windows_shell_chain`'s
/// shape): a configured value kept whole when `wsl::split` accepts it
/// and `runnable` holds its program word, else `None` — the chain's
/// business.
fn wsl_value_kept(value: &str, runnable: impl Fn(&str) -> bool) -> Option<String> {
    let (program, _) = crate::core::wsl::split(value)?;
    runnable(&program).then(|| value.to_owned())
}

/// The store's profiles section (`profiles.ron`, the profile
/// writer's file): the two profile keys under their unchanged names,
/// documented on [`DropTermConfig`]'s same-named fields. A key the
/// file lacks loads as its default; the derived `Default` is the
/// config's own (no profiles, no default profile).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfilesSection {
    /// See [`DropTermConfig::profiles`].
    pub profiles: Vec<Profile>,
    /// See [`DropTermConfig::default_profile`].
    pub default_profile: Option<String>,
}

/// The store's keybinds section (`keybinds.ron`, the keybinds
/// writer's file): the one binding-map key under its unchanged name.
/// A missing key loads as the empty map — all defaults, the config's
/// own default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeybindsSection {
    /// See [`DropTermConfig::custom_key_binds`].
    pub custom_key_binds: BTreeMap<String, Binding>,
}

/// Whether a command program could exec right now: a slash-bearing
/// path is checked directly, a bare name is searched on `PATH`, and
/// either way the file must carry an execute bit (on Windows, an
/// extension the shell runs). Best-effort by
/// design — it lets config- and spawn-resolved programs degrade
/// before they reach a pty whose failure would kill the whole tab,
/// not predict every exec failure (races and permission oddities
/// still land in `Terminal::new`'s error log).
pub fn program_is_runnable(program: &str) -> bool {
    #[cfg(not(windows))]
    let extensions: Vec<&str> = Vec::new();
    // Windows has no execute bit (windows-build, W8): a program is
    // runnable there when its extension is one the shell runs. The
    // list is `PATHEXT`'s; unset, it answers `.exe` alone.
    #[cfg(windows)]
    let pathext = std::env::var("PATHEXT").ok();
    #[cfg(windows)]
    let extensions: Vec<&str> = pathext.as_deref().map_or_else(
        || vec![".exe"],
        |listed| {
            listed
                .split(';')
                .filter(|listed| !listed.is_empty())
                .collect()
        },
    );
    program_is_runnable_with(program, std::env::var_os("PATH").as_deref(), &extensions)
}

/// The decision core of [`program_is_runnable`], every input explicit
/// so the rules are table-testable (the `store_dir_with` shape): a
/// program spelled as a path is checked as the path it is and never
/// walked; a bare name is looked for under each directory of `path`,
/// as itself and with each of `extensions` appended. A missing
/// directory contributes nothing.
pub(crate) fn program_is_runnable_with(
    program: &str,
    path: Option<&std::ffi::OsStr>,
    extensions: &[&str],
) -> bool {
    let runnable_file = |path: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            path.is_file()
                && std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
        }
        // Windows has no execute bit (windows-build, W8): a program is
        // runnable when the file is there and its extension is one the
        // shell runs (the `PATHEXT` list, `.exe` by default), spelled
        // either case.
        #[cfg(not(unix))]
        {
            path.is_file()
                && path
                    .extension()
                    .and_then(std::ffi::OsStr::to_str)
                    .is_some_and(|ext| {
                        extensions.iter().any(|listed| {
                            listed
                                .strip_prefix('.')
                                .is_some_and(|stem| stem.eq_ignore_ascii_case(ext))
                        })
                    })
        }
    };
    #[cfg(not(windows))]
    let spells_a_path = program.contains('/');
    // `\` is a separator on Windows too (windows-build, W8), so a
    // backslash-spelled program is a path there. On Unix it stays an
    // ordinary letter, and the name is walked like any bare name.
    #[cfg(windows)]
    let spells_a_path = program.contains('/') || program.contains('\\');
    if spells_a_path {
        runnable_file(Path::new(program))
    } else {
        path.is_some_and(|paths| {
            std::env::split_paths(paths).any(|dir| {
                runnable_file(&dir.join(program))
                    || extensions
                        .iter()
                        .any(|listed| runnable_file(&dir.join(format!("{program}{listed}"))))
            })
        })
    }
}

/// The Windows chain's pure core (windows-boot, P46), every input
/// explicit so the rules are table-testable: the configured shell
/// when `runnable` holds it — or when it names WSL and `runnable`
/// holds its loader word (windows-wsl) — else the first of
/// `candidates` it holds, else the literal `powershell.exe` — the
/// carried PTY's own Windows default — so the chain always names a
/// shell.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "only the Windows arm calls it; its pin runs everywhere"
    )
)]
fn windows_shell_chain(
    configured: &str,
    candidates: &[&str],
    runnable: impl Fn(&str) -> bool,
) -> String {
    if runnable(configured) || wsl_value_kept(configured, &runnable).is_some() {
        return configured.to_string();
    }
    if let Some(found) = candidates.iter().find(|candidate| runnable(candidate)) {
        return (*found).to_string();
    }
    "powershell.exe".to_string()
}

pub mod store;

#[cfg(test)]
mod tests;
