// SPDX-License-Identifier: GPL-3.0-only

//! The app shell (gpui-scaffold Task 1, grown by gpui-surface): the
//! surface lifecycle's app-side glue — the decision layer
//! ([`dropterm::core::surface_lifecycle::SurfaceMachine`]) runs
//! unchanged from core, and this shell drives it with the dbus
//! verbs, feeds it the measuring window's granted bounds, and applies
//! the [`GpuiExecutor`](crate::executor::GpuiExecutor)'s actions
//! against live windows.
//!
//! The coexistence seam stays the scaffold's: the dbus drainer
//! forwards verbs into a queue this shell drains on its 100 ms tick
//! (the drainer cannot touch this context), and the shell publishes
//! its machine phase for the drainer's served-state mirror.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, App, Bounds, Context, Entity, Pixels, Window, div, prelude::*, px,
};

use dropterm::core::config::DropTermConfig;
use dropterm::core::config::Edge;
#[cfg(target_os = "linux")]
use dropterm::core::config::InputMode;
use dropterm::core::dbus_state::{Placement, SurfacePhase};
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use dropterm::core::intent::{ExclusiveZone, KeyboardHold, SurfaceExecutor};
use dropterm::core::lua_host::{PanelSeat, TabScopes};
use dropterm::core::profile::{
    PluginScope, Profile, effective_bell_notification, effective_close_confirmation,
    effective_font_name, effective_opacity, find, plugin_scope,
};
use dropterm::core::shell_extension;
use dropterm::core::slide::{self, SLIDE_DURATION_MS};
use dropterm::core::spawn;
use dropterm::core::status::{self, StatusInputs};
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use dropterm::core::surface_lifecycle::shown_keyboard_mode;
use dropterm::core::surface_lifecycle::{SurfaceInputs, SurfaceMachine, SurfaceState};
use dropterm::core::tabs::{TabId, TabVerb};
use dropterm::core::transport::Verdict;
use gpui::Focusable as _;
use gpui_component::ActiveTheme as _;
use gpui_component::Root as KitRoot;
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::ContextMenuExt as _;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use notify::Watcher as _;

use crate::band::{BandMenuPick, BandView, ChipClick, ChipKey, ChipSeat, ChipVm};
use crate::cli;
// The shell's executor and action list, cfg-picked per backend
// (macos-surface ms-2's seam): the layer-shell translation on
// Linux, the PopUp translation on mac — one name each
// (`ShellExecutor`, `Action`) so the field, the pump, and the
// queues below stay shared; only the executor's construction and
// the apply split by target.
#[cfg(target_os = "macos")]
use crate::executor::popup::{Action, PopUpExecutor as ShellExecutor};
#[cfg(target_os = "windows")]
use crate::executor::popup::{Action, PopUpExecutor as ShellExecutor};
#[cfg(target_os = "linux")]
use crate::executor::{Action, GpuiExecutor as ShellExecutor};
use crate::panels::{
    BandSet, FieldKey, FieldPlan, FloatingPanels, LaidItem, LaidRow, OutputChannels, OutputSection,
    OverlayPanel, PanelBounds, PanelContainer, PanelFields, PanelMember, PanelRail, PanelRegistry,
    PanelSectionVm, PanelSize, RailDrag, RailEdge, RailOrder, RailSectionNotices, RailSectionRef,
    RailSettingRow, Summon, floating_members, order_rail_sections, plan_rail_section_move,
    plan_rail_section_toggle, rail_drag_move, rail_drag_settle, rail_drag_trailing,
    rail_setting_rows, resolve_summon,
};
use crate::tab_bar;
use crate::terminal::view::{self, TerminalPane};

// The close-confirm modal's keyboard (gpui-tabs Task 2, re-claimed
// 2026-11-30): every verb key is a binding in the modal's own
// `close-confirm` context — deeper than the Kit Root's `Root`
// context, whose `tab`/`shift-tab` focus-traversal bindings would
// otherwise take the press before any key-down listener runs
// (bindings dispatch first; the terminal pane's own Tab claim rides
// the same rule). Escape dismisses; every other key matches no
// binding on the modal's path — no binds fire, nothing types.
gpui::actions!(
    dropterm_gpui,
    [
        DismissCloseConfirm,
        CloseConfirmNextVerb,
        CloseConfirmPrevVerb,
        CloseConfirmPressVerb,
        DismissSettings,
        DismissPalette,
        DismissDialog,
        KeepKeyboard,
        PanelFieldTab,
        PanelFieldBackTab,
        LeavePanelField
    ]
);

/// The rail field's Tab, Shift-Tab, and Escape claims (panel-controls
/// spec), registered once beside the Kit init: the dialog's
/// `bind_dialog_keys` shape. The Kit window root binds Tab to its
/// focus traversal, and the Kit's field propagates Tab, Shift-Tab, and
/// Escape, so a field's own frame claims them, deeper than every
/// ancestor, and handles each without propagating there.
pub(crate) fn bind_panel_input_keys(cx: &mut gpui::App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", PanelFieldTab, Some("panel-input")),
        gpui::KeyBinding::new("shift-tab", PanelFieldBackTab, Some("panel-input")),
        gpui::KeyBinding::new("escape", LeavePanelField, Some("panel-input")),
    ]);
}

/// The modal callback shape: the dismissal paths hand the shell both
/// halves the strip's callbacks get.
type ModalFn = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// The confirm modal's verb count — the row's shape and the keyboard
/// cycle's bound move together (0 cancel, 1 proceed).
const CLOSE_CONFIRM_VERBS: usize = 2;

/// The evidence walks' deterministic exit (a scaffold affordance, not
/// a feature): `DROPTERM_EXIT_AFTER_MS`, read once at boot. Unset —
/// and every non-positive or unparsable value — means a real app's
/// lifetime (run until the session ends); a positive value quits
/// through the event loop, so "maps and exits clean" is a logged,
/// replayable row on the rig and the VM.
pub(crate) fn exit_after_from_env(raw: Option<&str>) -> Option<Duration> {
    let ms: u64 = raw?.trim().parse().ok()?;
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// Window mode's output size: the first display's bounds. Each
/// backend fills that slot differently (gpui-pre-linux 0.3.12).
/// Wayland returns one display per output in registry order, and its
/// `primary_display` is unimplemented and returns `None`
/// (`wayland/client.rs:1263`). X11 returns one display per X screen,
/// and a screen spans every monitor (`x11/client.rs:1647`,
/// `x11/display.rs:40`), so there the percents size the window
/// against all of them together. Rounded display metadata, not the
/// layer path's fractional-safe granted bounds — the accepted
/// trade of sizing a toplevel with no measuring surface (the spec's
/// plain-mode open question 3); `None` when the session advertises
/// no display at all, a broken session the caller refuses on.
fn primary_output(cx: &App) -> Option<(u32, u32)> {
    let size = cx.displays().first()?.bounds().size;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a display's bounds px are non-negative and fit u32 by any display standard"
    )]
    Some((
        size.width.as_f32().round() as u32,
        size.height.as_f32().round() as u32,
    ))
}

/// Window mode found no display to size its window under. No show
/// could then open a window, so the boot ends here.
#[derive(Debug, PartialEq, Eq)]
struct NoDisplay;

/// The machine's name, read once at boot, feeding the status band and
/// the is-this-folder-on-another-machine check. Linux reads the
/// kernel's `/proc/sys/kernel/hostname`; Windows reads
/// `COMPUTERNAME`, which every Windows sets (windows-boot, P48).
/// Trailing whitespace is the file's line ending or the env's own;
/// `None` when the read or the lookup fails.
fn hostname() -> Option<String> {
    #[cfg(not(target_os = "windows"))]
    {
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .ok()
            .map(|host| host.trim().to_string())
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("COMPUTERNAME")
            .ok()
            .map(|host| host.trim().to_string())
    }
}

/// Window mode's retained output, seeded at boot from display
/// metadata: no measuring surface exists for a toplevel, so the
/// machine's retained-output arm turns every show into the
/// steady-state direct open, with no `Measure` intent and no probe
/// window. A layer-shell boot retains nothing: its probe is the
/// fractional-safe read, and it never reads display metadata.
fn seed_window_mode_output(
    cx: &mut App,
    shell: &Entity<Shell>,
    mode: Verdict,
) -> Result<(), NoDisplay> {
    if mode.is_window_mode() {
        let output = primary_output(cx).ok_or(NoDisplay)?;
        println!(
            "dropterm: plain-window mode: retained output {output:?} from display metadata \
             (no measuring pass)"
        );
        shell.update(cx, |shell, _| shell.machine.output_size = Some(output));
    }
    Ok(())
}

/// The drop-down boot's retained output (windows-surface task 3):
/// the first display's usable size, from the same read that seeded
/// the executor's display list — the measure-free show, the mac
/// backend's shape. [`seed_window_mode_output`] stays Linux's.
#[cfg(target_os = "windows")]
fn seed_popup_output(
    cx: &mut App,
    shell: &Entity<Shell>,
    displays: &[crate::executor::popup::DisplayArea],
) -> Result<(), NoDisplay> {
    let Some(primary) = displays.first() else {
        return Err(NoDisplay);
    };
    println!(
        "dropterm: popup backend: retained output {:?} from display metadata \
         (no measuring pass)",
        primary.usable.size
    );
    let output = primary.usable.size;
    shell.update(cx, |shell, _| shell.machine.output_size = Some(output));
    Ok(())
}

/// A window's viewport in whole pixels, the unit window options take.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a viewport's px are non-negative and fit u32 by any display standard"
)]
fn viewport_px(size: gpui::Size<Pixels>) -> (u32, u32) {
    (
        size.width.as_f32().round() as u32,
        size.height.as_f32().round() as u32,
    )
}

/// Whether the drag handlers may act: the decision layer's
/// [`dropterm::core::surface_lifecycle::grab_bar_acts_on`] guard, read
/// through (shown and at rest — no drag arms while a slide animates).
/// A copied chip's `✓` window: 800 ms, owned by the shell, which
/// clears the seat on the tick.
const STATUS_COPY_FLASH: Duration = Duration::from_millis(800);

/// How long a reveal's ring stands (panel-float, the spec's open
/// question 11): long enough to be seen, short enough not to read as
/// a selection.
const REVEAL_FLASH: Duration = Duration::from_millis(1500);

/// The shell's own chips' view id (panel-bands decision 8): the
/// progress chip and the paste-refusal verdict are the shell's, so
/// their address names this view rather than a plugin's.
const SHELL_CHIPS: &str = "shell";

/// The progress chip's glyph: a half-filled circle, the progress mark.
const PROGRESS_GLYPH: &str = "\u{25D0}";

/// How long a drag's moves wait before the state file is written
/// (panel-bands ruling 9), the session save's own shape: a burst
/// coalesces on at most one write per this interval.
const BANDS_WRITE_DEBOUNCE: Duration = Duration::from_millis(400);

/// A px height as the band's u32 memory, the mirror of the rail's
/// `width_px`: rounded to the nearest pixel, never under one, and a
/// height past u32 saturates, which the clamp then takes as unbounded.
fn px_height(height: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a px height of at least one, rounded: the u32 is the band's memory unit, and a float-to-int cast saturates"
    )]
    let px = height.max(1.0).round() as u32;
    px
}

/// The paste-refusal verdict's window (the audit's F7) — readable,
/// unlike the copy flash: a verdict the user must read to learn
/// their paste failed.
const STATUS_REFUSAL_FLASH: Duration = Duration::from_secs(3);

/// The shell's one open door (clickable-text spec, link-hooks task
/// 7): an address in, an open or a refusal (its reason) out. The
/// field defaults to the images panel's own `open` call; tests set a
/// recording or a failing double, so nothing headless ever launches.
type OpenUrlOpener = std::rc::Rc<dyn Fn(&str) -> Result<(), String>>;

/// The drag edge's grab strip height: the reference grab bar's own
/// `BAR_HEIGHT` — high enough to grab, thin enough to read as a
/// handle's footprint rather than chrome.
const DRAG_EDGE_PX: f32 = 8.0;

/// The drag edge's resting pointer: the platform's vertical-resize
/// arrow, the reference bar's `ResizingVertically` — the strip
/// resizes the height and nothing else, and says so before it is
/// pressed.
const DRAG_EDGE_CURSOR: gpui::CursorStyle = gpui::CursorStyle::ResizeUpDown;

/// The pointer an armed drag wears: the closed hand, the reference
/// bar's `Grabbing`, held for the whole window for as long as the
/// machine's drag stands — the strip is `DRAG_EDGE_PX` tall, so a
/// drag leaves its hover behind on the first pixel.
const DRAG_HELD_CURSOR: gpui::CursorStyle = gpui::CursorStyle::ClosedHand;

/// The rail width drag's pointer, at rest on a rail's strip and held
/// window-wide for the drag's whole life (rail-resize spec): the
/// platform's horizontal-resize arrow — the strip resizes the width
/// and nothing else, and keeps saying so while it does. The height
/// drag's held `ClosedHand` is a grab metaphor; an edge resize
/// keeps the resize cursor.
const RAIL_DRAG_CURSOR: gpui::CursorStyle = gpui::CursorStyle::ResizeLeftRight;

fn grab_bar_at_rest(machine: &SurfaceMachine) -> bool {
    dropterm::core::surface_lifecycle::grab_bar_acts_on(&machine.state, machine.slide.is_some())
}

/// The machine state as the served contract's phase vocabulary.
fn phase_of(state: &SurfaceState) -> SurfacePhase {
    match state {
        SurfaceState::Hidden => SurfacePhase::Hidden,
        SurfaceState::Measuring(_) => SurfacePhase::Measuring,
        SurfaceState::Shown(_) => SurfacePhase::Shown,
        SurfaceState::Hiding(_) => SurfacePhase::Hiding,
    }
}

/// An open inline tab rename: the tab being renamed and the Kit
/// input state editing its draft (the input hosts in the row's label
/// slot). The subscription that routes its events lives as long as
/// the edit.
struct RenameEdit {
    tab: TabId,
    state: Entity<InputState>,
    _events: gpui::Subscription,
}

/// One rail field's Kit input for the current window (panel-controls
/// spec): its state and the subscription that keeps the field ledger's
/// text current and carries each change and each Enter to the host.
/// The subscription is held, never read: it dies with the input.
struct PanelInput {
    state: Entity<InputState>,
    _events: gpui::Subscription,
}

/// What a parked summon waits to perform once the views report that
/// follows its wake lands (panel-float decision 7, panel-verbs default
/// 4): the Panel's declared act as the row summons it, or a float
/// whatever the declared act, as `dropterm.panels.float` asks. Each
/// carries the call's suggestion, for the float it may perform.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Parked {
    Declared(Option<dropterm::core::lua_host::PanelSuggestion>),
    Float(Option<dropterm::core::lua_host::PanelSuggestion>),
}

/// One resolved scheme apply (gpui-theme Task 2): everything the
/// generator and the pane read from a config — the glue chain's name,
/// mode, and colors in one value, resolved at the echo so the tick's
/// apply is pure application.
pub(crate) struct ResolvedTheme {
    name: String,
    dark: bool,
    pub(crate) colors: alacritty_terminal::term::color::Colors,
}

/// A comparable copy of a resolved [`ResolvedTheme::colors`] for the
/// theme identity: `Colors` itself derives no `PartialEq`, so the
/// identity carries the slot-for-slot copy instead (built once per
/// resolution, compared without allocation).
type ThemeColors =
    [Option<alacritty_terminal::vte::ansi::Rgb>; alacritty_terminal::term::color::COUNT];

/// Copy a resolved palette slot for slot — the identity's colors arm.
fn theme_colors(colors: &alacritty_terminal::term::color::Colors) -> ThemeColors {
    let mut slots = [None; alacritty_terminal::term::color::COUNT];
    for (slot, cell) in slots.iter_mut().enumerate() {
        *cell = colors[slot];
    }
    slots
}

/// Resolve a config's theme (gpui-theme Task 2): the same glue chain
/// the pane's [`view::boot_colors`] runs — `System` follows the real
/// OS mode the system-mode cell holds (theme-defaults td-2) — plus
/// the scheme name and mode [`crate::theme_gen`] wants. The user
/// schemes ride in from the shell's holder (theme-files F2): a
/// stored user-scheme name resolves through them here exactly as at
/// every pane spawn.
pub(crate) fn resolve_theme(
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) -> ResolvedTheme {
    let dark = dropterm::core::theme_glue::effective_is_dark(
        config.theme_preference,
        dropterm::core::system_mode::is_dark(),
    );
    ResolvedTheme {
        name: dropterm::core::profile::effective_scheme_name(
            None,
            &config.color_scheme_dark,
            &config.color_scheme_light,
            dark,
            user_schemes,
        )
        .to_string(),
        dark,
        colors: dropterm::core::theme_glue::effective_colors(config, None, dark, user_schemes),
    }
}

/// The applied-theme identity a config resolves to (gpui-theme Task
/// 2's change detector): scheme name plus mode — plus the resolved
/// palette (theme-files F2): a user scheme file edited in place, or
/// deleted and falling back, keeps its name and mode, so the colors
/// must carry the change or the stage/apply machine would swallow
/// it. A config echo whose identity matches the applied one
/// re-themes nothing; geometry-only edits never touch the theme path.
fn theme_identity(theme: &ResolvedTheme) -> (String, bool, ThemeColors) {
    (theme.name.clone(), theme.dark, theme_colors(&theme.colors))
}

/// Apply a resolved theme through C4's sanctioned route (gpui-theme
/// Task 2): generated JSON → `from_value::<ThemeConfig>` →
/// `Theme::update(apply_config)` — the `#[non_exhaustive]` struct's
/// one sanctioned construction. Requires `gpui_component::init` (the
/// theme global the Kit's surfaces read); logs the token read-back
/// the walks evidence.
fn apply_resolved_theme(cx: &mut App, theme: &ResolvedTheme) {
    let json = crate::theme_gen::kit_theme_json(&theme.colors, &theme.name, theme.dark);
    let config: gpui_component::ThemeConfig = serde_json::from_value(json)
        .expect("the generated theme parses — pinned by theme_gen's own tests");
    gpui_component::Theme::update(cx, |t| {
        t.apply_config(&std::rc::Rc::new(config));
        // The Kit's window frame token: `window_border` paints the
        // WindowBorder wrapper's 1 px frame at the window bounds —
        // static while the drawer slides (the slide's canvas rule,
        // fifth walk). Neutralized here so the frame the eye follows
        // is the drawer's own, painted inside the band where it rides
        // the slide; the token is window chrome, not scheme color, so
        // the override lives on the apply route, not the generator.
        t.window_border = gpui::transparent_black();
    });
    let applied = cx.theme();
    println!(
        "dropterm: theme applied ({}, {}) — tokens: background {:?} primary {:?} \
         foreground {:?}",
        theme.name,
        if theme.dark { "dark" } else { "light" },
        applied.background,
        applied.primary,
        applied.foreground,
    );
}

/// The boot-time apply (gpui-theme Task 2): resolve the config's
/// theme and apply it before any window opens — also the kill
/// check's entry onto the same route, so its chrome evidences the
/// real path.
// Its callers are the walk harness, Linux's, and the tests (windows-build, W8).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn apply_kit_theme(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) {
    apply_resolved_theme(cx, &resolve_theme(config, user_schemes));
}

/// The global-summon snapshot's cold-start load (global-toggle-
/// guidance spec): the session family off `XDG_CURRENT_DESKTOP` and
/// the COSMIC custom map's own-stem toggle chords. Absent files,
/// unreadable paths, and unparseable maps all answer the empty
/// snapshot — the Global row's guidance and the onboarding's decision
/// degrade, never an error surface. Env-and-filesystem glue around
/// core's pure model (its tests pin every decision). The onboarding's
/// "Check again" and the confirmation refresh call it again.
// The summon key's road is a Linux-session shape (windows-build, W8).
#[cfg(target_os = "linux")]
pub(crate) fn load_summon_snapshot() -> crate::settings::SummonSnapshot {
    use dropterm::core::global_shortcut as gs;
    let environment = gs::detect_environment(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref());
    let mut display = Vec::new();
    let mut marker = false;
    if environment == gs::Environment::Cosmic {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let loaded = match home {
            Some(home) => gs::read_custom(&gs::custom_shortcuts_path(&home)),
            None => gs::ReadCustom::Absent,
        };
        if let gs::ReadCustom::Loaded(shortcuts) = loaded {
            let stem = gs::own_exe_stem().unwrap_or_default();
            display = gs::summon_entries(&shortcuts, &stem)
                .iter()
                .map(gs::binding_display)
                .collect();
            marker = shortcuts
                .0
                .iter()
                .any(|(binding, value)| gs::is_marker(binding, value, &stem));
        }
    }
    crate::settings::SummonSnapshot {
        environment,
        display,
        marker,
    }
}

/// Which consultation a look serves (onboarding-extension R6, R7): a
/// cold boot's, or the replay one a "Run setup again" open starts. The
/// purpose rides the look's answer back, because it decides where the
/// answer may land: only a boot look opens a wizard by itself, and
/// only a replay look skips the asked key's short-circuit (PE1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LookPurpose {
    /// The cold boot's consultation.
    Boot,
    /// The one a replay open starts; its offer only joins.
    Replay,
}

/// The extension page's two calls out of the process (onboarding-
/// extension), as closures so the test platform can stand in for the
/// GNOME Shell (gnome-extension F9). A fresh shell holds the real ones.
#[derive(Clone)]
pub(crate) struct ShellExtensionSeams {
    /// Asks the GNOME Shell about the extension. It blocks until the
    /// Shell answers or the deadline passes, so it runs on a thread of
    /// its own and never on the render loop.
    pub look: Arc<dyn Fn() -> (shell_extension::Seen, Option<bool>) + Send + Sync>,
    /// Switches the extension on, by uuid. It answers at once: the real
    /// one makes its call on a thread of its own and logs what the
    /// Shell said.
    pub switch_on: Arc<dyn Fn(&'static str) + Send + Sync>,
}

impl Default for ShellExtensionSeams {
    fn default() -> Self {
        Self {
            look: Arc::new(shell_extension::look_blocking),
            switch_on: Arc::new(|uuid| {
                std::thread::spawn(move || match shell_extension::enable_blocking(uuid) {
                    shell_extension::Switched::On => {
                        println!("dropterm: shell extension switched on ({uuid})");
                    }
                    shell_extension::Switched::Refused => eprintln!(
                        "dropterm: the Shell did not switch the extension on: it does not know \
                         {uuid} yet, which a login after the install changes"
                    ),
                    shell_extension::Switched::Unanswered(why) => eprintln!(
                        "dropterm: could not ask the Shell to switch the extension on: {why}"
                    ),
                });
            }),
        }
    }
}

/// The shell view: the shaped window's root. Owns the decision layer,
/// the executor, and the live terminal pane (gpui-terminal Task 4:
/// the pane replaced the scaffold's stand-in band — the drawer's
/// whole content is a terminal), and logs the mapped-bounds evidence
/// rows (first frame, every change) the walks read.
#[cfg_attr(
    any(target_os = "linux", target_os = "macos", target_os = "windows"),
    expect(
        clippy::struct_excessive_bools,
        reason = "view and machine state: each bool is its own concern (surface, focus, config, onboarding facts)"
    )
)]
pub(crate) struct Shell {
    pub(crate) boot: Instant,
    /// When the current surface's shaped window opened (the
    /// OPEN->FIRST_FRAME budget row's clock).
    show_open: Instant,
    frames: u64,
    last_bounds: Option<Bounds<Pixels>>,
    /// Window actions produced inside a mouse dispatch (the drag
    /// edge), waiting for the tick's App-level apply point — see
    /// [`queue_shell_actions`].
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    deferred_actions: Vec<Action>,
    /// Verbs queued from an App-level callback that holds the shell
    /// but no `Context` for it, waiting for the tick's dispatch beside
    /// the forwarded and tray wires. The window manager's close
    /// request arrives this way ([`register_window_close_hook`]).
    queued_verbs: Vec<cli::Action>,
    machine: SurfaceMachine,
    /// The startup dispatch's pick, threaded in at boot: the
    /// executor's strategy and the one inputs patch plain mode
    /// carries (no slide — a toplevel cannot slide itself anywhere)
    /// both key on it, at boot and on every config echo. A
    /// wayland-session question on Linux and the drop-down's verdict
    /// on Windows (windows-surface task 3) — the field lives there;
    /// mac's backend is cfg-picked (the slide rides along, the
    /// executor needs no strategy).
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    mode: Verdict,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    executor: ShellExecutor,
    inputs: SurfaceInputs,
    /// The drag-walk driver's remaining pointer positions (see
    /// [`drag_walk_positions`]); fed one per tick once the surface is
    /// shown and at rest, with the settle release a beat after the
    /// last.
    drag_walk: VecDeque<f32>,
    drag_release_at: Option<Instant>,
    /// External config edits, signaled by the watcher thread; drained
    /// and coalesced per tick into one reload-and-reshape.
    config_changes: Receiver<()>,
    /// A no-change reload's quiet window: one write lands as a burst
    /// of inotify events across several ticks, and re-logging an
    /// absorbed echo per tick is log spam, not evidence — signals
    /// inside the window are dropped without a reload.
    config_quiet_until: Option<Instant>,
    /// The last logged activation state (the keyboard re-grab's
    /// evidence rows ride on its transitions).
    last_active: Option<bool>,
    /// An activation loss observed in render, waiting for the tick's
    /// focus-loss decision (window work never runs inside render —
    /// sr-1's re-entrancy lesson).
    focus_lost: bool,
    /// The machine phase this shell publishes for the dbus mirror.
    phase: Arc<Mutex<SurfacePhase>>,
    /// The placement this shell publishes for the same mirror's `Edge`
    /// and `HAlign`. `None` until [`Shell::serve_placement`] hands the
    /// cell over: the constructor's list is at clippy's ceiling, so
    /// `boot` supplies the cell after construction, and a shell never
    /// handed one publishes nothing.
    served_placement: Option<Arc<Mutex<Placement>>>,
    /// Where settings writes land. `None` is the real store; a test
    /// names a directory of its own, so no test can touch a person's
    /// config file.
    settings_dir: Option<std::path::PathBuf>,
    /// The one-time ask's two calls out of the process (gnome-extension
    /// F9).
    extension_page: ShellExtensionSeams,
    /// The ask's decisions, as the look's thread hands them over. The
    /// tick drains them, so nothing the thread decides runs on that
    /// thread.
    extension_page_decisions: Receiver<(LookPurpose, shell_extension::Decision)>,
    /// Whether the Shell said the extension is askable in this
    /// process (onboarding-extension R2): the drain records a look's
    /// `Offer`. The flag alone never sets it.
    #[cfg(target_os = "linux")]
    extension_askable: bool,
    /// The wizard standing over this shell, if one does (PE2): the
    /// popup the render mounts and the door an offer knocks on.
    #[cfg(target_os = "linux")]
    wizard: Option<StandingWizard>,
    /// The About card showing over this shell, if one does
    /// (about-popup PAB1): the popup the render mounts, the card the
    /// tray's About asks for.
    about: Option<Entity<crate::tray::AboutView>>,
    /// The standing card's keyboard anchor (about-popup PAB1): taken
    /// at open, never read off the view — a read at close panics
    /// under the view's own event lease, the wizard's
    /// `StandingWizard` rule. The close moves it to the repair slot.
    about_focus: Option<gpui::FocusHandle>,
    /// A closed card's departed handle (about-popup PAB1, keyboard
    /// rule 3): the close captures it, the repair hands the keyboard
    /// to the popup beneath or the pane.
    about_focus_repair: Option<gpui::FocusHandle>,
    /// The pasted-images panel (py-6): the open door, the armed
    /// delete row (the single-arm seat), and the decoded thumbnails
    /// by path — the drawer's own state shape.
    /// The images panel behind its container (panel-containers PC2):
    /// the open door, the armed delete row — the model's state, the
    /// shell's transitions.
    images_panel: PanelContainer,
    /// The left edge rail (left-rail spec): the right rail's twin,
    /// standing left of the column behind `left_rail_enabled`.
    left_rail: PanelContainer,
    /// The right edge rail (panel-containers PC3): the declared
    /// container `panel-slot` docks into — sized by the per-edge
    /// memory, standing only behind the config gate.
    rail: PanelContainer,
    /// The one armed rail width drag (rail-resize spec): the slot
    /// the strips arm and the capture routes, `None` at rest. Only
    /// one rail drags at a time — one pointer.
    rail_drag: Option<RailDrag>,
    /// The drawer column's bands (panel-bands): what the manifests
    /// declare, merged with what `panels.ron` remembers. The shell
    /// owns the transitions.
    bands: BandSet,
    /// The status mirror (panel-bands): every status fact as
    /// `status_ctx` shapes it, gathered each tick whatever the old
    /// band's keys hide, and handed to the panel ask.
    status_mirror: serde_json::Value,
    /// The band chip flashing its `✓` (panel-bands): which chip, and
    /// until when, the copy's own 800 ms window.
    chip_copied: Option<(ChipKey, Instant)>,
    /// Where each band wrote the width it was laid at last frame
    /// (panel-bands): the next frame's chip fit reads it, since a
    /// band can be narrower than the window when the rail stands.
    band_widths: HashMap<String, Rc<Cell<f32>>>,
    /// The band state file's path (panel-bands): the shell's input,
    /// which every change to a band is written through.
    panels_state: std::path::PathBuf,
    /// A pending write of the band state file (panel-bands), and the
    /// moment it is due. A drag's moves coalesce on at most one write
    /// an interval out; a discrete change is due at once. `None` when
    /// nothing is pending, and the tick writes nothing.
    bands_due: Option<Instant>,
    /// The live panel views' sync rows (panel-slot): the registry's
    /// truth, the rail's titled sections' input.
    panel_views: Vec<dropterm::core::lua_host::PanelViewRow>,
    /// The right rail's ask/drain state (panel-slot): the sections'
    /// store and the one cadence's bookkeeping.
    panel_rail: PanelRail,
    /// The output channels (output-channels spec): one host-owned
    /// seat per (plugin, name) — the rail's second tenant, its
    /// content surviving every interpreter reload.
    output_channels: OutputChannels,
    /// The rail's two gap lines' memo (rail-sections spec): the gaps
    /// last said, and whether the registry has reported at all.
    rail_section_notices: RailSectionNotices,
    /// The left rail's own memo (left-rail spec): latched by the same
    /// report, saying its gaps in the left rail's name.
    left_rail_section_notices: RailSectionNotices,
    /// The Panels that stand (panel-float): derived whenever the
    /// manifests, the views' report, or the open channels change. The
    /// Keybindings editor lists them.
    pub(crate) panels: PanelRegistry,
    /// The floating Panels (panel-float): which float, last to front,
    /// and each one's bounds. The shell owns the transitions.
    floating: FloatingPanels,
    /// The rail section under the pointer (panel-float): the pop-out
    /// icon's hover; `None` when the pointer is over none.
    section_hovered: Option<String>,
    /// The window a resize handle is dragging (panel-float), from its
    /// first move to its release; `None` when none is.
    resizing: Option<String>,
    /// The reveal's flash seat (panel-float): the Panel whose members
    /// wear the ring, and the instant it ends. `None` when none
    /// flashes; the tick clears it, the `chip_copied` shape.
    reveal_flash: Option<(String, Instant)>,
    /// The right rail's scroll container's handle (panel-float): the
    /// reveal scrolls the first flashing member into view through it.
    reveal_scroll: gpui::ScrollHandle,
    /// The left rail's own scroll container's handle (left-rail spec):
    /// a reveal's scroll goes through the handle of the rail it named.
    left_reveal_scroll: gpui::ScrollHandle,
    /// The tab strip's row area's scroll state (the strip's overflow
    /// rule): the scroller's handle and the row it last revealed, the
    /// shell's across frames like the rails' handles.
    strip_scroll: std::rc::Rc<tab_bar::StripScroll>,
    /// The tab drag in flight (tab-drag-preview), the shell's while
    /// the gesture lives: the lifted tab, its landing slot, and the
    /// pointer. `None` whenever no row is lifted.
    tab_drag: Option<tab_bar::DragPreview>,
    /// Where a row's last press landed (the tab and the pointer's x):
    /// the grip a lift takes, since GPUI's drag hands the constructor
    /// the pointer's place within the row at the lift, not at the press.
    tab_press: Option<(TabId, f32)>,
    /// The declared, memberless Panels whose summon waits on the views
    /// report that follows their wake (panel-float decision 7), each
    /// with the kind of summon it waits to perform; a report performs
    /// each once and clears the map. The last call for a Panel stands.
    pending_summons: std::collections::BTreeMap<String, Parked>,
    /// The rail's field ledger (panel-controls spec): per field the
    /// typed text and the last `set` applied. Pure state; the pass at
    /// the head of `Shell::render` plans over it.
    panel_fields: PanelFields,
    /// The fields' Kit inputs, one per field and per window
    /// (panel-controls spec). The Kit binds an input's focus and blur
    /// listeners to the window that built it, so `reset_show_watch`
    /// parks them and the next frame rebuilds them from the ledger.
    panel_inputs: std::collections::BTreeMap<FieldKey, PanelInput>,
    images_thumbs: HashMap<std::path::PathBuf, Arc<gpui::RenderImage>>,
    /// The fleet's size, published for the dbus mirror's `TabCount`
    /// (py-5): written at every fleet change, mirrored by the served
    /// loop's poller.
    tab_count: Arc<Mutex<u32>>,
    /// The forwarded actions, drained on the tick (py-5: the surface
    /// verbs and the tab verbs one queue).
    verbs: Receiver<cli::Action>,
    /// The first launch's startup action (py-5), applied by the
    /// boot's first pump and never again: the surface verbs and a
    /// `new-tab` keep startup application (the degraded tab verbs
    /// never reach here — `startup_action` already collapsed them).
    pending_startup: Option<cli::Action>,
    /// The startup mark's once-guard (plugin-manifest spec): the
    /// first painted frame's pump sends the `StartupMark` command —
    /// boot-to-frame milliseconds, the 50 ms window's measure — and
    /// never again. Gated on the plugins dir having stood at boot
    /// (the `lua_bus` gate), so a no-plugins session keeps the
    /// quiet-by-default pin: no mark, no spawn, no log.
    startup_marked: bool,
    /// The drawer's tabs (gpui-tabs Task 1): plain records through
    /// core's model — the strip renders from this list.
    tabs: tab_bar::TabList,
    /// The summon hotkey's shell-side wiring (macos-hotkey mh-3):
    /// the registrar the echo path re-registers through, the fired
    /// events the pump drains into the dispatch funnel, the state
    /// the drawer's field reads, and the spec the standing chord was
    /// registered under. `None`/`Inert` until boot arms them — the
    /// test scaffolds run without a registrar, and Linux compiles
    /// none of it (the compositor's external binding stays the
    /// summon path).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    hotkey_registrar: Option<crate::hotkey::HotkeyRegistrar>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    hotkey_events: Option<std::sync::mpsc::Receiver<()>>,
    /// The display list's live re-read (windows-surface task 9, fact
    /// 9): the subscription `observe_displays` returns, held so it
    /// stays armed — its callback re-seeds the executor's list. Boot
    /// arms it; the test scaffolds run without one, and Linux and
    /// mac compile none of it.
    #[cfg(target_os = "windows")]
    _display_events: Option<gpui::Subscription>,
    /// The registration verdict the drawer's field reads (mh-4's
    /// honest state) — pub(crate) for the settings window's row.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) hotkey_state: dropterm::core::hotkey::RegistrationState,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    hotkey_applied: Option<String>,
    /// The login entry's standing answer at the last echo
    /// (windows-hotkey task 7): seeded from the config at
    /// construction — a boot writes nothing — and a change applies
    /// on the echo, logging the outcome.
    #[cfg(target_os = "windows")]
    start_at_login_applied: bool,
    /// The panes by tab id: one live terminal per record; the active
    /// pane is the shaped window's content, mounted beside the strip
    /// (each pane renders into whatever surface the executor maps it
    /// into, resizes itself to the granted bounds, and holds the
    /// keyboard by construction — so a tab switch moves the keyboard
    /// with the mounted pane).
    panes: HashMap<TabId, Entity<TerminalPane>>,
    /// The live config snapshot, reloaded on every config echo.
    pub(crate) config: DropTermConfig,
    /// The hide channel's sender half — every spawned pane shares it.
    signals_tx: std::sync::mpsc::Sender<view::PaneSignal>,
    /// The pane's Hide action, handed up through the channel and run
    /// through the machine's hide funnel on the tick — window work
    /// never runs inside a pane's event handler (sr-1's lesson).
    pane_signals: Receiver<view::PaneSignal>,
    /// The applied theme identity (gpui-theme Task 2): the config
    /// echo's change detector — an edit whose identity matches the
    /// applied one re-themes nothing. The colors ride along
    /// (theme-files F2): a user scheme file's content can change
    /// under a constant name and mode.
    theme: (String, bool, ThemeColors),
    /// The user schemes loaded from the config dir's `themes/`
    /// (theme-files F2): scanned at boot, rescanned on every config
    /// echo (the themes watch feeds the same channel), and read by
    /// every spawn, theme resolution, and picker surface through the
    /// merged registry.
    pub(crate) user_schemes: Vec<dropterm::core::theme_files::UserScheme>,
    /// A scheme, profile, or OS-mode edit awaiting the tick's apply
    /// point: the config-level fact that the appearance changed, not
    /// one resolved value, because each pane resolves through its own
    /// tab's profile inside the pass. The Kit's tokens and every
    /// pane's colors re-apply before the next frame.
    pending_theme: bool,
    /// The opacity the panes last rendered (the live-opacity fix):
    /// the config echo's change detector — the alpha is baked into
    /// each pane's skin at spawn, so a live flip is a fleet pass,
    /// and this is what that pass last landed.
    rendered_opacity: u8,
    /// An opacity edit awaiting the tick's apply point (every pane's
    /// skin retunes before the next frame; new tabs already carry the
    /// value, their spawn reads the config the echo rewrote).
    pending_opacity: Option<u8>,
    /// The configured `font_name` the fleet last rendered with (the
    /// live-font fix's baseline — the raw stored value; resolution
    /// against the held fonts happens once per apply).
    rendered_font_family: String,
    /// A font edit awaiting the tick's apply point (every pane's
    /// skin and the band's font retune before the next frame; new
    /// tabs already carry the value, their spawn reads the config
    /// the echo rewrote).
    pending_font_family: Option<String>,
    /// A changed key map awaiting the tick's apply point (keybind-clear
    /// KC5): every pane copies the effective chords at boot, so a hand
    /// edit's echo reaches an open tab only when the fleet is handed the
    /// new map. A Settings write hands its own map at once (KC6).
    pending_binds: bool,
    /// The system-mode revision this shell last resolved against
    /// (theme-defaults td-2): a bump is an OS dark/light flip, and
    /// the tick's compare is what turns it into a staged re-theme.
    system_mode_revision: u64,
    /// The measuring probe's granted-bounds slot: the probe writes
    /// the configured output size (never from inside a render does it
    /// touch this shell — queued entity updates flush inside the
    /// caller's borrow), and the tick takes it into the
    /// first-configure decision.
    measured: Arc<Mutex<Option<(u32, u32)>>>,
    /// The single-slot pending close (the confirm gate): the tab the
    /// in-surface modal names while it waits for a human decision; a
    /// new request replaces whatever the slot held.
    pending_close: Option<TabId>,
    /// The open inline rename, if any (double-click or the menu's
    /// Rename row).
    rename: Option<RenameEdit>,
    /// Settings' shell-owned state (settings-window SW3, kept): open
    /// flag, page, drafts buffer, and the echo-refresh guard in one
    /// cohesive state; the Kit's stateful controls live on the popup's
    /// view, the shell's entity while it is open.
    pub(crate) settings: crate::settings::SettingsState,
    /// The Settings popup's view while it is open (settings-popup
    /// spec, R1; the seat's state rule): shell state, never a window
    /// handle. Built at the shell's first render after an open
    /// ([`Self::ensure_settings_view`]) and dropped at the close.
    settings_view: Option<Entity<crate::settings::SettingsWindow>>,
    /// The drawer's capture-focus handle, owned here so an armed
    /// capture's focus hand-off never reads the drawer entity from
    /// inside a shell update (the gc2 walk's reentrancy class).
    pub(crate) settings_capture_focus: gpui::FocusHandle,
    /// A departed rename input's focus handle: the render's repair
    /// hands the keyboard back to the active pane once the input's
    /// handle stops holding it (the modal's own handle repairs the
    /// same way through `modal_focus`).
    rename_focus_repair: Option<gpui::FocusHandle>,
    /// A respawn's departed pane's focus handle: the profile respawn
    /// replaces its pane in place, so the departed handle belongs to
    /// no live pane — the tab swap's repair (which reads the panes
    /// map) can't see it. The render's repair hands the keyboard back
    /// to the active pane while the dead id holds it, the rename
    /// input's own shape.
    respawn_focus_repair: Option<gpui::FocusHandle>,
    /// The confirm modal's keyboard handle — holds the keyboard while
    /// the modal waits (the pane's render-time claim defers to it),
    /// handed back to the active pane when the decision resolves.
    modal_focus: gpui::FocusHandle,
    /// The confirm modal's armed verb (`None` while the modal's
    /// container holds the keyboard itself): Tab cycles, Enter
    /// presses — the dialog slot's own shape. Reset at every arm and
    /// every resolution, so a fresh modal opens unarmed.
    close_confirm_focused: Option<usize>,
    /// The command palette (command-palette spec): `Some` while the
    /// palette stands open — the entity is built at open over a fresh
    /// compose (the live inputs read at open: tab titles, profile
    /// list, scheme names, custom binds), dropped at every dismissal,
    /// and cleared at every show (`reset_show_watch`), so the palette
    /// dies with the surface and never re-opens on show. The keyboard
    /// lives on the palette's own list handle; the pane's claim
    /// defers to any holder.
    pub(crate) palette: Option<gpui::Entity<crate::palette::Palette>>,
    /// The open dialog (dialog-slot spec): the script-opened modal —
    /// one live seat, the second open replacing the first, logged.
    pub(crate) dialog: Option<gpui::Entity<crate::dialog_slot::DialogSlot>>,
    /// Every handle the open dialog's keyboard can rest on, captured
    /// at open: the render's repair reads them the palette's own way.
    dialog_focus: Vec<gpui::FocusHandle>,
    /// The close-time repair slot (the palette's shape: captured at
    /// open, moved at close, consumed by the render).
    dialog_focus_repair: Vec<gpui::FocusHandle>,
    /// The drain's landed spec, waiting for the render's mount: the
    /// pump has no window, and the entity's focus work is the
    /// first-paint repair's own (sr-1: window work never runs in the
    /// pump; the mount carries none — creation only).
    pending_dialog: Option<dropterm::core::slots::DialogSpec>,
    /// A link run's parked palette row (clickable-text spec,
    /// link-hooks task 6): the row `run_palette_row` found for the
    /// drain's `run`, with the tab it runs on. The drain has no
    /// window and the landing needs one, so the render applies it
    /// where the pending dialog mounts.
    pending_row_run: Option<(TabId, dropterm::core::palette::Command)>,
    /// The standing dialog's dismissal payload, built at open. The
    /// pump emits it when a focus escape closes the dialog (the
    /// entity's latch path, where no sink runs), and every close
    /// clears it.
    dialog_dismiss: Option<dropterm::core::slots::SlotEvent>,
    /// A dismissed palette's departed list handle: the render's
    /// repair hands the keyboard back to the active pane while the
    /// dead handle holds it — the rename input's own repair shape.
    palette_focus_repair: Option<gpui::FocusHandle>,
    /// A closed Settings popup's departed handle: the render's
    /// repair hands the keyboard back to the active pane while the
    /// handle, which outlives the popup, still holds it (settings-
    /// popup spec, keyboard rule 3; the palette's repair shape).
    settings_focus_repair: Option<gpui::FocusHandle>,
    /// A closed wizard's departed handle: the render's repair hands
    /// the keyboard back to the popup beneath, Settings when it is
    /// showing, else the active pane, while the handle, which outlives
    /// the view, still holds it (onboarding-popup spec, keyboard rule
    /// 3; the Settings repair's shape).
    #[cfg(target_os = "linux")]
    wizard_focus_repair: Option<gpui::FocusHandle>,
    /// The open palette's list handle, captured once at open — the
    /// close path's repair source. Captured there because the close
    /// itself cannot read: the blur dismissal runs inside the
    /// palette's own entity update, where a read panics (the walk's
    /// `cannot read dropterm::palette::Palette while it is already
    /// being updated` abort).
    palette_focus: Option<gpui::FocusHandle>,
    exit_at: Option<Instant>,
    /// When an explicit quit landed (tray Task T2: a forwarded `quit`
    /// verb or the tray's Quit mapped onto it): the session already
    /// persisted inside the dispatch, and the next pump folds the
    /// landing into [`Pumped::quit`] — the same `cx.quit()` path the
    /// exit timer rides. The instant rides along for the same
    /// boot-relative logging every decision prints.
    quit_at: Option<Instant>,
    /// The tray's activation channel (tray Task T3): drained beside
    /// the verbs each pump, each activation mapping onto the verb
    /// queue's own action through [`tray_verb`] — the render loop
    /// never calls into the tray, the channel is the only bridge.
    tray_actions: Receiver<crate::tray::TrayAction>,
    /// The Lua plugin host (lua-host Task L4): constructed at boot
    /// as channels only — the host thread spawns on the first work
    /// item (spec assumption 4: first event, first query, first
    /// watcher wake), never at boot. v1's events are all
    /// `dropterm:` log lines drained on the tick.
    lua_host: dropterm::core::lua_host::LuaHost,
    /// The pane-side Lua inlet every pane handoff clones (event-hooks
    /// spec): `Some` exactly when the plugins dir stood at boot;
    /// `None` — the no-plugins norm — keeps every pane off the
    /// channel, so the host never spawns and the session stays
    /// byte-identical.
    lua_bus: Option<dropterm::core::lua_host::LuaHostHandle>,
    /// The focus flips awaiting their tick ride (event-hooks spec,
    /// EH2): `(gained?, tab)` captured at the render's activation
    /// transition, forwarded once per flip by the pump — never from
    /// render itself. Empty unless the dir-gate stood.
    lua_focus_flips: Vec<(bool, TabId)>,
    /// When a focus-loss hide last hid the surface (the tray-click
    /// fix): the click that activates the tray unfocuses a shown
    /// surface, so [`tray_toggle_swallowed`] can pair the two halves
    /// of one click — the focus-loss hide and the Toggle that follows
    /// it — instead of letting the Toggle re-show what its own click
    /// just hid.
    focus_loss_hide_at: Option<Instant>,
    /// The wall-clock text, recomputed by the tick: a pure format of
    /// now that flips exactly at the minute boundary, and reaches the
    /// bands through the mirror. Never formatted at render.
    status_clock: Option<String>,
    /// The live elapsed's whole seconds from the last tick — the
    /// figure the command chip displays, whose flip is what the tick
    /// notifies.
    status_elapsed_figure: Option<u64>,
    /// The band's font: the terminal's own resolved family (the
    /// reference band's rule — the band is the terminal speaking
    /// about itself).
    band_font: gpui::Font,
    /// The paste road's standing refusal verdict (the audit's F7):
    /// the cause and its deadline — the tick clears the chip when
    /// the 3 s window passes, a successful paste clears it early
    /// with its row.
    paste_refusal: Option<(dropterm::core::status::PasteRefusal, Instant)>,
    /// The link verdict's seat (clickable-text spec, link-hooks task
    /// 6): the text and its deadline — the tick clears the chip when
    /// the 3 s window passes, a newer verdict replaces the older. A
    /// sibling of the paste refusal's: the chip, the look and the
    /// flash are its; only the stored text stands in its own field.
    link_verdict: Option<(String, Instant)>,
    /// The one door that opens an address (clickable-text spec,
    /// link-hooks task 7): the drain's `OpenUrl` runs it, and so will
    /// link-open's safety-net failure branch. The default wraps the
    /// images panel's own `open` call; tests set a recording or a
    /// failing closure, so nothing headless ever launches a program.
    open_url_opener: OpenUrlOpener,
    /// The script progress seat's last report (progress-slot spec):
    /// the item the host says stands, `None` while none does. The
    /// drain stores it and the band's next refresh lays it; the shell
    /// never computes progress of its own.
    script_progress: Option<dropterm::core::status::ProgressItem>,
    /// Our own hostname, read once at construction — the OSC 7
    /// report's host-qualification base (a reported host renders
    /// only when it differs from this).
    hostname: Option<String>,
    /// The last tick's hidden reading — the show transition's
    /// detector (every show clears the missed-activity latches).
    was_hidden: bool,
    /// The command timer's last logged state (the boundary rows'
    /// change detector).
    command_timer_logged: (bool, Option<(String, std::time::Duration)>, Option<u32>),
    /// The tab-title asks' live state (tab-titles spec): the provider
    /// gate, the diff of each row against the last ask's, the outbound
    /// token, and the arrival arm — `sync_tab_titles` asks through it
    /// and the tick's drain lands replies through it. Idle by
    /// construction with no plugin (no provider ever reports, no ask
    /// ever fires).
    tab_titles: dropterm::core::tabs::TabTitleAsks,
    /// The strip's decoration ask state (panel-bands decision 13):
    /// `tab_titles`' shape behind the decoration seat's own provider
    /// truth, since a plugin may decorate tabs without naming them.
    /// Its row is [`dropterm::core::tabs::TabChipsAsk`], so a label
    /// change re-asks the sources; `sync_tab_titles` asks through it
    /// and the tick's drain lands replies through it.
    tab_chips: dropterm::core::tabs::TabTitleAsks<dropterm::core::tabs::TabChipsAsk>,
    /// The decoration seat's sources as its last report named them
    /// (tab-chips-compose), in registration order: the list the next
    /// report is read against, so a reload that registers the same
    /// sources is no arrival and a changed set re-asks the whole list.
    /// Empty by construction, before any report.
    tab_chips_sources: Vec<Option<String>>,
    /// The tab rows ask state (tab-rows spec): the two seats' shape
    /// over its own row, which carries the tab's name too, so a rename
    /// re-asks this seat alone. `sync_tab_titles` asks through it and
    /// the tick's drain lands replies through it.
    tab_rows: dropterm::core::tabs::TabTitleAsks<dropterm::core::tabs::TabRowsAsk>,
    /// The tab mirror (panel-bands decision 16): the fleet's ids in
    /// strip order as they last crossed to the host, the diff the
    /// push reads. The `dropterm.tabs` verbs are judged against it.
    tabs_mirror: Vec<u32>,
    /// The label mirror (tab-labels): each labelled tab's id and
    /// label, in strip order, as they last crossed to the host —
    /// `tabs_mirror`'s shape, the ctx `label`'s carry.
    tab_labels: Vec<(u32, dropterm::core::tabs::TabLabel)>,
    /// The Panel mirror (panel-verbs spec): the standing Panels' ids
    /// in row order as they last crossed to the host, the diff the
    /// push reads, `tabs_mirror`'s shape.
    panels_mirror: Vec<String>,
    /// The scope map (profile-plugin-scope): each scoped tab's allowed
    /// plugin ids as they last crossed to the host, the diff
    /// [`Shell::sync_tab_scopes`] reads. Empty by construction, which
    /// is the host's own initial map, so an unscoped fleet never
    /// pushes.
    tab_scopes_pushed: TabScopes,
    /// The live script-command set (script-commands spec): the
    /// declared + runtime merge, one seat per slug (plugin-manifest
    /// advertising) — the keybind editor's rows and the palette's
    /// `ScriptCommands` section read it. Empty by construction with
    /// no plugins dir; empty after a reload into no commands — rows
    /// exist only for live or declared commands, while persisted
    /// `script/<name>` bindings stay in the file, inert.
    pub(crate) script_commands: Vec<dropterm::core::keybinds::CommandRow>,
    /// The runtime half of that merge: the host's sync reports,
    /// verbatim — re-merged against the declared set on every
    /// manifest rescan without touching the host.
    runtime_script_commands: Vec<dropterm::core::keybinds::CommandRow>,
    /// The manifest scan's registry (plugin-manifest advertising):
    /// PM1's pure scan at boot, re-run on the watcher's shell-side
    /// wake — the declared commands' and (PM5) the settings rows'
    /// source. No interpreter, ever.
    pub(crate) plugin_manifests: Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
    /// The settings store's current values (plugin-manifest PM4):
    /// read at boot, held here, pushed to the host at the mark and
    /// after every settings save (PM5's editors update this before
    /// their write). The window is the store's only writer.
    pub(crate) plugin_settings_values: dropterm::core::plugins_manifest::StoreValues,
    /// The Plugins page editors' inline errors (plugin-manifest PM5):
    /// `(plugin id, row key)` → the message, set by a rejected write
    /// and cleared by the next accepted one. Pure display state.
    plugin_setting_errors: std::collections::BTreeMap<(String, String), String>,
    /// The style engine (style-engine SE2): the one `StyleSet` every
    /// painter resolves through — the builtin layer set here at boot,
    /// the manifest and runtime sheets fed from SE3 on. The views
    /// borrow it per frame; the sources mutate it between frames.
    pub(crate) style_engine:
        std::rc::Rc<std::cell::RefCell<dropterm::core::style_engine::StyleSet>>,
    /// The watcher's shell-side wake (plugin-manifest): the same
    /// notify callback that queues the host's `Reload` pings this
    /// channel; the pump drains it into [`Self::rescan_manifests`].
    manifest_wake: Receiver<()>,
    /// The completions table's shared load (gpui-parity Task 1): the
    /// loaded table beside the channel its background loads land on —
    /// `None` is the loading placeholder the panes carry.
    specs: SpecsWatch,
    /// The debounced session save's machine (gpui-parity Task 3,
    /// core's own clock-free state).
    session_save: dropterm::core::session::SessionSave,
    /// The armed debounce window — its generation and the instant its
    /// write is due (the tick is the wake; the `drag_release_at`
    /// pattern).
    session_due: Option<(u32, Instant)>,
    /// The last written session shape (the change detector's
    /// baseline, seeded at boot so a restored fleet writes nothing
    /// until it truly changes).
    session_written: Option<SessionShape>,
    /// The RAM watch (ram-telemetry): the sampler writing the bounded
    /// rotating log under XDG state — always-on in release by the
    /// 2026-11-17 owner ruling, sampled on the tick's own cadence
    /// (never a new timer or thread), failure-safe by construction
    /// (a skipped sample is a missing row, nothing more).
    mem: dropterm::core::mem::Sampler,
    /// The tick counter (ram-telemetry): the 100 ms loop's own beat,
    /// divided by 10 for the 1 Hz sample.
    tick_n: u64,
}

/// The fleet's structural truth the session save detects changes
/// against: ids in strip order with each tab's pin, rename override,
/// cwd, and profile id, plus the active index. Shell-title churn
/// stays out (the libcosmic cwd gate's Guake cadence — a vim
/// statusline is not a save trigger), and so does everything the
/// write recomputes fresh.
type SessionShape = (
    Vec<(
        TabId,
        bool,
        Option<String>,
        Option<std::path::PathBuf>,
        Option<String>,
        Option<dropterm::core::tabs::TabLabel>,
    )>,
    usize,
);

/// One tab's session-write inputs, collected before the snapshots
/// borrow them (the libcosmic `write_session` shape): the resolved
/// title, the rename pin, the pin, the fresh cwd readlink, the
/// spawn truth's program word, and the spawn facts (the profile id,
/// the `--cmd` ephemeral flag).
type SessionRow<'a> = (
    &'a str,
    Option<&'a str>,
    bool,
    Option<std::path::PathBuf>,
    String,
    Option<&'a str>,
    bool,
    Option<&'a dropterm::core::tabs::TabLabel>,
);

/// The shape of the fleet as it stands.
fn session_shape(tabs: &tab_bar::TabList) -> SessionShape {
    (
        tabs.records()
            .iter()
            .map(|tab| {
                (
                    tab.id,
                    tab.pinned,
                    tab.title_override.clone(),
                    tab.cwd.clone(),
                    tab.profile.clone(),
                    tab.label.clone(),
                )
            })
            .collect(),
        tabs.active_index(),
    )
}

/// The specs provider's table (the app-owned completions load):
/// built-in floor overlaid by `completions.toml` and the extended
/// tier, as one shared slice every pane renders from.
type SpecsTable = Arc<[dropterm::core::terminal::suggest::SpecCommand]>;

/// The completions table's shared load (gpui-parity Task 1; the
/// libcosmic `completions_reload_task` port): the CPU-bound read +
/// parse runs on a plain thread (the config watcher's own shape) and
/// lands on the channel the shell's tick drains — the tick stores it
/// and pushes it to every pane through the live options pass, never
/// blocking startup or a config echo on the parse. Armed at boot and
/// re-armed on every absorbed config echo (an edited
/// `completions.toml` and the extended toggle's flip both apply
/// live).
struct SpecsWatch {
    table: Option<SpecsTable>,
    tx: std::sync::mpsc::Sender<SpecsTable>,
    rx: std::sync::mpsc::Receiver<SpecsTable>,
}

impl SpecsWatch {
    /// The boot watch: the channel plus the initial load thread.
    fn spawn_initial(config: &DropTermConfig) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<SpecsTable>();
        Self::arm_load(&tx, config.autosuggestions_completions_extended);
        Self {
            table: None,
            tx,
            rx,
        }
    }

    /// One background load into the channel (the watcher-thread
    /// precedent: a plain thread, parked away when done).
    fn arm_load(tx: &std::sync::mpsc::Sender<SpecsTable>, extended: bool) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let dir = dropterm::core::config::store::store_dir();
            let table = dropterm::core::terminal::suggest::load_completions(Some(&dir), extended);
            let _ = tx.send(table);
        });
    }

    /// Arms a reload after a config echo (the store dir holds
    /// `completions.toml`, and the watcher fires on the whole dir).
    fn arm_reload(&self, config: &DropTermConfig) {
        Self::arm_load(&self.tx, config.autosuggestions_completions_extended);
    }

    /// Takes a landed table, if any load finished since the last
    /// drain.
    fn drain(&mut self) -> Option<SpecsTable> {
        let mut landed = None;
        while let Ok(table) = self.rx.try_recv() {
            landed = Some(table);
        }
        if landed.is_some() {
            self.table.clone_from(&landed);
        }
        landed
    }
}

/// The plugin rail's surface pair (panel-containers PC3 + panel-slot):
/// the declared right rail at the shared memory's default, and the
/// state fresh.
/// The plugin surfaces' construction (panel-containers PC2/PC3 +
/// panel-slot): the images panel behind its container, the declared
/// right rail at the config's width (rail-resize spec - a restart
/// builds the rail from its key), and the rail state fresh.
fn plugin_surfaces(width: u32) -> (PanelContainer, PanelContainer, PanelRail) {
    (
        PanelContainer::Overlay(OverlayPanel::default()),
        PanelContainer::right_rail(width),
        PanelRail::default(),
    )
}

/// One laid chip as a band paints it (panel-bands): its label's runs
/// and the look its class resolves to through the engine, a `chip`
/// node, with the palette the rail resolves through. A plain-text
/// chip wears the resolved text color on its one run; a spans chip
/// keeps each span's own style, the row's way.
fn chip_vm(
    seat: ChipSeat,
    chip: &dropterm::core::slots::PanelChip,
    engine: &dropterm::core::style_engine::StyleSet,
    palette: &crate::band::ScriptPalette,
    fg: gpui::Hsla,
) -> ChipVm {
    use dropterm::core::slots::SlotColor;
    let paint = |value: Option<&SlotColor>| match value {
        Some(SlotColor::Token(token)) => palette.color(token),
        Some(SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
        None => None,
    };
    let classes: Vec<&str> = chip
        .class
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let style = engine.resolve(&dropterm::core::style_engine::StyleNode {
        element: "chip",
        classes: &classes,
        id: None,
        inline: &[],
    });
    let text_color = paint(style.color.as_ref()).unwrap_or(fg);
    let runs = match (&chip.text, &chip.spans) {
        (Some(text), _) => vec![crate::band::StyledRun {
            text: text.clone(),
            color: text_color,
            background: None,
            weight: None,
            slant: None,
            decoration: None,
        }],
        (None, spans) => crate::band::paint_script_segment(
            &dropterm::core::status::script_runs(
                &dropterm::core::slots::SlotContent::Styled {
                    spans: spans.clone().unwrap_or_default(),
                },
                engine,
            ),
            palette,
        ),
    };
    let fill = paint(style.background.as_ref()).unwrap_or(gpui::Hsla { a: 0.1, ..fg });
    ChipVm {
        key: ChipKey {
            seat,
            chip: chip.chip.clone(),
        },
        runs,
        badge: chip.badge.clone(),
        tip: chip.tip.clone(),
        outline: paint(style.background.as_ref()).unwrap_or(gpui::Hsla { a: 0.25, ..fg }),
        text: text_color,
        fill,
        click: if let Some(payload) = &chip.copy {
            ChipClick::Copy(payload.clone())
        } else if let Some(action) = chip.action {
            ChipClick::Action(action)
        } else {
            ChipClick::Press
        },
    }
}

/// A filled tab's text row, laid as a view's is (tab-rows spec): the
/// spans' runs, and the `row` node's resolved color and background. A
/// span that set no color keeps none here: the tab's own text color
/// paints it, which only the strip's row knows.
fn tab_text(
    row: &dropterm::core::slots::PanelRow,
    engine: &dropterm::core::style_engine::StyleSet,
    palette: &crate::band::ScriptPalette,
) -> tab_bar::RowText {
    use dropterm::core::slots::SlotColor;
    let paint = |value: Option<&SlotColor>| match value {
        Some(SlotColor::Token(token)) => palette.color(token),
        Some(SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
        None => None,
    };
    let classes: Vec<&str> = row
        .class
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let id = row.id.map(|id| id.to_string());
    let style = engine.resolve(&dropterm::core::style_engine::StyleNode {
        element: "row",
        classes: &classes,
        id: id.as_deref(),
        inline: &row.style,
    });
    tab_bar::RowText {
        runs: dropterm::core::status::script_runs(
            &dropterm::core::slots::SlotContent::Styled {
                spans: row.spans.clone(),
            },
            engine,
        )
        .into_iter()
        .map(|run| tab_bar::RowRun {
            text: run.text,
            color: paint(run.color.as_ref()),
            background: paint(run.background.as_ref()),
            weight: run.weight,
            slant: run.slant,
            decoration: run.decoration,
        })
        .collect(),
        color: paint(style.color.as_ref()),
        background: paint(style.background.as_ref()),
    }
}

/// The manifest-declared commands as advertising rows, in dir order —
/// the scan's registry speaking, no interpreter (plugin-manifest).
/// Each row names the plugin whose manifest declares it.
fn declared_command_rows_of(
    manifests: &[dropterm::core::plugins_manifest::ScannedPlugin],
) -> Vec<dropterm::core::keybinds::CommandRow> {
    manifests
        .iter()
        .flat_map(|plugin| {
            plugin
                .commands
                .iter()
                .map(move |command| dropterm::core::keybinds::CommandRow {
                    name: command.id.clone(),
                    description: command.description.clone(),
                    plugin: Some(plugin.id.clone()),
                })
        })
        .collect()
}

/// The advertising merge (plugin-manifest spec): the manifest-declared
/// rows and the host's runtime registrations unify one seat per slug —
/// the manifest wins the row when a slug stands in both (advertising
/// is the manifest's job; dispatch is the runtime's, PM2's gate).
/// Declared rows lead in dir order, the runtime-only seats follow in
/// registration order — deterministic both ways.
fn merge_script_command_rows(
    declared: &[dropterm::core::keybinds::CommandRow],
    runtime: Vec<dropterm::core::keybinds::CommandRow>,
) -> Vec<dropterm::core::keybinds::CommandRow> {
    let mut merged: Vec<dropterm::core::keybinds::CommandRow> = declared.to_vec();
    for row in runtime {
        if !merged.iter().any(|seat| seat.name == row.name) {
            merged.push(row);
        }
    }
    merged
}

/// The wizard as the shell holds it while one stands (onboarding-popup
/// spec, the seat's state rule): the view, and its keyboard handle,
/// read once at the record. The close runs inside the view's own
/// update (the view reports `Request::Close` from its press handlers),
/// where a read of the view would panic, so the close's repair takes
/// the handle from here and never from the view.
#[cfg(target_os = "linux")]
struct StandingWizard {
    /// The wizard's view.
    view: Entity<crate::onboarding::WizardView>,
    /// The wizard's own keyboard handle (POP4), the one the top-popup
    /// rules answer while it shows.
    focus: gpui::FocusHandle,
}

impl Shell {
    /// The plain strategy's one inputs patch (gnome-window's
    /// plain-mode ceiling): a toplevel cannot slide itself
    /// off-screen, so an armed slide would animate content inside a
    /// static rectangle — the flag dies here, the decision layer's
    /// own gates doing the work. The config-echo refresh re-applies
    /// it — `from_config` reads the user's toggle, moot in this mode.
    fn plain_mode_inputs(mode: Verdict, mut inputs: SurfaceInputs) -> SurfaceInputs {
        if mode.is_window_mode() {
            inputs.slide_animation_enabled = false;
        }
        inputs
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[allow(clippy::too_many_arguments)]
    #[expect(
        clippy::too_many_lines,
        reason = "one struct literal; the boot facts ride their own helpers (plugins_boot_state)"
    )]
    // `mode` is the Linux strategy's thread (the two plain-mode
    // patches below); mac's arm cfgs both away, never reading it or
    // mutating `inputs`.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables, unused_mut))]
    fn new(
        boot: Instant,
        mode: Verdict,
        inputs: SurfaceInputs,
        phase: Arc<Mutex<SurfacePhase>>,
        tab_count: Arc<Mutex<u32>>,
        verbs: Receiver<cli::Action>,
        startup: cli::Action,
        tabs: tab_bar::TabList,
        panes: HashMap<TabId, Entity<TerminalPane>>,
        config: DropTermConfig,
        signals_tx: std::sync::mpsc::Sender<view::PaneSignal>,
        pane_signals: Receiver<view::PaneSignal>,
        theme: (String, bool, ThemeColors),
        user_schemes: Vec<dropterm::core::theme_files::UserScheme>,
        drag_walk: Option<Vec<f32>>,
        config_changes: Receiver<()>,
        modal_focus: gpui::FocusHandle,
        exit_after: Option<Duration>,
        band_font: gpui::Font,
        settings_focus: gpui::FocusHandle,
        specs: SpecsWatch,
        tray_actions: Receiver<crate::tray::TrayAction>,
        lua_host: dropterm::core::lua_host::LuaHost,
        manifest_wake: Receiver<()>,
        panels_state: &std::path::Path,
        executor: ShellExecutor,
    ) -> Self {
        // The plain strategy's one inputs patch: no slide. A toplevel
        // cannot slide itself off-screen (xdg-toplevel has no position
        // API — the spec's plain-mode ceiling), so an armed slide
        // would animate content inside a static rectangle — exactly
        // the misread the layer path's transparent-root fix removed.
        // Killing the flag here makes the decision layer's own gates
        // do the work: every show is slide-less, every hide a
        // destroy-now. The config-echo refresh re-applies it —
        // `from_config` reads the user's toggle, which stays moot in
        // this mode.
        #[cfg(target_os = "linux")]
        let inputs = Self::plain_mode_inputs(mode, inputs);
        // The backend's drag mode, decided once here: the mac
        // executor's height change recreates the window, so its drags
        // settle at release only, and the machine keeps every path to
        // that (the layer shell drags live).
        let mut machine = SurfaceMachine::default();
        machine.drag_mode = ShellExecutor::DRAG_MODE;
        // The booted fleet baked this opacity into its skins (the
        // live-opacity fix's baseline).
        let rendered_opacity = config.opacity;
        // The booted fleet resolved this family at its own boot (the
        // live-font fix's baseline — the raw stored value, mirroring
        // the opacity field).
        let rendered_font_family = config.font_name.clone();
        // The booted fleet is the session baseline (computed before
        // the struct literal moves the list).
        let session_written = session_shape(&tabs);
        // The event-hooks gate: the plugins dir standing at
        // construction is the boot-time fact every pane handoff reads
        // (a dir that appears mid-run is the next launch's, the
        // watcher's own rule) — `None` means no pane ever holds an
        // inlet, and a no-plugins session stays byte-identical.
        let (lua_bus, tab_titles, script_commands, plugin_manifests, plugin_settings_values) =
            Self::plugins_boot_state(&lua_host);
        // The clipboard watch follows the boot scan (clipboard-signal
        // spec): the host reads the audience off its own scan, and this
        // set is what the watch stands on until a rescan moves it.
        lua_host.clipboard_watch_permitted(&dropterm::core::plugins_manifest::clipboard_watchers(
            &plugin_manifests,
        ));
        // The band state file is the shell's input, the Lua host's
        // dir rule: no pin reads the owner's real `panels.ron`.
        let (panels_file, panels_lines) = crate::panels::PanelsFile::load(panels_state);
        for line in &panels_lines {
            println!("dropterm: panels: {line}");
        }
        let mut bands = BandSet::declared(&plugin_manifests);
        // The floating Panels' remembered bounds (panel-float): read
        // beside the bands', and nothing floats for the reading.
        let floating = {
            let mut floating = FloatingPanels::default();
            floating.remember(panels_file.panels.clone());
            floating
        };
        bands.remember(panels_file);
        // The Panels a manifest declares stand from launch (panel-float):
        // a declared Panel needs no member.
        let standing = {
            let mut registry = PanelRegistry::default();
            registry.derive(&plugin_manifests, &[], []);
            registry
        };
        let manifest_rules: Vec<dropterm::core::style_engine::Rule> = plugin_manifests
            .iter()
            .flat_map(|plugin| plugin.styles.clone())
            .collect();
        let (images_panel, rail, panel_rail) = plugin_surfaces(config.panel_rail_width_px);
        // The left rail's birth width, read before the struct literal
        // moves the config (rail-resize spec).
        let left_rail_width = config.left_rail_width_px;
        // The WSL list's boot read (windows-wsl, P64): its own
        // thread beside the hostname read — a distribution slower
        // than the deadline never holds the boot, and off Windows
        // the read answers at once.
        std::thread::spawn(dropterm::core::wsl::refresh_list);
        Self {
            boot,
            show_open: boot,
            frames: 0,
            last_bounds: None,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            deferred_actions: Vec::new(),
            queued_verbs: Vec::new(),
            machine,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            mode,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            hotkey_registrar: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            hotkey_events: None,
            #[cfg(target_os = "windows")]
            _display_events: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            hotkey_state: dropterm::core::hotkey::RegistrationState::Inert,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            hotkey_applied: None,
            #[cfg(target_os = "windows")]
            start_at_login_applied: config.start_at_login,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            executor,
            inputs,
            tabs,
            panes,
            config,
            signals_tx,
            pane_signals,
            theme,
            user_schemes,
            pending_theme: false,
            rendered_opacity,
            pending_opacity: None,
            rendered_font_family,
            pending_font_family: None,
            pending_binds: false,
            system_mode_revision: dropterm::core::system_mode::revision(),
            drag_walk: drag_walk.unwrap_or_default().into(),
            drag_release_at: None,
            config_changes,
            config_quiet_until: None,
            last_active: None,
            focus_lost: false,
            phase,
            served_placement: None,
            settings_dir: None,
            extension_page: ShellExtensionSeams::default(),
            extension_page_decisions: std::sync::mpsc::channel().1,
            #[cfg(target_os = "linux")]
            extension_askable: false,
            #[cfg(target_os = "linux")]
            wizard: None,
            about: None,
            about_focus: None,
            about_focus_repair: None,
            images_panel,
            left_rail: PanelContainer::left_rail(left_rail_width),
            rail,
            rail_drag: None,
            bands,
            status_mirror: serde_json::Value::Null,
            chip_copied: None,
            band_widths: HashMap::new(),
            panels_state: panels_state.to_owned(),
            bands_due: None,
            panel_views: Vec::new(),
            panel_fields: PanelFields::default(),
            panel_inputs: std::collections::BTreeMap::new(),
            panel_rail,
            output_channels: OutputChannels::default(),
            rail_section_notices: RailSectionNotices::default(),
            left_rail_section_notices: RailSectionNotices::for_seat(PanelSeat::LeftRail),
            panels: standing,
            floating,
            section_hovered: None,
            resizing: None,
            reveal_flash: None,
            left_reveal_scroll: gpui::ScrollHandle::new(),
            reveal_scroll: gpui::ScrollHandle::new(),
            strip_scroll: std::rc::Rc::default(),
            tab_drag: None,
            tab_press: None,
            pending_summons: std::collections::BTreeMap::new(),
            images_thumbs: HashMap::new(),
            tab_count,
            verbs,
            pending_startup: Some(startup),
            startup_marked: false,
            plugin_manifests,
            runtime_script_commands: Vec::new(),
            plugin_settings_values,
            plugin_setting_errors: std::collections::BTreeMap::new(),
            style_engine: {
                let engine = std::rc::Rc::new(std::cell::RefCell::new(
                    dropterm::core::style_engine::StyleSet::default(),
                ));
                let builtins = crate::dialog_slot::builtin_rules();
                let mut set = engine.borrow_mut();
                set.set_builtin(builtins);
                // The manifest sheets stand from boot (style-engine
                // SE3): the whole scan's rules, dir order — chrome
                // restyles from launch, no interpreter.
                set.replace_manifest(manifest_rules);
                drop(set);
                engine
            },
            manifest_wake,
            measured: Arc::new(Mutex::new(None)),
            pending_close: None,
            close_confirm_focused: None,
            rename: None,
            settings: crate::settings::SettingsState {
                #[cfg(target_os = "linux")]
                summon: load_summon_snapshot(),
                ..crate::settings::SettingsState::default()
            },
            settings_view: None,
            settings_capture_focus: settings_focus,
            rename_focus_repair: None,
            respawn_focus_repair: None,
            palette: None,
            palette_focus_repair: None,
            settings_focus_repair: None,
            #[cfg(target_os = "linux")]
            wizard_focus_repair: None,
            dialog: None,
            dialog_focus: Vec::new(),
            dialog_focus_repair: Vec::new(),
            pending_dialog: None,
            pending_row_run: None,
            dialog_dismiss: None,
            palette_focus: None,
            modal_focus,
            status_clock: None,
            status_elapsed_figure: None,
            band_font,
            paste_refusal: None,
            link_verdict: None,
            open_url_opener: std::rc::Rc::new(|address: &str| {
                open::that_detached(address).map_err(|err| err.to_string())
            }),
            script_progress: None,
            was_hidden: true,
            command_timer_logged: (false, None, None),
            tab_titles,
            tab_chips: dropterm::core::tabs::TabTitleAsks::default(),
            tab_chips_sources: Vec::new(),
            tab_rows: dropterm::core::tabs::TabTitleAsks::default(),
            tabs_mirror: Vec::new(),
            tab_labels: Vec::new(),
            panels_mirror: Vec::new(),
            tab_scopes_pushed: TabScopes::new(),
            script_commands,
            hostname: hostname(),
            exit_at: exit_after.map(|after| boot + after),
            quit_at: None,
            tray_actions,
            lua_host,
            lua_bus,
            lua_focus_flips: Vec::new(),
            focus_loss_hide_at: None,
            specs,
            session_save: dropterm::core::session::SessionSave::default(),
            session_due: None,
            // The booted fleet is the baseline: a restored session
            // writes nothing until it truly changes.
            session_written: Some(session_written),
            mem: dropterm::core::mem::Sampler::new(&dropterm::core::mem::state_dir()),
            tick_n: 0,
        }
    }

    /// The plugins-dir boot facts, read once at construction: the bus
    /// inlet (`None` when no plugins dir stood at boot — a dir that
    /// appears mid-run is the next launch's, the watcher's own rule),
    /// the tab-title boot ask (TT2), and
    /// the manifest scan with its advertising rows (plugin-manifest) —
    /// pure data over PM1's module, no interpreter and no host wake,
    /// so a no-plugins boot stays byte-identical (a missing dir scans
    /// silent-empty).
    fn plugins_boot_state(
        lua_host: &dropterm::core::lua_host::LuaHost,
    ) -> (
        Option<dropterm::core::lua_host::LuaHostHandle>,
        dropterm::core::tabs::TabTitleAsks,
        Vec<dropterm::core::keybinds::CommandRow>,
        Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
        dropterm::core::plugins_manifest::StoreValues,
    ) {
        // Every session stands the bus and scans (panel-bands
        // decision 11): the binary's embedded plugins are plugins
        // too, so the gate on the plugins dir standing is gone. The
        // host stays lazy at its own level: the first pump's startup
        // mark is its first work item. The tab-title asks take no
        // boot arm of their own: the mark's load delivers the
        // provider sync, whose arrival asks (ruling 14).
        let lua_bus = Some(lua_host.handle());
        let asks = dropterm::core::tabs::TabTitleAsks::default();
        let mut scan = dropterm::core::plugins_manifest::scan(lua_host.plugins_dir());
        dropterm::core::plugins_manifest::merge_embedded(&mut scan, lua_host.embedded());
        let plugin_manifests = scan.plugins;
        for line in &scan.logs {
            println!("dropterm: plugins: {line}");
        }
        // The advertising rows stand from boot: the declared set merged
        // over the empty runtime set — the initial state, not a change
        // event, so no registry log line rides it.
        let script_commands =
            merge_script_command_rows(&declared_command_rows_of(&plugin_manifests), Vec::new());
        // The settings store's launch read (plugin-manifest PM4):
        // tolerant, next-launch semantics — the file is read here and
        // pushed once at the first pump's mark, never watched. One
        // line when it carries values, the launch's observable step.
        let store_path = dropterm::core::config::store::store_dir()
            .join(dropterm::core::plugins_manifest::STORE_FILE_NAME);
        let (plugin_settings_values, store_logs) =
            dropterm::core::plugins_manifest::read_store(&store_path);
        for line in store_logs {
            println!("dropterm: plugins: {line}");
        }
        if !plugin_settings_values.is_empty() {
            let ids: Vec<&String> = plugin_settings_values.keys().collect();
            println!("dropterm: plugins: settings store loaded for {ids:?}");
        }
        (
            lua_bus,
            asks,
            script_commands,
            plugin_manifests,
            plugin_settings_values,
        )
    }

    /// The probe's granted-bounds slot, cloned into each measuring
    /// window this shell opens.
    // The layer-shell show's: Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn measured_slot(&self) -> Arc<Mutex<Option<(u32, u32)>>> {
        Arc::clone(&self.measured)
    }

    /// Publishes the machine's phase for the served-state mirror (the
    /// drainer reads it on its own tick and emits `PropertiesChanged`
    /// on the change).
    fn publish_phase(&self) {
        let phase = phase_of(&self.machine.state);
        if let Ok(mut published) = self.phase.lock() {
            *published = phase;
        }
    }

    /// Hands the shell the cell the dbus mirror reads `Edge` and
    /// `HAlign` from, and publishes the placement the shell holds now.
    fn serve_placement(&mut self, placement: &Arc<Mutex<Placement>>) {
        self.served_placement = Some(Arc::clone(placement));
        self.publish_placement();
    }

    /// Whether this session runs in window mode: a plain toplevel the
    /// desktop places (GNOME with the Shell extension, or X11), the
    /// verdict [`Self::plain_mode_inputs`] patches and
    /// [`Self::publish_placement`] pins on. The Settings window reads
    /// it to disable the two toggles window mode pins (owner ruling,
    /// 2026-11-29).
    #[cfg_attr(not(target_os = "linux"), allow(clippy::unused_self))]
    pub(crate) fn is_window_mode(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.mode.is_window_mode();
        #[cfg(not(target_os = "linux"))]
        false
    }

    /// Whether the running verdict is the Windows drop-down
    /// (windows-surface task 11): the Settings door's third way —
    /// P53 pins the panel alone there, the slide's switch free.
    /// Linux compiles the arm and never sees the verdict (its boot
    /// picks among the layer-shell and plain windows), and mac has
    /// no mode field at all — where `self` reads nothing.
    #[cfg_attr(target_os = "macos", allow(clippy::unused_self))]
    pub(crate) fn is_windows_drop_down(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        return matches!(self.mode, Verdict::Windows);
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        false
    }

    /// The two facts a cold boot already holds about the page, as
    /// `(verdict, asked)`.
    #[cfg(target_os = "linux")]
    fn shell_extension_facts(&self) -> (Verdict, bool) {
        (self.mode, self.config.gnome_extension_asked)
    }

    /// The wizard's facts, one pair per page (onboarding-wizard spec;
    /// the suggestions page's pair from onboarding-autocomplete; the
    /// plugins page's flag from onboarding-plugins): what a COSMIC
    /// binding summons, what the Shell said, the global `input_mode`,
    /// and the four settled flags.
    #[cfg(target_os = "linux")]
    pub(crate) fn onboarding_facts(&self) -> dropterm::core::onboarding::Facts {
        dropterm::core::onboarding::Facts {
            // Never false on Linux: the Windows arm of this fact
            // lives where `mode` lives (windows-boot P47 — the Linux
            // fn cannot see a Windows verdict).
            summon_askable: !matches!(self.mode, Verdict::Windows),
            #[cfg(target_os = "linux")]
            summon_bound: !self.settings.summon.display.is_empty(),
            // No summon key exists off Linux (windows-build, W8): the
            // wizard is never owed the summon page there.
            #[cfg(not(target_os = "linux"))]
            summon_bound: false,
            summon_settled: self.config.onboarding_dismissed,
            // R2: the page is askable only on a look's word in this
            // process, never on the flag — the drain records that word.
            extension_askable: self.extension_askable,
            extension_settled: self.config.gnome_extension_asked,
            // onboarding-autocomplete R5: the global mode read
            // shell-side; a profile's own pick is the profile's.
            suggestions_on: self.config.input_mode == InputMode::Rich,
            suggestions_settled: self.config.onboarding_autocomplete_settled,
            // onboarding-plugins R2, R4 (2026-12-01): the flag alone
            // decides the page, read shell-side so the model stays pure.
            plugins_settled: self.config.onboarding_plugins_settled,
            // windows-hotkey P58: the settled flag read shell-side.
            start_at_login_settled: self.config.onboarding_start_at_login_settled,
            // The platform's word (the spec's Amendments, 4): the
            // page is owed where the entry can exist and nowhere
            // else.
            #[cfg(target_os = "windows")]
            start_at_login_askable: true,
            #[cfg(not(target_os = "windows"))]
            start_at_login_askable: false,
        }
    }

    /// The family the terminal renders with (PA2,
    /// onboarding-autocomplete): the wizard's example line borrows it,
    /// so the sketch reads as it will at a prompt. The echo's font
    /// apply keeps it current.
    pub(crate) fn rendered_font_family(&self) -> &str {
        &self.rendered_font_family
    }

    /// The running build's plugins folder (onboarding-plugins R7,
    /// 2026-12-01; POPL3): the wizard's plugins page prints it, read
    /// from the live host so an installed build, a dev build, and a
    /// test rig each print their own. The shell reads the folder; the
    /// page only shortens and shows it.
    pub(crate) fn plugins_dir(&self) -> &std::path::Path {
        self.lua_host.plugins_dir()
    }

    /// Arms the wizard's extension page (onboarding-extension) and
    /// answers with the whole body of the look's thread, when this
    /// purpose needs one. A second look replaces the receiver, so an
    /// answer still in flight decides nothing.
    #[cfg(target_os = "linux")]
    fn shell_extension_look_to_run(
        &mut self,
        purpose: LookPurpose,
    ) -> Option<impl FnOnce() + Send + use<>> {
        let (mode, flag) = self.shell_extension_facts();
        // PE1: a replay look reads the key as unset — "Run setup
        // again" must offer the page after a Skip — so both the cheap
        // facts and the table consult without it. The verdict arms
        // still settle a replay.
        let asked = match purpose {
            LookPurpose::Boot => flag,
            LookPurpose::Replay => false,
        };
        if let Some(decided) = shell_extension::settled_without_the_shell(mode, asked) {
            println!(
                "dropterm: shell extension ask settled without the Shell: {}",
                shell_extension_line(decided)
            );
            return None;
        }
        let (answered, decisions) = std::sync::mpsc::channel();
        self.extension_page_decisions = decisions;
        let look = Arc::clone(&self.extension_page.look);
        Some(move || {
            let (seen, version_matches) = look();
            let decided = shell_extension::extension_decision(mode, asked, seen, version_matches);
            let _ = answered.send((purpose, decided));
        })
    }

    /// The wizard page's **Turn on** (onboarding-extension R4): the
    /// same call out of the process, one line over the seam. The seam
    /// makes its call on a thread of its own and logs what the Shell
    /// said; the page never waits on the Shell.
    pub(crate) fn switch_extension_on(&self) {
        (self.extension_page.switch_on)(shell_extension::uuid());
    }

    /// The standing wizard's view, if one does (PE2): the door an
    /// offer knocks on.
    #[cfg(target_os = "linux")]
    pub(crate) fn wizard_view(&self) -> Option<Entity<crate::onboarding::WizardView>> {
        self.wizard.as_ref().map(|wizard| wizard.view.clone())
    }

    /// Records the wizard now standing (PE2) and asks for the frame
    /// that mounts it: the render lays the popup over the terminal
    /// (onboarding-popup spec, R1). The keyboard handle is read here,
    /// at App level, where nothing leases the view. The close clears
    /// the record; this sets it.
    #[cfg(target_os = "linux")]
    pub(crate) fn record_wizard(
        &mut self,
        view: Entity<crate::onboarding::WizardView>,
        cx: &mut Context<Self>,
    ) {
        let focus = view.read(cx).focus_handle();
        self.wizard = Some(StandingWizard { view, focus });
        // A close's repair slot dies with the reopen, the Settings
        // reopen's rule: the popup's own claim holds the keyboard now.
        self.wizard_focus_repair = None;
        cx.notify();
    }

    /// Every wizard close's landing (onboarding-popup spec, R3): the
    /// header's close, Escape with no capture armed, the footer's
    /// Close, Finish, and a second opener's replacement, each through
    /// the view's one `Request::Close`. The wizard leaves and the
    /// page stays owed: nothing is written, nothing is hidden, and
    /// nothing is sent. The repair slot (keyboard rule 3) returns the
    /// keyboard to the popup beneath, Settings when it is showing,
    /// else the active pane; the handle outlives the view, so the
    /// pane's claim would never fire on its own.
    #[cfg(target_os = "linux")]
    pub(crate) fn close_wizard(&mut self, cx: &mut Context<Self>) {
        let Some(wizard) = self.wizard.take() else {
            return;
        };
        self.wizard_focus_repair = Some(wizard.focus);
        println!(
            "dropterm: setup wizard closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The card's open (about-popup spec, R1, PAB1): the view entity
    /// built with a close report that lands here. No window exists —
    /// the render mounts the card, the top popup of the seat.
    pub(crate) fn open_about(&mut self, cx: &mut Context<Self>) {
        if self.about.is_some() {
            return;
        }
        let shell = cx.entity();
        let about = cx.new(|cx| {
            crate::tray::AboutView::new(
                std::rc::Rc::new(move |_window: &mut Window, cx: &mut App| {
                    shell.update(cx, Shell::close_about);
                }),
                cx,
            )
        });
        self.about_focus = Some(about.read(cx).focus.clone());
        self.about = Some(about);
        // A close's repair slot dies with the reopen, the Settings
        // reopen's rule: the popup's own claim holds the keyboard now.
        self.about_focus_repair = None;
        cx.notify();
    }

    /// Every card close's landing (about-popup spec, R2): the header's
    /// close, Escape, and a scrim press, each through the view's one
    /// report. The card leaves and nothing is written, hidden, or sent.
    /// The repair slot (keyboard rule 3) returns the keyboard to the
    /// popup beneath — the wizard's, Settings when it is showing, else
    /// the active pane — on the close's own frame, the wizard close's
    /// rule. The close focuses nothing itself: on the scrim route a
    /// focus applied here did not hold, and the departed handle kept
    /// the keyboard until the slot moved it.
    pub(crate) fn close_about(&mut self, cx: &mut Context<Self>) {
        if self.about.take().is_none() {
            return;
        }
        self.about_focus_repair = self.about_focus.take();
        println!(
            "dropterm: about card closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// Applies what the look's thread decided about the page
    /// (onboarding-extension): the thread only decides, and the
    /// decision is applied here, where a settings write and a queued
    /// window open both have the context they need.
    /// The tray's activations, mapped onto the verb queue's own
    /// actions: a tray Toggle rides the debounced funnel, a tray Quit
    /// the bypassing peel, and About arrives as the card's open
    /// action. A Toggle the click's own focus loss already
    /// satisfied is swallowed (only the tray's — a click on the icon
    /// unfocuses the surface, a forwarded verb never does).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn drain_tray_actions(
        &mut self,
        cx: &mut Context<Self>,
        actions: &mut Vec<Action>,
        tab_verbs: &mut Vec<cli::Action>,
    ) {
        while let Ok(action) = self.tray_actions.try_recv() {
            if let Some(verb) = tray_verb(action) {
                if matches!(verb, cli::Action::Toggle)
                    && tray_toggle_swallowed(
                        &self.machine.state,
                        self.focus_loss_hide_at,
                        Instant::now(),
                    )
                {
                    println!(
                        "dropterm: tray toggle swallowed — the same click's focus loss \
                         already hid the surface at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    continue;
                }
                self.dispatch(cx, verb, actions, tab_verbs);
            } else {
                // The tray's About (about-popup spec, R3): a hidden or
                // hiding terminal is shown first — the show half every
                // tab-facing verb rides — then the card opens over it.
                // A showing terminal gains the card alone.
                if matches!(
                    self.machine.state,
                    SurfaceState::Hidden | SurfaceState::Hiding(_)
                ) {
                    self.show_intent(cx, actions);
                }
                println!(
                    "dropterm: tray about -> the card at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                // The tray is SNI on Linux and the notification area
                // on Windows; on mac the receiver drains empty and
                // this arm never runs.
                #[cfg(any(target_os = "linux", target_os = "windows"))]
                actions.push(Action::OpenAbout);
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn drain_extension_page_decisions(&mut self, actions: &mut Vec<Action>) {
        let decisions: Vec<_> = self.extension_page_decisions.try_iter().collect();
        for (purpose, decision) in decisions {
            println!(
                "dropterm: shell extension ask: {}",
                shell_extension_line(decision)
            );
            match decision {
                shell_extension::Decision::Offer => {
                    // The Shell's word, recorded for the model's facts
                    // (R2): the page is askable in this process.
                    self.extension_askable = true;
                    match (purpose, self.wizard.is_some()) {
                        // The page joins the standing wizard (R6); a
                        // boot look with none standing opens the wizard
                        // on the page (it is owed by construction).
                        (_, true) | (LookPurpose::Boot, false) => {
                            actions.push(Action::OfferExtensionPage);
                        }
                        // A replay look with none standing: a closed
                        // wizard does not reopen (assumption 2).
                        (LookPurpose::Replay, false) => {}
                    }
                }
                shell_extension::Decision::Retire(_) => self.settle_shell_extension_page(),
                shell_extension::Decision::Skip(_) => {}
            }
        }
    }

    /// Retires the question by writing the key.
    fn settle_shell_extension_page(&mut self) {
        // The shell's own copy flips at once, so nothing in this run
        // consults the Shell about the question a second time; the
        // file echo later confirms it from disk.
        self.config.gnome_extension_asked = true;
        self.write_settings(&dropterm::core::settings::PlannedWrite::GnomeExtensionAsked(true));
    }

    /// The followers of a swapped-in config (the served placement's
    /// `Edge`/`HAlign` on the bus, the context menu's rows, and the
    /// scope map a profile edit may have changed): one call after
    /// `apply_config_reload` lands the config.
    fn after_config_swap(&mut self) {
        self.publish_placement();
        self.note_menu_rows();
        // A profile edit holds from the next dispatch: the swap is
        // the moment the live profiles change, so the map crosses
        // here instead of waiting for the tick.
        self.sync_tab_scopes();
    }

    /// Publishes the config's placement for the served-state mirror,
    /// as [`Self::publish_phase`] does the phase: the mirror emits
    /// each property's `PropertiesChanged` only on a real change.
    fn publish_placement(&self) {
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut placement = Placement::from_config(&self.config);
        // Window mode's served pin (owner ruling, 2026-11-29): the
        // GNOME walk saw no animation, so the slide is not supported
        // there and the toggle reads off whatever the configuration
        // asks — as the app's own slide does in
        // [`Self::plain_mode_inputs`]. The extension answers a false
        // toggle with an instant show or hide, GNOME's own effect
        // skipped with it.
        #[cfg(target_os = "linux")]
        if self.mode.is_window_mode() {
            placement.slide_animation = false;
        }
        if let Some(published) = &self.served_placement
            && let Ok(mut published) = published.lock()
        {
            *published = placement;
        }
    }

    /// Queues a verb for the tick's dispatch from a callback that has
    /// the shell but no `Context` for it.
    fn queue_verb(&mut self, verb: cli::Action) {
        self.queued_verbs.push(verb);
    }

    /// The mouse dispatch's queued window actions (the drag edge),
    /// handed to pump's returned actions — the tick's App-level
    /// apply point, outside any input dispatch. Logged so a walk
    /// sees the deferral working.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn take_deferred_actions(&mut self) -> Vec<Action> {
        let actions = std::mem::take(&mut self.deferred_actions);
        if !actions.is_empty() {
            println!(
                "dropterm: {} deferred window action(s) -> the tick's apply at +{}ms",
                actions.len(),
                self.boot.elapsed().as_millis()
            );
        }
        actions
    }

    /// The slide clock's parking tick: the machine parks finished
    /// slides (an `In` slide rides every shown surface until it parks,
    /// and an unparked slide would block reshapes and drags by the
    /// decision layer's own guards); an `Out` slide's park is the
    /// destroy that lands the hide. The completion destroy is a state
    /// change the served mirror must see: Hiding became Hidden with no
    /// verb anywhere in the path. Diagnostic: the `DROPTERM_SLIDE_DEBUG`
    /// park line anchors the destroy instant against the animator's
    /// last frame.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn slide_park_tick(&mut self, actions: &mut Vec<Action>) {
        let parked_epoch = self.machine.slide.as_ref().map(|p| p.epoch);
        let slide_intents = self.machine.decide_slide_tick();
        if slide_intents.is_empty() {
            return;
        }
        if let (Some(epoch), true) = (
            parked_epoch,
            std::env::var_os("DROPTERM_SLIDE_DEBUG").is_some(),
        ) {
            println!(
                "dropterm: slide park e{epoch} +{}ms — destroy",
                self.boot.elapsed().as_millis()
            );
        }
        self.execute_into(slide_intents, actions);
        self.publish_phase();
    }

    /// One pump: drains the forwarded verbs and the measuring slot
    /// through the decision layer, executing every intent into
    /// actions — pure decision work, no window touched. The tick
    /// applies the returned actions at App level: opening a window
    /// draws its root synchronously, and drawing the Shell while this
    /// entity is mid-update panics ("already being updated" — the
    /// first walk's lesson, made structural).
    /// The activation loss's focus-loss decision (the config gate
    /// plus the machine's focus latch — only a `LayerFocused`-class
    /// GAINED ever armed it), then the hide funnel when it fires.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn focus_loss_tick(&mut self, actions: &mut Vec<Action>) {
        if !self.focus_lost {
            return;
        }
        self.focus_lost = false;
        if let SurfaceState::Shown(handle) = self.machine.state
            && dropterm::core::surface_lifecycle::layer_unfocused_acts_on(
                &self.machine.state,
                handle,
            )
        {
            let (report_unfocus, hide) = self.machine.decide_focus_loss(self.inputs);
            println!(
                "dropterm: activation lost while shown -> focus-loss decision \
                 (report_unfocus={report_unfocus}, hide={hide}) at +{}ms",
                self.boot.elapsed().as_millis()
            );
            if hide {
                // Stamped for the tray-click fix: the tray Toggle
                // that can follow this hide within the same click
                // consults the timestamp ([`tray_toggle_swallowed`]).
                self.focus_loss_hide_at = Some(Instant::now());
                let intents = self.machine.decide_hide(self.inputs);
                self.execute_into(intents, actions);
            }
        }
    }

    /// The rail row's press (panel-slot PS3): the registry is the
    /// truth about who answers — a registered view's press routes
    /// its slot-event, a reloaded-away view's press costs one line
    /// and nothing else.
    fn panel_row_pressed(&self, view_id: &str, row_id: &str) {
        match self.panel_rail.press_event(view_id, row_id) {
            Some(event) => self.emit_slot_event(&event),
            None => println!(
                "dropterm: plugins: panel press dropped: view '{view_id}' is not registered"
            ),
        }
    }

    /// The rail's one cadence (panel-slot): the requery decision
    /// fires the ask at the tick's App-level point, the send itself
    /// the shell's (never blocking). The decision reads whether the
    /// drop-down is shown (a measuring surface is not shown) and the
    /// status mirror (panel-bands rulings 20 and 28).
    fn panel_ask_tick(&mut self) {
        let now = std::time::Instant::now();
        let shown = matches!(self.machine.state, SurfaceState::Shown(_));
        if let Some(token) = self
            .panel_rail
            .requery_due(now, shown, Some(&self.status_mirror))
        {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::PanelAsk {
                    token,
                    views: self.panel_rail.due_views(),
                    mirror: self.status_mirror.clone(),
                });
        }
    }

    /// The rail's field pass (panel-controls spec), at the head of
    /// `Shell::render` where a window exists: the ledger plans over
    /// the rail's content and the inputs follow, the dialog mount's
    /// own shape (entities built here, no other shell state touched).
    /// A built input is seeded with the plan's text and hinted, and
    /// its subscription sends each change and each Enter to the host;
    /// an applied one takes the script's text through `set_value`,
    /// which emits no change, so a script's set never reaches the
    /// owner as the user's typing; a dropped one takes its text with
    /// it. A dropped input
    /// owes no keyboard repair: its handle dies with it, and the
    /// toolkit blurs a window whose focused handle dropped.
    fn mount_panel_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The keyboard repair (panel-controls spec): a focused field
        // whose view does not paint this frame hands the keyboard on.
        // Its input stands on and the pane's claim defers to any
        // holder, so nothing else would take the keyboard from it.
        // The field keeps its text.
        let focused_view = window.focused(cx).and_then(|focused| {
            self.panel_inputs
                .iter()
                .find(|(_, input)| input.state.read(cx).focus_handle(cx) == focused)
                .map(|(key, _)| key.view.clone())
        });
        if focused_view
            .as_deref()
            .is_some_and(|view| !self.view_paints(view))
        {
            self.release_field_keyboard(window, cx);
        }
        let fields = self.panel_rail.fields();
        let plan = self
            .panel_fields
            .plan(&fields, |key| self.panel_inputs.contains_key(key));
        if plan == FieldPlan::default() {
            return;
        }
        self.panel_fields.apply(&plan);
        self.panel_inputs.retain(|key, _| !plan.drop.contains(key));
        for change in &plan.build {
            let state = cx.new(|cx| {
                let mut state = InputState::new(window, cx).default_value(change.text.clone());
                if let Some(placeholder) = &change.placeholder {
                    state = state.placeholder(placeholder.clone());
                }
                state
            });
            let key = change.key.clone();
            let events = cx.subscribe(&state, move |shell, state, event: &InputEvent, cx| {
                match event {
                    // A change keeps the ledger current and reaches
                    // the owner as `input:change`; the host coalesces
                    // a burst into the newest text.
                    InputEvent::Change => {
                        let text = state.read(cx).value().to_string();
                        shell.panel_fields.note_typed(&key, text.clone());
                        shell
                            .lua_host
                            .panel_input(&key.view, &key.field, text, false);
                    }
                    // Enter reaches the owner as `input:submit` with
                    // the whole text, and moves no focus.
                    InputEvent::PressEnter { .. } => {
                        let text = state.read(cx).value().to_string();
                        shell
                            .lua_host
                            .panel_input(&key.view, &key.field, text, true);
                    }
                    InputEvent::Focus | InputEvent::Blur => {}
                }
            });
            self.panel_inputs.insert(
                change.key.clone(),
                PanelInput {
                    state,
                    _events: events,
                },
            );
        }
        for change in &plan.apply {
            if let Some(input) = self.panel_inputs.get(&change.key) {
                input.state.update(cx, |state, cx| {
                    state.set_value(change.text.clone(), window, cx);
                });
            }
        }
        for (key, placeholder) in &plan.hint {
            if let Some(input) = self.panel_inputs.get(key) {
                input.state.update(cx, |state, cx| {
                    state.set_placeholder(placeholder.clone().unwrap_or_default(), window, cx);
                });
            }
        }
    }

    /// Whether a view's section paints this frame (panel-controls
    /// spec): its own rail's gate on, the view among that rail's
    /// resolver sections, and content to paint. Each rail's gate and
    /// list are its own (left-rail spec). The paint's own three
    /// conditions, read by the keyboard repair.
    fn view_paints(&self, view: &str) -> bool {
        let has_content = self.panel_rail.has_content(view);
        // A floating member paints in its window whatever the rail's
        // gate and the user's list say (ruling 17), so a focused field
        // in it keeps the keyboard.
        if self
            .panel_of_view(view)
            .is_some_and(|panel| self.floating.floats(panel))
        {
            return has_content;
        }
        // A view seated in the strip or a band paints in neither rail.
        let Some(seat) = self.panel_rail.seat_of(view) else {
            return false;
        };
        let views = self.panel_rail.views_on(seat);
        let order = self.rail_order(&views, &self.output_channels, seat);
        self.rail_gate(seat)
            && self
                .rail_sections(&order)
                .any(|section| matches!(section, RailSectionRef::View(id) if id == view))
            && has_content
    }

    /// Tab's rule for one rail field (panel-controls spec): the
    /// keyboard moves to the view's next field in row order, or the
    /// previous when `backward` is set, wrapping at both ends. A
    /// view's only field keeps the keyboard; an id the view no longer
    /// holds moves nothing.
    fn move_panel_field_focus(
        &mut self,
        key: &FieldKey,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self
            .panel_rail
            .tab_neighbour(&key.view, &key.field, backward)
        else {
            return;
        };
        let next = FieldKey {
            view: key.view.clone(),
            field: target.to_owned(),
        };
        if let Some(input) = self.panel_inputs.get(&next) {
            input.state.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    /// Hand the keyboard off the rail's fields to the active pane, or
    /// blur where no pane stands (panel-controls spec). Escape calls
    /// it, and so does the pass for a field whose view stopped
    /// painting. A dropped input needs none of it: its handle dies
    /// with it, and the toolkit blurs a window whose focused handle
    /// dropped.
    fn release_field_keyboard(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_pane() {
            Some(pane) => pane.read(cx).focus_handle().focus(window, cx),
            None => window.blur(cx),
        }
    }

    /// The summon key's fired events (macos-hotkey mh-3), drained
    /// beside the verbs: every event is one press of the standing
    /// chord (the manager holds only ours), and each maps onto the
    /// same dispatch funnel the forwarded verb uses — no parallel
    /// show/hide path exists to drift. Each press toggles, so a
    /// fast double-press hides again exactly as the user means it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn hotkey_fire_tick(
        &mut self,
        cx: &mut Context<Self>,
        actions: &mut Vec<Action>,
        tab_verbs: &mut Vec<cli::Action>,
    ) {
        let Some(events) = &self.hotkey_events else {
            return;
        };
        let mut fired = 0;
        while events.try_recv().is_ok() {
            fired += 1;
        }
        for _ in 0..fired {
            println!("dropterm: the summon key fired -> toggle");
            self.dispatch(cx, cli::Action::Toggle, actions, tab_verbs);
        }
    }

    /// The startup mark (plugin-manifest spec): the first painted
    /// frame's pump is the anchor — boot-to-frame milliseconds, the
    /// 50 ms window's measure, sent once and in every session
    /// (panel-bands decision 11 ended the plugins-dir gate on the
    /// bus; the bus always stands). The mark is the host's first
    /// work item, so `on_startup_finished` plugins load past this
    /// point in either direction of the ruled branch. Whatever the
    /// mark's loads must already find in the host crosses before this
    /// call: the scope map's push in [`Self::pump`], the settings push
    /// inside.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn send_startup_mark(&mut self) {
        if self.lua_bus.is_some() && !self.startup_marked {
            self.startup_marked = true;
            // The settings push rides the mark's guard (plugin-manifest
            // PM4): the values cross first, so the mark's own loads —
            // an `on_startup` handler's first dispatch included —
            // resolve against them.
            self.push_plugin_settings();
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark {
                    elapsed_ms: u64::try_from(self.boot.elapsed().as_millis()).unwrap_or(u64::MAX),
                });
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn pump(&mut self, cx: &mut Context<Self>) -> Pumped {
        let slide_before = self.machine.slide.map(|playing| playing.epoch);
        self.tick_mem_watch(cx);
        self.tick_system_mode();
        // The mouse dispatch's queued window actions (the drag edge)
        // apply here first — the tick's App-level point, outside any
        // input dispatch.
        let mut actions = self.take_deferred_actions();
        let mut exited = Vec::new();
        let mut tab_verbs = Vec::new();
        // The startup action applies once, on the first pump — the
        // fleet stands by then (restore included), so a first-launch
        // `new-tab` opens beside restored tabs, and the bare launch's
        // default Toggle shows the overlay, exactly the libcosmic
        // init's `debounced_toggle(startup)` (the checklist's
        // first-launch row).
        if let Some(startup) = self.pending_startup.take() {
            println!(
                "dropterm: startup action {startup} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            self.dispatch(cx, startup, &mut actions, &mut tab_verbs);
        }
        // The scope map's push, ahead of the mark (the host's first
        // per-tab dispatches) and so of the drain: a restored session's
        // scoped tabs are scoped before the first event. Change-gated.
        self.sync_tab_scopes();
        self.send_startup_mark();
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            while let Ok(action) = self.verbs.try_recv() {
                self.dispatch(cx, action, &mut actions, &mut tab_verbs);
            }
        }
        // The summon key's fired events (macos-hotkey mh-3), drained
        // beside the verbs.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.hotkey_fire_tick(cx, &mut actions, &mut tab_verbs);
        // The tray's polled events (windows-desktop, P69): the
        // crate's two channels drain into the shell's own tray
        // channel here, one line beside the mac hotkey's, so their
        // actions ride `drain_tray_actions`'s one funnel below.
        #[cfg(target_os = "windows")]
        crate::tray::poll_windows();
        // The tray's activations (tray Task T3), drained beside the
        // verbs: each maps onto the verb queue's own action, so a
        // tray Toggle rides the debounced funnel and a tray Quit the
        // bypassing peel — one dispatch path, two arrival wires. About
        // is not a verb: it arrives as the card's open action, applied
        // at the tick's App-level point (about-popup spec, R1; the
        // `apply_action` region's rule). A Toggle the
        // click's own focus loss already satisfied is swallowed
        // (only the tray's — a click on the icon unfocuses the
        // surface, a forwarded verb never does).
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        self.drain_tray_actions(cx, &mut actions, &mut tab_verbs);
        #[cfg(target_os = "linux")]
        self.drain_extension_page_decisions(&mut actions);
        // The window manager's close request (the plain strategy's X
        // button): the window's close hook queues it at whatever moment
        // it arrives, and it dispatches here so it rides the same
        // debounced hide funnel a forwarded `hide` does.
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            for verb in std::mem::take(&mut self.queued_verbs) {
                self.dispatch(cx, verb, &mut actions, &mut tab_verbs);
            }
        }
        // The panes' handed-up signals: one drain (repeat Hide sends
        // coalesce — a second hide on a hidden surface decides
        // nothing), the Hide actions run through the machine's hide
        // funnel exactly like the verb's.
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            while let Ok(signal) = self.pane_signals.try_recv() {
                self.apply_pane_signal(signal, cx, &mut actions, &mut exited);
            }
        }
        // The Lua host's outbound stream (lua-host Task L4): one
        // try_recv drain beside the tray/pane channels — the log
        // lines sink to println, the surface every other dropterm:
        // line already uses, and the segment replies land in the
        // shell's live state (status-segments spec, task SG2). Either
        // way the drain never blocks; try_recv on the tick is the
        // pty-test-gate pin: no waker ever crosses the host thread
        // into the foreground executor's pump.
        // The queued focus flips ride the same apply point (EH2),
        // forwarded before the drain so a handler's own print lands
        // in this tick's drain.
        self.forward_lua_focus_flips();
        // The dialog's focus escape (dialog-slot): the dialog's own
        // render latched it, the pump closes — the seat and the
        // repair, never a render-time state change (sr-1). The close
        // is the kind's dismissal, as Escape and the scrim's press
        // are: it emits, where no sink runs to.
        let escaped = self
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.read(cx).focus_escaped());
        if escaped {
            if let Some(event) = self.dialog_dismiss.take() {
                self.emit_slot_event(&event);
            }
            if self.close_dialog_quiet() {
                cx.notify();
            }
        }
        self.drain_lua_host(cx);
        // The watcher's shell-side wake (plugin-manifest): the same
        // notify burst that queued the host's Reload re-merges the
        // advertising rows. One rescan per burst — the scan reads
        // current disk, so every queued follower is redundant (the
        // Reload arm's own fold rule).
        if self.manifest_wake.try_recv().is_ok() {
            while self.manifest_wake.try_recv().is_ok() {}
            self.rescan_manifests(cx);
        }
        self.panel_ask_tick();
        let granted = self.measured.lock().map_or(None, |mut slot| slot.take());
        if let Some(output) = granted {
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            self.measured(output, &mut actions);
        }
        // An activation loss while shown: the focus-loss decision
        // (the config gate plus the machine's focus latch), the hide
        // funnel when it fires.
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        self.focus_loss_tick(&mut actions);
        // The slide clock: parking finished slides is the machine's
        // own truth (an `In` slide rides every shown surface until it
        // parks, and an unparked slide would block reshapes and drags
        // by the decision layer's own guards). The animated
        // translation of an `Out` slide is task 3's; the clock is
        // this shell's to tick.
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        self.slide_park_tick(&mut actions);
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        self.drag_walk_step(&mut actions);
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        self.drain_config_changes(&mut actions);
        let timer_quit = match self.exit_at {
            Some(deadline) if Instant::now() >= deadline => {
                println!(
                    "dropterm: exit timer fired at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                true
            }
            _ => false,
        };
        let quit = self.quit_at.is_some() || timer_quit;
        // The fleet's size, published for the dbus mirror's
        // `TabCount` (py-5): one write per pump, the mirror's poller
        // derives and emits on the real flip.
        if let Ok(mut count) = self.tab_count.lock() {
            *count = u32::try_from(self.tabs.records().len()).unwrap_or(u32::MAX);
        }
        self.ask_slide_frame(slide_before, cx);
        Pumped {
            actions,
            exited,
            tab_verbs,
            quit,
        }
    }

    /// The frame a slide needs to mount its animation element, asked
    /// for when this pump started or re-targeted one (`slide_before` is
    /// the live slide's epoch at the pump's entry). The element exists
    /// only once `render` runs with a live slide, and nothing else asks
    /// for that frame: an out-slide returns no intent, so no window
    /// action draws it, and the tick notifies only on the flips its own
    /// passes decide. Without the ask the slide's clock runs from the
    /// decision while the drawer stands still, then jumps to a
    /// mid-slide pose at the next unrelated notify, or never moves
    /// before the park pass destroys it. A parked slide asks nothing:
    /// the resting pose is painted already and the element unmounts on
    /// whatever frame comes next.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn ask_slide_frame(&self, slide_before: Option<u64>, cx: &mut Context<Self>) {
        if self
            .machine
            .slide
            .is_some_and(|playing| Some(playing.epoch) != slide_before)
        {
            cx.notify();
        }
    }

    /// One pane-signal arm of [`Shell::pump`]'s drain: the hide, the
    /// exits, and the paste family's three verdicts — the image
    /// paste's ledger row, the text paste's panel clearance, and the
    /// refusal's verdict chip.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn apply_pane_signal(
        &mut self,
        signal: view::PaneSignal,
        cx: &mut Context<Self>,
        actions: &mut Vec<Action>,
        exited: &mut Vec<TabId>,
    ) {
        match signal {
            view::PaneSignal::Hide => {
                println!(
                    "dropterm: pane hide action -> the hide funnel at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                self.dump_visible_grid("pane-hide", cx);
                // The hide takes the window with it: every pane's
                // hover dies here, so no pane wakes with a stale
                // underline (or a stale tooltip anchor) when the tab
                // fleet next shows.
                for pane in self.panes.values() {
                    pane.update(cx, TerminalPane::clear_hover);
                }
                let intents = self.machine.decide_hide(self.inputs);
                self.execute_into(intents, actions);
            }
            view::PaneSignal::LinkHover(id, link) => {
                // The hover forward (clickable-text spec, link-hooks
                // Task 4): sent only while some loaded plugin declares
                // `link-watch`, the clipboard watch's gate read off
                // the live scan. Without a watcher the hover sends
                // nothing, logs nothing per motion, and a dormant
                // host stays asleep.
                if !dropterm::core::plugins_manifest::link_watchers(&self.plugin_manifests)
                    .is_empty()
                {
                    self.lua_host
                        .send(dropterm::core::lua_host::HostCommand::LinkHover { tab: id.0, link });
                }
            }
            view::PaneSignal::OpenLink(id, hit) => {
                // One log line and nothing else: asking the plugins
                // and settling once is link-open Task 4's door.
                println!(
                    "dropterm: pane {id:?} open link {} at +{}ms",
                    hit.url,
                    self.boot.elapsed().as_millis()
                );
            }
            view::PaneSignal::Exited(id) => {
                // A shell exit closes its tab ungated (never the
                // confirm gate); the close touches panes and may
                // respawn, so it applies at the tick's App-level
                // point like every window-adjacent action.
                println!(
                    "dropterm: pane {id:?} exited -> closing its tab at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                exited.push(id);
            }
            view::PaneSignal::ImagePasted(id, path, bytes) => {
                self.note_pasted_image(id, path, &bytes, cx);
            }
            view::PaneSignal::TextPasted => {
                // The covering report's other half: a keyboard
                // text paste lands under the same veil an image
                // path does (the pane holds the keyboard while
                // the panel stands), and its trace deserves the
                // same clearance — the panel yields, no row.
                println!(
                    "dropterm: text paste landed -> a standing panel yields at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                self.paste_landed(cx);
            }
            view::PaneSignal::PasteRefused(refusal) => {
                // The paste verdict (the audit's F7): the band's
                // flash channel narrates the refusal for its 3 s
                // window; the log warn already fired at the read.
                println!("dropterm: paste refused ({refusal:?}) -> the band's verdict chip");
                self.paste_refusal = Some((refusal, Instant::now() + STATUS_REFUSAL_FLASH));
            }
        }
    }

    /// One tick of the drag-walk driver: the trailing apply first (a
    /// position the cadence gate skipped lands here), then one fed
    /// position — only while the grab-bar guard holds (shown, at
    /// rest) — and the settle release a beat after the last position.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn drag_walk_step(&mut self, actions: &mut Vec<Action>) {
        // The rail width drag's trailing fire (rail-resize spec): a
        // position the cadence gate skipped lands here, the tick
        // being the shell's only timer. The window width comes from
        // the slot — the tick keeps no window.
        if self.rail_drag.is_some() {
            let edge = {
                let armed = self.rail_drag.as_ref().expect("checked armed above");
                armed.edge
            };
            let container = match edge {
                RailEdge::Right => &mut self.rail,
                RailEdge::Left => &mut self.left_rail,
            };
            if let PanelContainer::Edge(rail) = container
                && let Some(applied) = rail_drag_trailing(&mut self.rail_drag, rail, Instant::now())
            {
                println!(
                    "dropterm: rail drag trailing applied width={applied}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
        }
        if self.machine.drag.is_some() {
            let trailing = self.machine.drag_trailing(Instant::now(), self.inputs);
            if let Some(applied) = trailing.applied {
                println!(
                    "dropterm: drag walk trailing apply landed target={applied}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            self.execute_into(trailing.intents, actions);
        }
        let at_rest = grab_bar_at_rest(&self.machine);
        if at_rest && let Some(pointer_y) = self.drag_walk.pop_front() {
            println!(
                "dropterm: drag walk move pointer_y={pointer_y:.0} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            let outcome = self
                .machine
                .drag_move(pointer_y, Instant::now(), self.inputs);
            if let Some(target) = outcome.applied {
                println!(
                    "dropterm: drag walk cadence applied target={target}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            self.execute_into(outcome.intents, actions);
            if self.drag_walk.is_empty() && self.drag_release_at.is_none() {
                // A beat after the last move: the release settle.
                self.drag_release_at = Some(Instant::now() + Duration::from_millis(300));
            }
        }
        if let Some(when) = self.drag_release_at
            && Instant::now() >= when
        {
            self.drag_release_at = None;
            let (intents, settled, write) = self.machine.drag_release(self.inputs);
            println!(
                "dropterm: drag walk release settled at {}% at +{}ms",
                settled.height_percent,
                self.boot.elapsed().as_millis()
            );
            if let Some(percent) = write {
                // The persist itself is the config-write slice's;
                // the walk logs the decision the libcosmic app would
                // write.
                println!(
                    "dropterm: drag settle would persist height_percent={percent} \
                     (persistence arrives with the config-write slice)"
                );
            }
            self.inputs.geometry = settled;
            self.execute_into(intents, actions);
        }
    }

    /// The real drag edge's press (the grab-bar port): a left press
    /// on the free-edge strip arms the machine's drag at the
    /// pointer's window y — the walk's synthetic arm, fed a real
    /// event. The guard is the walk's own: shown, at rest.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(crate) fn drag_edge_press(&mut self, pointer_y: f32, actions: &mut Vec<Action>) {
        if !grab_bar_at_rest(&self.machine) {
            return;
        }
        println!(
            "dropterm: drag edge press pointer_y={pointer_y:.0} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        let outcome = self
            .machine
            .drag_move(pointer_y, Instant::now(), self.inputs);
        self.execute_into(outcome.intents, actions);
    }

    /// The drag edge's live move: only while the machine holds the
    /// drag (a move with no press arming does nothing) — the
    /// cadence-gated applies and the trailing timer ride the same
    /// machinery the walk drove. `button_held` is the move's own
    /// button state: a move holding none cannot belong to a held
    /// drag, so it ends the drag — the release settles, whatever
    /// became of the release's own event.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(crate) fn drag_edge_move(
        &mut self,
        pointer_y: f32,
        button_held: bool,
        actions: &mut Vec<Action>,
    ) {
        if self.machine.drag.is_none() {
            return;
        }
        // A drag cannot outlive its button (the 2026-11-30 mac stuck
        // drag's lesson): the release once had one road, the MouseUp
        // event, and a drag that lost it stayed armed for good, the
        // height following the pointer. Every backend reports the
        // held button on each move — mac's dragged/moved event
        // split, Wayland's and X11's button state — so a move holding
        // none settles the drag here, at the last position the
        // pointer stood with the button down.
        if !button_held {
            println!(
                "dropterm: drag release recovered — a move with no button held reached an \
                 armed drag; settling at the last held position at +{}ms",
                self.boot.elapsed().as_millis()
            );
            self.drag_edge_release(actions);
            return;
        }
        // The mac degraded drag (macos-surface ms-5's ruling, the
        // open question's documented fallback): `setContentSize:`
        // keeps the bottom-left corner, so a live height apply at
        // the top edge walks the drawer off its anchor — and a
        // top-anchored height change recreates anyway (one swap per
        // apply is no cadence at all). Moves track the pointer
        // through the machine's pure tracking; the release settles
        // once, exactly as a live drag's would have.
        #[cfg(target_os = "macos")]
        {
            self.machine.drag_pointer(pointer_y);
        }
        // Linux and Windows: the live cadence — Windows riding its
        // task 8 rule (every shape one in-place `SetBounds`, nothing
        // recreates), the W19 ruling the window drags like Wayland.
        #[cfg(not(target_os = "macos"))]
        {
            let outcome = self
                .machine
                .drag_move(pointer_y, Instant::now(), self.inputs);
            if let Some(target) = outcome.applied {
                println!(
                    "dropterm: drag edge applied target={target}px at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            self.execute_into(outcome.intents, actions);
        }
        #[cfg(target_os = "macos")]
        let _ = actions;
    }

    /// The drag edge's release — the settle: the dragged pixels
    /// quantize to a whole percent once, and a changed percent
    /// persists through the one write path (the walk logged this
    /// decision as "would persist" until the config-write slice
    /// landed; the real edge rides the slice).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(crate) fn drag_edge_release(&mut self, actions: &mut Vec<Action>) {
        if self.machine.drag.is_none() {
            return;
        }
        let (intents, settled, write) = self.machine.drag_release(self.inputs);
        println!(
            "dropterm: drag edge release settled at {}% at +{}ms",
            settled.height_percent,
            self.boot.elapsed().as_millis()
        );
        if let Some(percent) = write {
            self.write_settings(&dropterm::core::settings::PlannedWrite::HeightPercent(
                percent,
            ));
        }
        self.inputs.geometry = settled;
        self.execute_into(intents, actions);
    }

    /// The rail width drag's press (rail-resize spec): a left press
    /// on a rail's strip arms the slot's drag anchored at the rail's
    /// standing width — the arming apply is that width, so the press
    /// itself moves nothing; the moves carry the travel. The strip
    /// exists only while its rail paints, so no gate guards here,
    /// and a press while a drag stands hands over to it (one
    /// pointer, one drag).
    pub(crate) fn rail_drag_press(&mut self, edge: RailEdge, pointer_x: f32, window_width: f32) {
        if self.rail_drag.is_some() {
            return;
        }
        println!(
            "dropterm: rail drag press edge={edge:?} pointer_x={pointer_x:.0} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        let container = match edge {
            RailEdge::Right => &mut self.rail,
            RailEdge::Left => &mut self.left_rail,
        };
        if let PanelContainer::Edge(rail) = container {
            rail_drag_move(
                &mut self.rail_drag,
                rail,
                edge,
                pointer_x,
                Instant::now(),
                window_width,
            );
        }
    }

    /// The rail width drag's live move (rail-resize spec): only
    /// while the slot holds the drag, the cadence-gated applies
    /// riding the same machinery the model tests drove. The button
    /// rule is the height drag's own: a move holding none cannot
    /// belong to a held drag, so it ends it — the release settles at
    /// the last held position.
    pub(crate) fn rail_drag_move_handler(
        &mut self,
        pointer_x: f32,
        button_held: bool,
        window_width: f32,
    ) {
        if self.rail_drag.is_none() {
            return;
        }
        if !button_held {
            println!(
                "dropterm: rail drag release recovered — a move with no button held reached an \
                 armed drag; settling at the last held position at +{}ms",
                self.boot.elapsed().as_millis()
            );
            self.rail_drag_release();
            return;
        }
        let edge = {
            let armed = self.rail_drag.as_ref().expect("checked armed above");
            armed.edge
        };
        let container = match edge {
            RailEdge::Right => &mut self.rail,
            RailEdge::Left => &mut self.left_rail,
        };
        if let PanelContainer::Edge(rail) = container
            && let Some(width) = rail_drag_move(
                &mut self.rail_drag,
                rail,
                edge,
                pointer_x,
                Instant::now(),
                window_width,
            )
        {
            println!(
                "dropterm: rail drag applied width={width}px at +{}ms",
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The rail width drag's release — the settle (rail-resize
    /// spec): the dragged pixels settle whole, a changed width
    /// persists through the one write path under its rail's key
    /// (write-only-if-changed), and a release with nothing armed
    /// does nothing.
    pub(crate) fn rail_drag_release(&mut self) {
        let Some(armed) = self.rail_drag.as_ref() else {
            return;
        };
        let (edge, window_width) = (armed.edge, armed.window_width);
        let container = match edge {
            RailEdge::Right => &mut self.rail,
            RailEdge::Left => &mut self.left_rail,
        };
        let PanelContainer::Edge(rail) = container else {
            return;
        };
        let config_px = match edge {
            RailEdge::Right => self.config.panel_rail_width_px,
            RailEdge::Left => self.config.left_rail_width_px,
        };
        let write = rail_drag_settle(&mut self.rail_drag, rail, window_width, config_px);
        let settled_px = rail.width;
        println!(
            "dropterm: rail drag release settled edge={edge:?} width={settled_px}px at +{}ms",
            self.boot.elapsed().as_millis()
        );
        if let Some(px) = write {
            let planned = match edge {
                RailEdge::Right => dropterm::core::settings::PlannedWrite::PanelRailWidthPx(px),
                RailEdge::Left => dropterm::core::settings::PlannedWrite::LeftRailWidthPx(px),
            };
            self.write_settings(&planned);
        }
    }

    /// The rail containers' widths follow the config (rail-resize
    /// spec): construction reads the keys, and every later config
    /// landing — a drawer write's apply or an echo's reload — runs
    /// this sync, each rail deferring while its own drag stands
    /// armed (the settle's write outranks the file; the next
    /// landing carries a deferred edit).
    fn sync_rail_widths(&mut self) {
        let right_armed = self
            .rail_drag
            .as_ref()
            .is_some_and(|drag| drag.edge == RailEdge::Right);
        if !right_armed && let PanelContainer::Edge(rail) = &mut self.rail {
            rail.resize(self.config.panel_rail_width_px);
        }
        let left_armed = self
            .rail_drag
            .as_ref()
            .is_some_and(|drag| drag.edge == RailEdge::Left);
        if !left_armed && let PanelContainer::Edge(rail) = &mut self.left_rail {
            rail.resize(self.config.left_rail_width_px);
        }
    }

    /// External config edits: coalesce every signaled change into one
    /// reload, recompute the decision inputs, and reshape the live
    /// surface if the geometry actually changed (the machine's own
    /// guards defer while a drag is armed or a slide animates).
    /// The summon key's registration attempt (macos-hotkey mh-3):
    /// the registrar applies the spec, the pure mapping lands the
    /// outcome in the drawer's state, and both sides of the verdict
    /// log loudly. Boot's first registration and every echo-driven
    /// re-registration ride this one path.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn reregister_hotkey(&mut self, spec: &str) {
        let Some(registrar) = self.hotkey_registrar.as_mut() else {
            return;
        };
        let outcome = registrar.apply(spec);
        self.hotkey_state = dropterm::core::hotkey::registration_state(spec, &outcome);
        match outcome {
            Ok(()) => {
                self.hotkey_applied = Some(spec.to_string());
                println!("dropterm: summon hotkey registered: {spec}");
            }
            Err(reason) => {
                println!("dropterm: summon hotkey refused ({spec}): {reason}");
            }
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn drain_config_changes(&mut self, actions: &mut Vec<Action>) {
        let mut signaled = false;
        while self.config_changes.try_recv().is_ok() {
            signaled = true;
        }
        if !signaled {
            return;
        }
        if let Some(quiet_until) = self.config_quiet_until
            && Instant::now() < quiet_until
        {
            // An echo of an already-absorbed write, inside the quiet
            // window: nothing to reload, nothing to log.
            return;
        }
        self.apply_config_reload(&dropterm::core::config::store::store_dir(), actions);
    }

    /// The reload half of the config echo: re-read the store at
    /// `dir`, stage what the new snapshot changes, and reshape when
    /// the decision inputs moved. The dir is a parameter so a pin can
    /// aim the reload at a scratch store, never the real one.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn apply_config_reload(&mut self, dir: &std::path::Path, actions: &mut Vec<Action>) {
        let config = DropTermConfig::reload_from(dir, &self.config);
        // A profile edit arms the appearance pass (profile-live-apply
        // L1): the profiles section compares before the swap lands the
        // new one, because a profile's scheme, family, or opacity
        // rides none of the global keys the stages below compare.
        let profiles_changed = config.profiles_section() != self.config.profiles_section();
        // The summon key's live re-registration (macos-hotkey mh-3):
        // an edited `hotkey` unregisters the standing chord and
        // registers the new one before the echo's other stages run.
        // A refusal (the key taken, a parse miss) surfaces in the
        // drawer's field; the CLI verbs keep working regardless.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if self.hotkey_applied.as_deref() != Some(config.hotkey.as_str()) {
            let spec = config.hotkey.clone();
            self.reregister_hotkey(&spec);
        }
        // The login entry follows the setting on the same echo
        // (windows-hotkey task 7).
        #[cfg(target_os = "windows")]
        self.apply_login_entry_change(&config);
        // gpui-tabs Task 1: the strip's placement, border, and title
        // mode read the live config at render/sync time, so the echo
        // lands the snapshot the next frame reads.
        let binds_changed = config.custom_key_binds != self.config.custom_key_binds;
        self.config.clone_from(&config);
        self.after_config_swap();
        // The rails' widths follow the file on the echo (rail-resize
        // spec), each deferring to an armed drag on its rail: the
        // settle's write outranks the file, and the next echo carries
        // a deferred edit.
        self.sync_rail_widths();
        self.settings.config_epoch += 1;
        // The key map is the fleet's to take on the tick (keybind-clear
        // KC5), staged here because this reload has no context.
        self.pending_binds |= binds_changed;
        // gpui-parity Task 1: the config echo reloads the
        // completions table on a background thread — an edited
        // `completions.toml` or the extended toggle's flip applies
        // live at the pane pass below (the libcosmic echo's own
        // re-arm).
        self.specs.arm_reload(&config);
        // The theme-files rescan (F2): every echo re-reads the themes
        // dir — the themes watch and the config watch share this
        // channel — so a dropped, edited, or deleted scheme file is
        // current before the theme stage compares (and a deleted
        // worn scheme's GitHub-pair fallback re-themes through the
        // colors arm of the identity).
        self.user_schemes = dropterm::core::theme_files::load_dir(&dir.join("themes"));
        self.stage_appearance_edits(&config, profiles_changed);
        let new_inputs = SurfaceInputs::from_config(&config);
        let old_geometry = self.inputs.geometry;
        let old_zone = ExclusiveZone::from_panel_respect(self.inputs.respect_panel);
        let new_zone = ExclusiveZone::from_panel_respect(new_inputs.respect_panel);
        // The stay-open flip's live half: both resolutions pair over
        // the OLD keyboard mode on purpose, so `keyboard_mode` itself
        // stays a next-show key and only the `hide_on_focus_loss`
        // flip's hold change (exclusive -> OnDemand, the hostage rule)
        // lands here.
        let old_hold = KeyboardHold::from(shown_keyboard_mode(
            self.inputs.keyboard_mode,
            self.inputs.hide_on_focus_loss,
        ));
        let new_hold = KeyboardHold::from(shown_keyboard_mode(
            self.inputs.keyboard_mode,
            new_inputs.hide_on_focus_loss,
        ));
        let geometry_changed = old_geometry != new_inputs.geometry;
        let zone_changed = old_zone != new_zone;
        let hold_changed = old_hold != new_hold;
        let drag_armed = self.machine.drag.is_some();
        // The plain-mode patch below is the Linux strategy's — the
        // only mutation — so mac's arm leaves the rebinding plain.
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut new_inputs = new_inputs;
        // The plain strategy's slide-less patch, re-applied (the
        // constructor's own comment): `from_config` reads the user's
        // toggle back in, and it stays moot in this mode.
        #[cfg(target_os = "linux")]
        if self.mode.is_window_mode() {
            new_inputs.slide_animation_enabled = false;
        }
        let mut intents =
            self.machine
                .decide_reshape(old_geometry, new_inputs.geometry, drag_armed);
        intents.extend(self.machine.decide_rezone(old_zone, new_zone, drag_armed));
        intents.extend(self.machine.decide_rehold(old_hold, new_hold, drag_armed));
        // The in-memory inputs land on every path — the surface
        // decisions read them hereafter: a deferred reshape, rezone,
        // or re-hold (drag armed, slide animating) applies on the next
        // show, and the next-show keys (`layer`, `keyboard_mode`)
        // reach their next decision fresh. Skipping this update froze
        // the old values until a geometry edit or a restart — a
        // `respect_panel` flip never reached the show at all.
        self.inputs = new_inputs;
        if intents.is_empty() {
            // Nothing the surface decisions read (or a drag or slide
            // deferred the apply): absorb the rest of the burst
            // quietly — a pending theme (a scheme-only edit) still
            // rides the tick's apply.
            if !geometry_changed && !zone_changed && !hold_changed {
                self.config_quiet_until = Some(Instant::now() + Duration::from_millis(300));
            }
            return;
        }
        println!(
            "dropterm: config changed -> reshape decision: {} intent(s) \
             (geometry {}%/{}% {:?} {:?} -> {}%/{}% {:?} {:?}{})",
            intents.len(),
            old_geometry.height_percent,
            old_geometry.width_percent,
            old_geometry.h_align,
            old_geometry.edge,
            self.inputs.geometry.height_percent,
            self.inputs.geometry.width_percent,
            self.inputs.geometry.h_align,
            self.inputs.geometry.edge,
            if zone_changed {
                format!(", panel-respect {old_zone:?} -> {new_zone:?}")
            } else {
                String::new()
            },
        );
        self.execute_into(intents, actions);
    }

    /// The appearance stages of the config echo — a scheme edit's
    /// re-theme (gpui-theme Task 2, the `stage_theme_if_changed`
    /// funnel shared with the system-mode flip), then the live
    /// opacity, font, and profile passes: each compares the fresh
    /// snapshot against what the panes render and stages the fleet
    /// retune on the tick's apply point (the theme's own stage/apply
    /// split — the alpha, family, and scheme are baked into each
    /// pane's skin at spawn). The raw stored values compare;
    /// resolution against the held fonts happens once at the apply.
    fn stage_appearance_edits(&mut self, config: &DropTermConfig, profiles_changed: bool) {
        self.stage_theme_if_changed(config);
        if config.opacity != self.rendered_opacity {
            println!(
                "dropterm: opacity {} -> {} (the panes retune on the tick)",
                self.rendered_opacity, config.opacity
            );
            self.pending_opacity = Some(config.opacity);
        }
        if config.font_name != self.rendered_font_family {
            println!(
                "dropterm: font {:?} -> {:?} (the panes retune on the tick)",
                self.rendered_font_family, config.font_name
            );
            self.pending_font_family = Some(config.font_name.clone());
        }
        if profiles_changed {
            println!(
                "dropterm: profiles changed -> the appearance pass is armed \
                 (the panes retune on the tick)"
            );
            self.pending_theme = true;
            self.pending_opacity = Some(config.opacity);
            self.pending_font_family = Some(config.font_name.clone());
        }
    }

    /// The login entry follows the setting on the same echo
    /// (windows-hotkey task 7): a change applies at once over the
    /// binary's own path and logs the outcome; the seed makes a
    /// boot write nothing.
    #[cfg(target_os = "windows")]
    fn apply_login_entry_change(&mut self, config: &DropTermConfig) {
        if self.start_at_login_applied != config.start_at_login {
            let outcome = std::env::current_exe()
                .map_err(|err| {
                    format!("the login entry skipped, the binary's path unreadable: {err}")
                })
                .and_then(|exe| {
                    crate::start_at_login::set_start_at_login(config.start_at_login, &exe)
                });
            match outcome {
                Ok(()) => {
                    println!(
                        "dropterm: login entry {}",
                        if config.start_at_login { "on" } else { "off" }
                    );
                    // The seed moves only on success: a failed write
                    // leaves the echo's answer standing, so the next
                    // change's echo retries (windows-hotkey review).
                    self.start_at_login_applied = config.start_at_login;
                }
                Err(reason) => eprintln!("dropterm: {reason}"),
            }
        }
    }

    /// Stage a re-theme when the config's theme identity changed —
    /// the one funnel a config echo and a system-mode flip share
    /// (theme-defaults td-2; the tick's apply point consumes the
    /// staged theme). The identity compare absorbs echoes (an
    /// unchanged scheme is not a re-theme) and keeps geometry-only
    /// edits off the theme path.
    fn stage_theme_if_changed(&mut self, config: &DropTermConfig) {
        let resolved = resolve_theme(config, &self.user_schemes);
        let identity = theme_identity(&resolved);
        if identity != self.theme {
            println!(
                "dropterm: theme change -> {} ({})",
                resolved.name,
                if resolved.dark { "dark" } else { "light" }
            );
            self.theme = identity;
            self.pending_theme = true;
        }
    }

    /// The colors the theme pass hands the tab `id`'s pane: the spawn
    /// chain verbatim ([`view::PaneRequest::for_command`]), so a tab
    /// recolors into what a respawn would give it. A plain tab and a
    /// dangling id resolve the global, as at spawn.
    fn colors_of_tab(&self, id: TabId, is_dark: bool) -> alacritty_terminal::term::color::Colors {
        dropterm::core::theme_glue::effective_colors(
            &self.config,
            self.profile_of_tab(id),
            is_dark,
            &self.user_schemes,
        )
    }

    /// The colors the theme pass re-skins the tab `id`'s pane with,
    /// given the palette it holds now: `None` when the pane already
    /// renders its own resolution, so an armed pass (a neighbor's
    /// scheme edit, an OS flip) never re-skins an unchanged pane.
    fn retheme_for(
        &self,
        id: TabId,
        is_dark: bool,
        holding: &alacritty_terminal::term::color::Colors,
    ) -> Option<alacritty_terminal::term::color::Colors> {
        let colors = self.colors_of_tab(id, is_dark);
        (theme_colors(holding) != theme_colors(&colors)).then_some(colors)
    }

    /// The tick's theme apply point (gpui-theme Task 2): the Kit's
    /// tokens resolve once from the global, and every pane's colors
    /// through its own tab's profile, applied here where the App
    /// context lives, before the frame the tick's own notify asks for,
    /// so a scheme or profile edit lands without a restart.
    fn apply_pending_theme(&mut self, cx: &mut Context<Self>) {
        if !self.pending_theme {
            return;
        }
        self.pending_theme = false;
        let theme = resolve_theme(&self.config, &self.user_schemes);
        apply_resolved_theme(cx, &theme);
        // Every pane re-themes on its own tab's resolution (gpui-tabs:
        // the panes are a fleet now).
        for (id, pane) in &self.panes {
            let Some(colors) = self.retheme_for(*id, theme.dark, pane.read(cx).colors()) else {
                continue;
            };
            pane.update(cx, |pane, cx| pane.retheme(&colors, cx));
        }
    }

    /// The opacity the fleet pass hands the tab `id`'s pane: the
    /// profile's override, else the global, so a profile's pane keeps
    /// its own opacity while a global edit reaches the panes following
    /// the global. A plain tab and a dangling id resolve the global.
    fn opacity_of_tab(&self, id: TabId) -> u8 {
        effective_opacity(self.profile_of_tab(id), self.config.opacity)
    }

    /// The `font_name` the fleet pass hands the tab `id`'s pane: the
    /// stored name, the profile's override else the global, resolved
    /// against the held fonts at the pass. A plain tab and a dangling
    /// id resolve the global.
    fn font_name_of_tab(&self, id: TabId) -> &str {
        effective_font_name(self.profile_of_tab(id), &self.config.font_name)
    }

    /// The tick's opacity apply point (the live-opacity fix): every
    /// pane's skin retunes before the next frame, so a drawer slider
    /// or a hand edit lands on the running terminal without a
    /// restart. Each pane takes its own tab's resolution through
    /// [`Self::opacity_of_tab`]. Idempotent for panes that already
    /// carry the value (a tab spawned between the echo and this pass
    /// read the rewritten config at its own boot).
    fn apply_pending_opacity(&mut self, cx: &mut Context<Self>) {
        let Some(global) = self.pending_opacity.take() else {
            return;
        };
        for (id, pane) in &self.panes {
            let opacity = self.opacity_of_tab(*id);
            pane.update(cx, |pane, cx| pane.set_opacity(opacity, cx));
        }
        self.rendered_opacity = global;
    }

    /// Every standing pane takes the config's effective chords (keybind-clear
    /// KC5): a pane's map is the copy it booted with, so a cleared,
    /// rebound, or reverted action reaches an open tab only when the
    /// fleet is handed the new one. The map is built once.
    fn hand_the_fleet_its_binds(&mut self, cx: &mut Context<Self>) {
        let binds = crate::terminal::input::effective_key_binds(&self.config.custom_key_binds);
        for pane in self.panes.values() {
            pane.update(cx, |pane, _| pane.set_binds(binds.clone()));
        }
    }

    /// The tick's key-map apply point: the echo stages the flag in
    /// `apply_config_reload`, which has no context, and this pass hands
    /// the fleet the map before the next frame. A Settings write hands
    /// its own map at once (KC6), so its echo stages nothing.
    fn apply_pending_binds(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.pending_binds) {
            self.hand_the_fleet_its_binds(cx);
        }
    }

    /// The tick's background apply point (pane-background): every
    /// pane resolves against its own tab's effective opacity and
    /// takes the hand, `set_background` being a no-op for a pane
    /// already carrying it — so a changed path, mode or image
    /// opacity, a profile opacity edit, and a cleared path all land
    /// on the next tick, and an idle tick repaints nothing. Nothing
    /// is staged: the state is the path-keyed cache's own, and the
    /// resolution is the one [`crate::terminal::backdrop`] door.
    fn reconcile_backdrops(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.config.background_image.as_ref() else {
            // The cleared path: every pane's hand is `None`, a no-op
            // for a pane already flat.
            for pane in self.panes.values() {
                pane.update(cx, |pane, cx| pane.set_background(None, cx));
            }
            return;
        };
        let mode = self.config.background_image_mode;
        let show = self.config.background_image_opacity;
        for (id, pane) in &self.panes {
            let opacity = self.opacity_of_tab(*id);
            let backdrop = crate::terminal::backdrop::resolve(path, mode, show, opacity);
            pane.update(cx, |pane, cx| pane.set_background(backdrop, cx));
        }
    }

    /// The tick's scrollbar apply point (terminal-scrollbar spec):
    /// every pane's strip stands or leaves before the next frame, so
    /// a drawer switch or a hand edit lands on the running terminal
    /// without a restart — the grid reflowing to the new width, one
    /// resize. The flag is global (no per-tab seam, unlike opacity or
    /// the font), so the whole fleet takes the config's value;
    /// `set_scrollbar` is a no-op for a pane already carrying it, and
    /// an idle tick repaints nothing. Nothing is staged: the config
    /// echo's swap is the whole story, this pass only hands it over.
    fn reconcile_scrollbars(&mut self, cx: &mut Context<Self>) {
        let visible = self.config.scrollbar_visible;
        for pane in self.panes.values() {
            pane.update(cx, |pane, cx| pane.set_scrollbar(visible, cx));
        }
    }

    /// The tick's font apply point (the live-font fix): every pane's
    /// skin and engine and the band's font retune before the next
    /// frame, so a drawer picker pick or a hand edit lands on the
    /// running terminal without a restart. Each pane takes its own
    /// tab's configured name through [`Self::font_name_of_tab`], and
    /// each distinct name resolves against the held fonts once; the
    /// band keeps the global's family. Idempotent for panes that
    /// already carry the resolution (a tab spawned between the echo
    /// and this pass read the rewritten config at its own boot; the
    /// engine's change gate skips the re-measure).
    fn apply_pending_font(&mut self, cx: &mut Context<Self>) {
        let Some(configured) = self.pending_font_family.take() else {
            return;
        };
        // The pass retunes panes inside the loop, so the resolution
        // holds the text system by its handle rather than the
        // context's borrow.
        let text_system = cx.text_system().clone();
        let resolve = |name: &str| {
            let wanted = name.trim();
            crate::terminal::host::resolve_family(
                &text_system,
                (!wanted.is_empty()).then_some(wanted),
            )
        };
        let global = resolve(&configured);
        // The panes group by their configured name so a family the
        // fleet shares resolves once, never once per pane.
        let mut wearers: BTreeMap<&str, Vec<&Entity<TerminalPane>>> = BTreeMap::new();
        for (id, pane) in &self.panes {
            wearers
                .entry(self.font_name_of_tab(*id))
                .or_default()
                .push(pane);
        }
        for (name, panes) in &wearers {
            let family = resolve(name);
            for pane in panes {
                pane.update(cx, |pane, cx| pane.set_font_family(&family, cx));
            }
        }
        self.band_font.family = global.into();
        self.rendered_font_family = configured;
    }

    /// The tick's session save point (gpui-parity Task 3): the
    /// fleet's structural shape against the last written baseline
    /// detects every save trigger — opens, closes, reorders, renames,
    /// pins, switches, cwd moves (the record the title sync
    /// maintains) — and the debounce coalesces bursts into at most
    /// one write per interval (core's own [`SessionSave`] machine,
    /// the tick the wake the libcosmic sleep task is). The toggle
    /// gates the whole path: disabled, nothing marks and a pending
    /// window's write stops, the file on disk waiting untouched.
    fn pump_session_save(&mut self, cx: &mut Context<Self>) {
        let shape = session_shape(&self.tabs);
        let enabled = self.config.session_persistence_enabled;
        if let Some((generation, due_at)) = self.session_due
            && Instant::now() >= due_at
        {
            self.session_due = None;
            if self.session_save.due_writes(generation, enabled) {
                self.write_session(cx);
                self.session_written = Some(shape.clone());
            }
        }
        if self.session_written.as_ref() != Some(&shape)
            && let Some(generation) = self.session_save.mark_gated(enabled)
        {
            self.session_due = Some((
                generation,
                Instant::now() + dropterm::core::session::SESSION_WRITE_INTERVAL,
            ));
        }
    }

    /// Captures the live fleet and writes the session file atomically
    /// (the libcosmic `write_session` port): the cwd readlinks happen
    /// here — at write time, not schedule time — so saved cwds are as
    /// fresh as the debounce allows, `capture` staleness-filtering
    /// each one. A failed write logs and leaves the old file in
    /// place: the next dirty window retries.
    fn write_session(&self, cx: &Context<Self>) {
        // Collected first (the libcosmic shape): the snapshots borrow
        // these locals, and capture's staleness filter reads them
        // whole.
        let collected: Vec<SessionRow<'_>> = self
            .tabs
            .records()
            .iter()
            .filter_map(|tab| {
                let pane = self.panes.get(&tab.id)?;
                let pane = pane.read(cx);
                Some((
                    tab.title.as_str(),
                    tab.title_override.as_deref(),
                    tab.pinned,
                    pane.working_directory(),
                    pane.spawn_program().to_string(),
                    tab.profile.as_deref(),
                    tab.ephemeral,
                    tab.label.as_ref(),
                ))
            })
            .collect();
        let snapshots: Vec<dropterm::core::session::TabSnapshot<'_>> = collected
            .iter()
            .map(
                |(title, title_override, pinned, cwd, shell, profile, ephemeral, label)| {
                    dropterm::core::session::TabSnapshot {
                        title,
                        title_override: *title_override,
                        shell,
                        cwd: cwd.as_deref(),
                        // The spawn facts (py-5): the profile id the tab
                        // launched under — never on a plain or degraded
                        // arm — and the `--cmd` ephemeral flag, the one
                        // fact the session saves and the other it never
                        // does.
                        profile: *profile,
                        ephemeral: *ephemeral,
                        pinned: *pinned,
                        label: *label,
                    }
                },
            )
            .collect();
        let state = dropterm::core::session::capture(&snapshots, self.tabs.active_index());
        println!(
            "dropterm: session write ({} tab(s), active {}) -> {}",
            state.tabs.len(),
            self.tabs.active_index(),
            dropterm::core::session::state_file_path().display()
        );
        if let Err(err) = dropterm::core::session::save_atomic(
            &dropterm::core::session::state_file_path(),
            &state,
        ) {
            println!("dropterm: failed to write session file: {err}");
        }
    }

    /// The tick's completions apply point (gpui-parity Task 1): a
    /// landed background load stores the shared table and pushes it
    /// to every pane through the live options pass, each pane through
    /// its own tab's profile — the loading row the menu carried
    /// clears, and the specs tier answers from the next typed prefix.
    fn drain_completions(&mut self, cx: &mut Context<Self>) {
        if let Some(table) = self.specs.drain() {
            println!(
                "dropterm: completions table loaded ({} command(s)) -> every pane",
                table.len()
            );
            for (id, pane) in &self.panes {
                let options = self.pane_options_for(*id, &table);
                pane.update(cx, |pane, cx| pane.apply_options(options, cx));
            }
        }
    }

    /// The profile the tab `id` runs under, resolved from the live
    /// config at the call: `None` for a plain tab and for a recorded
    /// id the list no longer carries (deleted, or hand-edited away)
    /// alike, so both take the global set. Nothing is baked at spawn,
    /// so a profile edit holds from the next options pass.
    fn profile_of_tab(&self, id: TabId) -> Option<&Profile> {
        find(&self.config.profiles, self.tabs.profile_id_of(id)?)
    }

    /// The options the completion pass hands the tab `id`'s pane: the
    /// live config and the landed table through the tab's own profile
    /// ([`Self::profile_of_tab`]), so a profile edit lands on that
    /// profile's panes and leaves every other pane on the global.
    fn pane_options_for(
        &self,
        id: TabId,
        table: &SpecsTable,
    ) -> dropterm::core::terminal::TerminalOptions {
        crate::terminal::suggest::pane_options(&self.config, Some(table), self.profile_of_tab(id))
    }

    /// The close-confirmation key the tab `id` closes under: its
    /// profile's override, else the global, read at each close request
    /// so a profile edit holds from the very next close. Both close
    /// gates, the front door and the windowless remote arm, hand it to
    /// the pure confirm gate; a plain tab and a dangling id are the
    /// global.
    fn close_confirmation_of_tab(&self, id: TabId) -> bool {
        effective_close_confirmation(
            self.profile_of_tab(id),
            self.config.close_confirmation_enabled,
        )
    }

    /// The bell-notification key the tab `id` rings under: its
    /// profile's override, else the global, read at the bell so a
    /// profile edit holds from the very next bell. A plain tab and a
    /// dangling id are the global.
    fn bell_notification_of_tab(&self, id: TabId) -> bool {
        effective_bell_notification(
            self.profile_of_tab(id),
            self.config.bell_notification_enabled,
        )
    }

    /// One forwarded surface verb through the toggle funnel: the
    /// debounce first, then the state-matched decision — show from
    /// hidden (the two-surface show), reversal from mid-slide, hide
    /// from measuring or shown (the slide-out wire, or destroy-now
    /// for a measuring surface).
    /// One forwarded action's dispatch (py-5): the toggle debounce
    /// guards every verb — surface and tab alike, a compositor
    /// double-delivery must neither toggle twice nor spawn two tabs
    /// (the libcosmic `debounced_toggle` rule) — then the surface
    /// verbs run the machine funnel and the tab verbs queue for the
    /// tick's App-level apply point.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn dispatch(
        &mut self,
        cx: &Context<Self>,
        action: cli::Action,
        actions: &mut Vec<Action>,
        tab_verbs: &mut Vec<cli::Action>,
    ) {
        // The quit peels off ahead of the debounce (tray Task T2): the
        // guard below sees only toggle-shaped verbs, so a quit right
        // after a toggle is never dropped. The quit's own order is
        // fixed here — the session persists first (the same write the
        // debounced tick performs, gated by the same persistence
        // toggle: disabled leaves the file on disk untouched), then
        // the exit request lands for the next pump's `cx.quit()`.
        if let cli::Action::Quit = action {
            println!(
                "dropterm: action quit accepted at +{}ms (toggle debounce bypassed)",
                self.boot.elapsed().as_millis()
            );
            if self.config.session_persistence_enabled {
                self.write_session(cx);
            }
            self.quit_at = Some(Instant::now());
            return;
        }
        if !self.machine.toggle_accepted(Instant::now()) {
            println!(
                "dropterm: action {action} dropped by the toggle debounce at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        match action {
            cli::Action::Toggle => {
                println!(
                    "dropterm: action toggle accepted at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                let label = match self.machine.state {
                    SurfaceState::Hidden => "toggle->show",
                    SurfaceState::Hiding(_) => "toggle->reverse-show",
                    SurfaceState::Measuring(_) | SurfaceState::Shown(_) => "toggle->hide",
                };
                self.dump_visible_grid(label, cx);
                match self.machine.state {
                    SurfaceState::Hidden => {
                        // The aim (windows-surface task 9, P52): the
                        // monitor the mouse is on, before the
                        // decision — the Toggle's own show-from-hidden.
                        #[cfg(target_os = "windows")]
                        self.aim_show_at_cursor(cx);
                        let intents = self.machine.decide_show(self.inputs);
                        self.execute_into(intents, actions);
                    }
                    SurfaceState::Hiding(handle) => {
                        let intents = self.machine.decide_reverse_show(handle, self.inputs);
                        self.execute_into(intents, actions);
                    }
                    SurfaceState::Measuring(_) | SurfaceState::Shown(_) => {
                        let intents = self.machine.decide_hide(self.inputs);
                        self.execute_into(intents, actions);
                    }
                }
                self.publish_phase();
            }
            cli::Action::Show => {
                println!(
                    "dropterm: action show accepted at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                self.dump_visible_grid("show", cx);
                self.show_intent(cx, actions);
            }
            cli::Action::Hide => {
                println!(
                    "dropterm: action hide accepted at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                self.dump_visible_grid("hide", cx);
                if matches!(
                    self.machine.state,
                    SurfaceState::Measuring(_) | SurfaceState::Shown(_)
                ) {
                    let intents = self.machine.decide_hide(self.inputs);
                    self.execute_into(intents, actions);
                }
                self.publish_phase();
            }
            tab => {
                println!(
                    "dropterm: action {tab} accepted at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                tab_verbs.push(tab);
            }
        }
    }

    /// The toggle-dump trace (`DROPTERM_TOGGLE_DEBUG`): the active
    /// pane's visible grid at every accepted surface action — the
    /// prompt-duplication repro's missing half. The log the app
    /// already writes narrates what it drove (each pane resize with
    /// its grid); this narrates what the shell did with it —
    /// duplicated prompts present in the dump arrived through the
    /// PTY (grid-side), prompts seen on screen but absent from the
    /// dump are a paint-side artifact. Appended to
    /// /tmp/dropterm-toggle.log and echoed to stdout, one walk's
    /// evidence per file — the process's first dump truncates the log
    /// (ra-1), so the append never accumulates across runs.
    fn dump_visible_grid(&self, label: &str, cx: &Context<Self>) {
        // The trace's own bound (ra-1): the process's first dump
        // truncates the log, later dumps append — the append-per-dump
        // growth never crosses runs.
        static LOG_FRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if std::env::var_os("DROPTERM_TOGGLE_DEBUG").is_none() {
            return;
        }
        let ms = self.boot.elapsed().as_millis();
        let block = match self.active_pane() {
            Some(pane) => {
                use std::fmt::Write as _;
                let rows = pane.read(cx).visible_rows();
                let mut block = format!(
                    "dropterm: toggle-dump {label} at +{ms}ms — {} rows",
                    rows.len()
                );
                for (n, row) in rows.iter().enumerate() {
                    let _ = write!(block, "\n  {n:>3}| {row}");
                }
                block
            }
            None => format!("dropterm: toggle-dump {label} at +{ms}ms — no pane yet"),
        };
        println!("{block}");
        let reset = LOG_FRESH.swap(false, std::sync::atomic::Ordering::Relaxed);
        let _ = Self::append_toggle_dump(
            std::path::Path::new("/tmp/dropterm-toggle.log"),
            reset,
            &block,
        );
    }

    /// The toggle log's one bound (resource-audit ra-1): `reset`
    /// truncates before the append — the env-gated trace appends per
    /// dump by design, and the process's first dump starting the file
    /// fresh keeps it one session's evidence, never a cross-run
    /// accumulation.
    fn append_toggle_dump(path: &std::path::Path, reset: bool, block: &str) -> std::io::Result<()> {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(!reset)
            .truncate(reset)
            .open(path)?;
        writeln!(file, "{block}")
    }

    /// The show-from-hidden's aim (windows-surface task 9, P52): the
    /// display list is read again into the executor, the cursor's
    /// display picked — the monitor the mouse is on — and the
    /// machine's retained output set to its usable size, so
    /// `decide_show`'s intent carries it and `display_for` opens
    /// there. A failed cursor read falls back to the primary; an
    /// empty list is boot's business (it quits) and leaves the
    /// retained output alone. A mid-slide reversal keeps its live
    /// window and never runs this (plan decision).
    #[cfg(target_os = "windows")]
    fn aim_show_at_cursor(&mut self, cx: &Context<Self>) {
        let areas = crate::executor::popup::display_areas(cx);
        let whole: Vec<gpui::Bounds<gpui::Pixels>> = cx
            .displays()
            .iter()
            .map(|display| display.bounds())
            .collect();
        let point = crate::executor::windows::cursor_point();
        let index = point.map_or(0, |point| {
            crate::executor::windows::display_under_the_point(point, &whole)
        });
        let Some(picked) = areas.get(index) else {
            return;
        };
        println!(
            "dropterm: popup backend: show aims at display {index} (usable {:?})",
            picked.usable.size
        );
        let output = picked.usable.size;
        // The picked display seeds FIRST (windows-surface review fix
        // 3): `display_for` opens on the first display whose usable
        // size matches the retained output, and two monitors of one
        // size are a real desk — with the picked one ahead of its
        // twin, the first match is the monitor the mouse is on, at
        // any pair of sizes.
        let ordered = std::iter::once(*picked)
            .chain(areas.iter().filter(|area| area.id != picked.id).copied())
            .collect();
        self.executor.set_displays(ordered);
        self.machine.output_size = Some(output);
    }

    /// The show half every tab-facing verb rides (the libcosmic
    /// `show_intent_surface`): show-from-hidden, a mid-slide-out
    /// reversal on the live surface, and nothing while already on its
    /// way — the machine's own guards decide.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[cfg_attr(
        not(target_os = "windows"),
        expect(
            unused_variables,
            reason = "the aim is the Windows arm's (windows-surface task 9); Linux and mac read no display list on the show path"
        )
    )]
    fn show_intent(&mut self, cx: &Context<Self>, actions: &mut Vec<Action>) {
        match self.machine.state {
            SurfaceState::Hidden => {
                // The aim (windows-surface task 9, P52): before the
                // decision, the monitor the mouse is on — the display
                // list read fresh, the cursor's display picked, the
                // machine's retained output set to its usable size.
                #[cfg(target_os = "windows")]
                self.aim_show_at_cursor(cx);
                let intents = self.machine.decide_show(self.inputs);
                self.execute_into(intents, actions);
            }
            // A mid-slide reversal: the live surface is reused, the
            // slide re-targets `In`, and the keyboard re-holds at the
            // resolved mode — task 3's wire, served.
            SurfaceState::Hiding(handle) => {
                let intents = self.machine.decide_reverse_show(handle, self.inputs);
                self.execute_into(intents, actions);
            }
            // Already shown or on its way: the decision layer's own
            // guards leave these with nothing.
            SurfaceState::Measuring(_) | SurfaceState::Shown(_) => {}
        }
        self.publish_phase();
    }

    /// The measuring window's granted bounds: the output's real size,
    /// read off the surface the compositor just configured — never
    /// `cx.displays()`, so fractional outputs mis-size nothing. Runs
    /// the first-configure decision and lands the shaped window.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn measured(&mut self, output: (u32, u32), actions: &mut Vec<Action>) {
        println!(
            "dropterm: measuring window granted {}x{} at +{}ms — pass 1 complete",
            output.0,
            output.1,
            self.boot.elapsed().as_millis()
        );
        let intents = self.machine.decide_configure(output, self.inputs);
        self.execute_into(intents, actions);
        self.publish_phase();
    }

    /// Executes intents through the GPUI executor, logging each intent
    /// row (the wire evidence the walks read) and collecting the
    /// actions for the tick to apply.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn execute_into(
        &mut self,
        intents: Vec<dropterm::core::intent::SurfaceIntent>,
        actions: &mut Vec<Action>,
    ) {
        for intent in intents {
            println!(
                "dropterm: surface intent {intent:?} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            actions.extend(self.executor.execute(intent));
        }
    }
}

/// One pump's outcome: the window actions to apply at App level, and
/// whether the loop should exit — the deterministic timer, or an
/// explicit quit (tray Task T2) that already persisted its session.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
struct Pumped {
    actions: Vec<Action>,
    /// Tabs whose shells exited this pump — closed ungated at the
    /// tick's apply point.
    exited: Vec<TabId>,
    /// The forwarded tab verbs (py-5) — applied at the tick's apply
    /// point, where pane spawning's App context lives.
    tab_verbs: Vec<cli::Action>,
    quit: bool,
}

/// The cold-boot wizard consultation (onboarding-wizard spec; the
/// summon-onboarding check walked into at 2026-11-23's settings-window
/// handoff): the check reads the shell and the open runs at App level
/// — never inside a shell update, because `open_onboarding` reads the
/// shell's snapshot itself, and a read while the shell is being
/// updated panics. The fresh-dev-config boot hit exactly that: the
/// summon page owed, and the old inline `shell.update` call site
/// panicked the launch before the first frame. The model decides
/// (`core::onboarding::landing`): a page owed opens the wizard on it,
/// nothing owed opens nothing.
#[cfg(target_os = "linux")]
pub(crate) fn maybe_open_onboarding_at_boot(cx: &mut App, shell: &Entity<Shell>) {
    let facts = shell.read(cx).onboarding_facts();
    if dropterm::core::onboarding::landing(&facts).is_some() {
        crate::onboarding::open_onboarding(cx, shell, crate::onboarding::Origin::FirstRun);
    }
}

/// A consultation about the wizard's GNOME Shell extension page
/// (onboarding-extension; the old ask's gate on the summon page is
/// gone, R3). The two cheap facts are read off the shell first: a
/// consultation they settle ends here, with no thread and no window.
/// Otherwise the look at the Shell runs on a thread of its own, in the
/// `system_mode` watch's shape, and the caller never waits on it: the
/// thread hands its decision to the tick, which applies it.
#[cfg(target_os = "linux")]
pub(crate) fn start_shell_extension_look(
    cx: &mut App,
    shell: &Entity<Shell>,
    purpose: LookPurpose,
) {
    if let Some(look) = shell.update(cx, |shell, _| shell.shell_extension_look_to_run(purpose)) {
        std::thread::spawn(look);
    }
}

/// A decision about the page in one line: the table's own words for a
/// retire or a skip, and one of this module's for the offer itself
/// (PE4).
fn shell_extension_line(decision: shell_extension::Decision) -> &'static str {
    match decision {
        shell_extension::Decision::Offer => "the extension is off; offering the setup page",
        shell_extension::Decision::Retire(line) | shell_extension::Decision::Skip(line) => line,
    }
}

/// The plain strategy's close hook: the window manager's close request
/// (the frame's X button, alt-F4) queues a hide and is refused, so GPUI
/// never destroys the window on its own. The hide then rides the one
/// path every hide rides, which keeps the machine, the published phase,
/// and the executor's registry truthful. A destroy-first close would
/// leave the machine `Shown` over no window, and `--is-visible` would
/// answer true with nothing on screen. `Window::on_window_should_close`
/// is the public hook at the pin. The App's window-close observer slot
/// takes one subscriber, and nothing registers it (onboarding-popup
/// spec, POP8): the wizard was its last user, and it is a popup now. A
/// shell that is already gone cannot queue the hide, and then the
/// window is allowed to close.
fn register_window_close_hook(window: &mut Window, cx: &mut App, shell: &Entity<Shell>) {
    let shell = shell.downgrade();
    window.on_window_should_close(cx, move |_, cx| {
        shell
            .update(cx, |shell, _| {
                println!(
                    "dropterm: window close requested -> hide queued at +{}ms",
                    shell.boot.elapsed().as_millis()
                );
                shell.queue_verb(cli::Action::Hide);
            })
            .is_err()
    });
}

/// The tray drain's one mapping (tray Task T3): the tray port's
/// neutral vocabulary onto the verb queue's own actions. About maps to
/// no verb: it is the card's open action (about-popup spec, R1), queued
/// by the drain with a show in front of it, never a phantom verb.
fn tray_verb(action: crate::tray::TrayAction) -> Option<cli::Action> {
    // The tray's activations: the backends are Linux's and Windows's,
    // the pins beside them (windows-build, W8; windows-desktop;
    // windows-tray, P1).
    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    match action {
        crate::tray::TrayAction::Toggle => Some(cli::Action::Toggle),
        crate::tray::TrayAction::Quit => Some(cli::Action::Quit),
        crate::tray::TrayAction::About => None,
    }
    // No tray backend stands off the two: no activation reaches the
    // drain, and the enum carries no variant there.
    #[cfg(not(any(target_os = "linux", target_os = "windows", test)))]
    {
        let _ = action;
        None
    }
}

/// Whether a tray Toggle arriving against a hidden-or-hiding surface
/// is swallowed by the SAME click's focus-loss hide: the click that
/// activates the tray also unfocuses the shown surface (the host
/// shell takes the pointer at press, the SNI `Activate` arrives at
/// release), so with `hide_on_focus_loss` on, a hide-click lands as a
/// focus-loss hide first — the surface `Hiding` its slide-out or
/// already `Hidden` — and the Toggle a tick later; without the
/// swallow, the Toggle re-shows (or reverse-shows) what its own click
/// just hid. The window is the toggle debounce's own
/// same-interaction span: a later, deliberate click shows normally.
fn tray_toggle_swallowed(
    state: &SurfaceState,
    focus_loss_hide_at: Option<Instant>,
    now: Instant,
) -> bool {
    matches!(state, SurfaceState::Hidden | SurfaceState::Hiding(_))
        && focus_loss_hide_at.is_some_and(|at| {
            now.duration_since(at) < dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE
        })
}

/// One mouse-handler step against the shell: mutate under the
/// shell's update (collecting window actions), then queue them for
/// the tick's App-level apply point instead of applying inline. The
/// 2026-11-16 drag walk caught the inline apply dead: a resize
/// driven from inside the window's own mouse dispatch never reached
/// gpui's client bounds (no pane relayout, no frame-mapped line, the
/// compositor surface never moved), while the walk harness — which
/// resizes from a timer — resizes live. Window-adjacent actions
/// apply outside input dispatch, the codebase's own rule; the queue
/// buys at most one tick (100 ms) of drag latency, under the drag's
/// own apply cadence.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn queue_shell_actions(
    shell: &Entity<Shell>,
    cx: &mut App,
    step: impl FnOnce(&mut Shell, &mut Vec<Action>),
) {
    shell.update(cx, |shell, _| {
        let mut actions = Vec::new();
        step(shell, &mut actions);
        shell.deferred_actions.extend(actions);
    });
    shell.update(cx, |_, cx| cx.notify());
}

/// The 2026-11-16 drag walk's probe: the walk's resizes logged yet
/// the viewport never followed (no pane relayout, no frame-mapped
/// line) — so every resize re-reads the viewport a beat later. The
/// viewport matching the ask closes the loop; a stuck viewport means
/// the request died client-side.
fn resize_probe(window: gpui::AnyWindowHandle, width: Option<u32>, height: u32, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        let _ = window.update(cx, |_, window, _| {
            let size = window.viewport_size();
            println!(
                "dropterm: resize probe +300ms: viewport {:.0}x{:.0} (asked {}x{height})",
                size.width,
                size.height,
                width.map_or_else(|| "fill".to_string(), |w| w.to_string()),
            );
        });
    })
    .detach();
}

/// Resets the show window's frame watch — the counter, the show
/// instant, the bounds cache, and the activation carry the render-time
/// logs, the slide re-base, and the focus-loss classification ride.
/// Every open or swap that brings the show surface back calls it.
fn reset_show_watch(cx: &mut App, shell: &Entity<Shell>) {
    shell.update(cx, |shell, _| {
        shell.show_open = Instant::now();
        shell.frames = 0;
        shell.last_bounds = None;
        // The activation carry resets with the watch: it belongs to the
        // window being watched, and a carried `Some(true)` from a dead
        // predecessor turns the fresh show's pre-grant inactive frame
        // (every surface's first frame reads LOST before the
        // compositor grants the exclusive keyboard) into a queued
        // focus loss — the steady-state re-show hid itself in that
        // window (the toggle-show flash of 2026-11-18). A fresh open
        // starts seatless, exactly like the first boot show.
        shell.last_active = None;
        // The palette dies with the surface (command-palette spec):
        // a palette open at hide is gone at the next show, never
        // re-opening over the resurrected band.
        shell.palette = None;
        // The dialog dies with the surface too: a dialog open at hide
        // is gone at the next show (the palette's own rule).
        shell.dialog = None;
        // The rail's inputs die with the window that built them
        // (panel-controls): the Kit binds their focus and blur
        // listeners to it. The ledger keeps the text, and the next
        // show's first frame builds the new window its own.
        shell.panel_inputs.clear();
        // The Settings popup's view dies with that window for the same
        // reason (settings-popup spec, R4): carried into the shown
        // window, its inputs would never report focus or blur again,
        // so a field's blur commit would never land. The shell's
        // settings state is the ledger — the page, the query, the
        // drafts — and the shown window's first frame builds its own
        // view from it (`Shell::ensure_settings_view`).
        shell.settings_view = None;
    });
}

/// The activation transition's loss queueing: a LOST that follows a
/// GAINED on the watched window queues the focus-loss decision; the
/// seatless rest state (`None` — a fresh show's pre-grant inactive
/// frame) and every stay-put read queue nothing.
fn activation_loss_queues(prev: Option<bool>, now: bool) -> bool {
    !now && prev == Some(true)
}

/// Opens a KitRoot-hosted window under `handle` and adopts it — the
/// open+adopt apply shape the steady-state show and the swap share
/// (the Kit's Root hosts its overlays, the per-tab menu's popover
/// path — the manual wrap the kit-pass C3 ruling names, the kill
/// check's own shape). `label` names the pass in the log; a failure
/// is loud and quits.
fn open_shaped_window(
    cx: &mut App,
    shell: &Entity<Shell>,
    handle: dropterm::core::intent::SurfaceHandle,
    options: gpui::WindowOptions,
    label: &str,
) {
    match cx.open_window(options, |window, cx| {
        // A framed toplevel has a close button. Its request has to
        // reach the shell as a hide, or the machine would read `Shown`
        // over no window once the user clicked it. The drop-down has
        // no close button, but Alt+F4 sends the same ask (P54): the
        // hook arms wherever `hides_on_window_close()` holds.
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if shell.read(cx).mode.hides_on_window_close() {
            register_window_close_hook(window, cx, shell);
        }
        // The system-mode feeder's macOS arm (macos-parity mpar-3):
        // the window's own appearance is the mac truth source — read
        // once here (the portal watch's boot-read shape) and followed
        // through the snapshot's appearance subscription. Every
        // (re)open re-arms, so a recreated window cannot hold a
        // stale mode.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        dropterm::core::system_mode::arm_window_feeder(window);
        // The slide's canvas rule: the Kit styles the window root with
        // the theme background (WindowState's root styling) — a
        // full-window opaque backdrop in the terminal's own background
        // color, behind the drawer's sliding band. Against it the band
        // reads as content moving inside a static rectangle, not as a
        // window sliding (the fifth slide walk's root cause; the
        // surface itself is already `Transparent` in the window
        // options). The root goes transparent: the drawer paints its
        // whole self — strip, pane, band, its own frame overlay — and
        // the vacated area shows the desktop, so the drawer itself is
        // what slides.
        cx.new(|cx| KitRoot::new(shell.clone(), window, cx).bg(gpui::transparent_black()))
    }) {
        Ok(window) => {
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            shell.update(cx, |shell, _| shell.executor.adopt(handle, window.into()));
            println!(
                "dropterm: {label} opened at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Err(err) => {
            eprintln!("dropterm: {label} open failed: {err:?}");
            cx.quit();
        }
    }
}

/// Applies one window action against live windows — App-level work by
/// necessity (see [`Shell::pump`]): opens draw their root view
/// synchronously, so no shell update may be on the stack. The
/// layer-shell action list's apply (macos-surface ms-2's split: the
/// `PopUp` twin lives below).
#[cfg(target_os = "linux")]
#[expect(
    clippy::too_many_lines,
    reason = "the tick's whole apply surface — one arm per window action, the walks read them in order"
)]
fn apply_action(cx: &mut App, shell: &Entity<Shell>, action: Action) {
    match action {
        // The layer-shell show's: Linux's (windows-build, W8).
        #[cfg(target_os = "linux")]
        Action::OpenMeasuring { handle, options } => {
            let slot = shell.read(cx).measured_slot();
            let opened = Instant::now();
            match cx.open_window(options, |_, cx| {
                cx.new(|_| MeasureProbe {
                    slot,
                    opened,
                    fired: false,
                })
            }) {
                Ok(window) => {
                    shell.update(cx, |shell, _| shell.executor.adopt(handle, window.into()));
                    println!(
                        "dropterm: two-surface show pass 1: measuring window opened at \
                         +{}ms",
                        shell.read(cx).boot.elapsed().as_millis()
                    );
                }
                Err(err) => {
                    eprintln!("dropterm: measuring window open failed: {err:?}");
                    cx.quit();
                }
            }
        }
        Action::OpenShaped { handle, options } => {
            // The steady-state show's direct open (the retained-output
            // re-show): the shaped surface opens outright — one
            // surface, one map, no probe to destroy and no swap's
            // double paint.
            reset_show_watch(cx, shell);
            open_shaped_window(cx, shell, handle, options, "steady-state show");
        }
        // The layer-shell show's: Linux's (windows-build, W8).
        #[cfg(target_os = "linux")]
        Action::SwapWindow {
            handle,
            options,
            reason,
        } => {
            let old = shell.read(cx).executor.window_of(handle);
            let _ = old.update(cx, |_, window, _| window.remove_window());
            reset_show_watch(cx, shell);
            open_shaped_window(
                cx,
                shell,
                handle,
                options,
                &format!("window swap ({reason})"),
            );
        }
        Action::Resize {
            handle,
            width,
            height,
        } => {
            let window = shell.read(cx).executor.window_of(handle);
            #[expect(
                clippy::cast_precision_loss,
                reason = "px of a <= 2^24 output share: exact in f32"
            )]
            let _ = window.update(cx, |_, window, _| {
                // A fill surface's width is compositor-controlled:
                // carry the live width so the resize never asks for a
                // degenerate zero width.
                let w = width.map_or_else(|| window.viewport_size().width, |w| gpui::px(w as f32));
                window.resize(gpui::Size::new(w, gpui::px(height as f32)));
            });
            println!(
                "dropterm: resized to {}x{height} at +{}ms",
                width.map_or_else(|| "fill".to_string(), |w| w.to_string()),
                shell.read(cx).boot.elapsed().as_millis()
            );
            resize_probe(window, width, height, cx);
        }
        Action::Remove { handle } => {
            let window = shell.read(cx).executor.window_of(handle);
            // The size memory's one read: every hide of a plain window
            // ends in this arm (the verb, a focus loss, the X button),
            // so the window's last live size is taken here, before the
            // removal makes it unreachable. The executor keeps it only
            // under the plain strategy.
            let live = window
                .update(cx, |_, window, _| window.viewport_size())
                .ok()
                .map(viewport_px);
            if let Some(px) = live {
                shell.update(cx, |shell, _| {
                    shell
                        .executor
                        .remember_window_size(px, shell.inputs.geometry);
                });
            }
            let _ = window.update(cx, |_, window, _| window.remove_window());
            shell.update(cx, |shell, _| shell.executor.retire(handle));
            println!(
                "dropterm: surface destroyed at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::Activate { handle } => {
            // The plain strategy's focus-on-show: the platform's
            // activation ask (the xdg-activation token path on
            // wayland). Whether the compositor grants focus is its own
            // policy: GNOME gives a custom-shortcut launch no token to
            // forward, and mutter focuses a new normal window under its
            // default `focus-new-windows='smart'`, while `strict`
            // downgrades this ask to an attention banner. The docs say
            // the window may need a click; this arm makes the ask.
            let window = shell.read(cx).executor.window_of(handle);
            let _ = window.update(cx, |_, window, _| window.activate_window());
            println!(
                "dropterm: window activated at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::OfferExtensionPage => {
            // The wizard's extension page (onboarding-extension R6):
            // the standing view decides under the cursor rule, and the
            // join's line reads here, at the App-level apply point.
            let facts = shell.read(cx).onboarding_facts();
            if let Some(view) = shell.read(cx).wizard_view() {
                if view.update(cx, |view, cx| {
                    view.offer(dropterm::core::onboarding::Page::GnomeExtension, facts, cx)
                }) {
                    println!("dropterm: setup wizard: the extension page joined");
                }
            } else {
                // The boot's offer, with no wizard standing, opens the
                // wizard on the page — or on the summon page, when that
                // one is still owed and comes first in the walk. The
                // line names the page that actually opened; the walks
                // grep it.
                let view = crate::onboarding::open_onboarding(
                    cx,
                    shell,
                    crate::onboarding::Origin::FirstRun,
                );
                if view.read(cx).current_page()
                    == Some(dropterm::core::onboarding::Page::GnomeExtension)
                {
                    println!("dropterm: setup wizard: opened on the extension page");
                } else {
                    println!("dropterm: setup wizard: opened");
                }
            }
        }
        Action::OpenAbout => {
            // The tray's About (about-popup spec, R1): the card is
            // shell state, built here at the App-level apply point
            // and mounted by the render — no window anywhere. The
            // show half rode the drain; this arm only opens.
            shell.update(cx, Shell::open_about);
            println!(
                "dropterm: about opened at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::FocusTerminal { handle } => {
            // The pane holds the keyboard by construction (its focus
            // handle grabs on first render inside the surface), so the
            // intent applies as the pane already standing; the row is
            // the focus decision landing.
            println!(
                "dropterm: terminal focus for {handle:?} (the pane holds the \
                 keyboard by construction) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
    }
}

/// The `PopUp` action list's apply — the twin of the layer-shell
/// apply above (macos-surface ms-2's split; Windows joins it,
/// windows-surface task 3): the same
/// open/swap/remove/focus shapes against `WindowKind::PopUp`
/// windows, with the mac vocabulary's own simplifications — the
/// resize carries concrete pixels on both axes (no compositor-fill
/// convention exists here), and neither a measuring window nor an
/// activation ask exists (the open-time focus flag is the grant, so
/// `Action::Activate`/`Action::OpenMeasuring` are not in the
/// vocabulary at all).
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn apply_action(cx: &mut App, shell: &Entity<Shell>, action: Action) {
    match action {
        Action::OpenShaped { handle, options } => {
            // The measure-free show's direct open: no probe ever
            // existed, one surface, one map.
            reset_show_watch(cx, shell);
            open_shaped_window(cx, shell, handle, options, "popup show");
        }
        Action::SwapWindow {
            handle,
            options,
            reason,
        } => {
            let old = shell.read(cx).executor.window_of(handle);
            let _ = old.update(cx, |_, window, _| window.remove_window());
            reset_show_watch(cx, shell);
            open_shaped_window(
                cx,
                shell,
                handle,
                options,
                &format!("window swap ({reason})"),
            );
        }
        Action::Resize {
            handle,
            width,
            height,
        } => {
            let window = shell.read(cx).executor.window_of(handle);
            #[expect(
                clippy::cast_precision_loss,
                reason = "px of a <= 2^24 output share: exact in f32"
            )]
            let _ = window.update(cx, |_, window, _| {
                window.resize(gpui::Size::new(
                    gpui::px(width as f32),
                    gpui::px(height as f32),
                ));
            });
            println!(
                "dropterm: resized to {width}x{height} at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
            resize_probe(window, Some(width), height, cx);
        }
        Action::SetBounds {
            handle,
            origin,
            size,
        } => {
            // The Windows rule's whole answer (windows-surface
            // task 8): one in-place move-and-size, `SetWindowPos`
            // carrying the move and the size in one call.
            let window = shell.read(cx).executor.window_of(handle);
            set_bounds_in_place(window, origin, size, cx);
            let (x, y) = origin;
            let (w, h) = size;
            println!(
                "dropterm: bounds set to {w}x{h} at ({x},{y}) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::Remove { handle } => {
            let window = shell.read(cx).executor.window_of(handle);
            let _ = window.update(cx, |_, window, _| window.remove_window());
            shell.update(cx, |shell, _| shell.executor.retire(handle));
            println!(
                "dropterm: surface destroyed at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::OpenAbout => {
            // The tray's About, the Linux arm's twin (windows-tray):
            // `Action` is a different enum on each side of the target
            // split, so the arm is written twice against the one card.
            // The show half rode the drain; this arm only opens.
            shell.update(cx, Shell::open_about);
            println!(
                "dropterm: about opened at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
        Action::FocusTerminal { handle } => {
            // The linux twin's row: the pane holds the keyboard by
            // construction, and on mac and Windows the open-time
            // focus flag is the grant — this row is the focus
            // decision landing.
            println!(
                "dropterm: terminal focus for {handle:?} (the pane holds the \
                 keyboard by construction) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
        }
    }
}

/// The Windows rule's apply: one in-place move-and-size. The `HWND`
/// is read from the live window's raw handle — the Kit's own read
/// (`native_menu/windows.rs` `hwnd_ptr`: `HasWindowHandle`, the
/// `Win32` arm, the `hwnd`) — the logical-pixel bounds are scaled to
/// the window's device pixels as the toolkit's own resize scales
/// (`to_device_pixels(scale_factor)`, gpui-pre-windows 0.3.12
/// `window.rs:658`), and one `SetWindowPos` lands the move and the
/// size in a single call, the z-order and the activation left alone.
#[cfg(target_os = "windows")]
fn set_bounds_in_place(
    window: gpui::AnyWindowHandle,
    origin: (i32, i32),
    size: (u32, u32),
    cx: &mut App,
) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

    let _ = window.update(cx, |_, window, _| {
        let raw = HasWindowHandle::window_handle(window)
            .expect("a live window carries a raw window handle")
            .as_raw();
        let RawWindowHandle::Win32(raw) = raw else {
            panic!("the Windows drop-down's window is a Win32 window");
        };
        let hwnd = raw.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        // The scaling reads the window's own factor: a `SetBounds`
        // lands within one monitor (the machine's output changes only
        // at hidden shows, which ride the open, not this arm), so the
        // window's factor is the target display's. A cross-monitor
        // `SetBounds` would need the target display's factor instead.
        #[expect(
            clippy::cast_precision_loss,
            reason = "px of a <= 2^24 display share: exact in f32"
        )]
        let device = gpui::Bounds {
            origin: gpui::point(gpui::px(origin.0 as f32), gpui::px(origin.1 as f32)),
            size: gpui::Size::new(gpui::px(size.0 as f32), gpui::px(size.1 as f32)),
        }
        .to_device_pixels(window.scale_factor());
        // SAFETY: `hwnd` is the live window's own handle, read above
        // from the window this update owns; the call moves and sizes
        // that window and touches nothing else, with the z-order and
        // activation flags left unchanged. GetLastError is read
        // before anything else can run on the thread.
        let applied = unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                device.origin.x.0,
                device.origin.y.0,
                device.size.width.0,
                device.size.height.0,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if applied == 0 {
            // The walk's evidence hinges on `bounds set to` lines
            // naming what landed: a failed call says so, with the
            // error code, instead of letting the successor record and
            // the log claim a move that never happened.
            let error = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            println!("dropterm: bounds apply failed (SetWindowPos error {error})");
        }
    });
}

/// The mac twin of the apply seam: the variant cannot occur here —
/// `popup` picks the mac rule off Windows, so no `SetBounds` is ever
/// planned — and the arm stays loud if a decision bug ever
/// contradicts that. macos alone: Linux compiles the layer-shell
/// apply, not this one.
#[cfg(target_os = "macos")]
fn set_bounds_in_place(
    _window: gpui::AnyWindowHandle,
    _origin: (i32, i32),
    _size: (u32, u32),
    _cx: &mut App,
) {
    unreachable!("SetBounds is the Windows rule's plan; the mac rule never answers one");
}

/// What one paint of the rail's sections has in hand (panel-float
/// spec): the standing palette, the theme, and the two style nodes
/// every section shares, resolved once per paint.
/// A reveal's ring (panel-float default 5): a box shadow of one
/// pixel's spread and no blur in the theme's primary, with no border
/// and no child, so no section's size moves. gpui-pre 0.3.12 has no
/// outline style beyond the red debugging one.
fn reveal_ring(theme: &gpui_component::Theme) -> gpui::BoxShadow {
    gpui::BoxShadow {
        color: theme.primary,
        offset: gpui::Point::default(),
        blur_radius: gpui::px(0.),
        spread_radius: gpui::px(1.),
        inset: false,
    }
}

/// What one paint of the rail's sections has in hand (panel-float
/// spec): the standing palette, the theme, and the two style nodes
/// every section shares, resolved once per paint.
/// [`Shell::section_paint`] builds it; the rail and the floating
/// Panels both read it, so a section builds the same way in either.
struct SectionPaint<'a> {
    engine: &'a dropterm::core::style_engine::StyleSet,
    palette: crate::band::ScriptPalette,
    theme: &'a gpui_component::Theme,
    /// The `panel-input` node, every field's.
    input_style: dropterm::core::style_engine::ResolvedStyle,
    /// The `output-line` node, every channel line's.
    line_style: dropterm::core::style_engine::ResolvedStyle,
    /// The members wearing the reveal ring (panel-float), by address;
    /// empty when nothing flashes.
    flashing: Vec<String>,
    shell: Entity<Shell>,
}

impl SectionPaint<'_> {
    /// A resolved slot color through the standing palette: a token by
    /// its name, a hex as written, and unset as `None`.
    fn color(&self, value: Option<&dropterm::core::slots::SlotColor>) -> Option<gpui::Hsla> {
        match value {
            Some(dropterm::core::slots::SlotColor::Token(token)) => self.palette.color(token),
            Some(dropterm::core::slots::SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
            None => None,
        }
    }
}

impl Shell {
    /// The render poll's activation transition (event-hooks spec,
    /// EH2, rides it): the keyboard/focus-loss wiring the render
    /// always owned, plus one queued Lua flip per real transition —
    /// `focus-gained` with the newly active tab, `focus-lost` with
    /// the one that lost — captured here at the flip and forwarded
    /// on the tick ([`Self::forward_lua_focus_flips`]), never from
    /// render itself. A first-ever LOST is no flip of anything
    /// gained (the seatless rest state reads LOST every frame
    /// without ever having gained).
    fn note_activation(&mut self, active: bool) {
        let prev = self.last_active;
        if prev == Some(active) {
            return;
        }
        println!(
            "dropterm: activation {} at +{}ms (frame {}) — the keyboard re-grab \
             evidence",
            if active { "GAINED" } else { "LOST" },
            self.boot.elapsed().as_millis(),
            self.frames
        );
        // The transition itself carries both halves of the
        // focus-loss wiring: GAINED arms the machine's focus latch
        // (the `LayerFocused` analog), a LOST that leaves a shown
        // surface queues the focus-loss decision for the tick —
        // never the seatless rest state, which reads LOST every
        // frame without ever having gained.
        if active {
            self.machine.focused = true;
        } else if activation_loss_queues(prev, active) {
            self.focus_lost = true;
        }
        self.last_active = Some(active);
        // The bus flip: one queue entry per real transition — a gain
        // is any move to active, a loss only a fall from a real gain
        // — and only when the dir-gate's inlet stands (a no-plugins
        // boot never queues).
        if self.lua_bus.is_some() {
            let gained = active && prev != Some(true);
            let lost = !active && prev == Some(true);
            if (gained || lost)
                && let Some(tab) = self.tabs.active_id()
            {
                self.lua_focus_flips.push((gained, tab));
            }
        }
    }

    /// Drain the queued focus flips onto the Lua bus (event-hooks
    /// spec, EH2): the pump's apply point beside the host drain —
    /// one `Emit` per flip, fire-and-forget, the same minimal
    /// `{ tab }` payload as the engine five. Steady polling queues
    /// nothing, so this is a no-op except right after a flip.
    fn forward_lua_focus_flips(&mut self) {
        for (gained, tab) in std::mem::take(&mut self.lua_focus_flips) {
            if let Some(bus) = self.lua_bus.as_ref() {
                bus.emit(
                    if gained { "focus-gained" } else { "focus-lost" },
                    serde_json::json!({ "tab": tab.0 }),
                );
            }
        }
    }

    /// The active tab's pane, if the list holds one.
    fn active_pane(&self) -> Option<Entity<TerminalPane>> {
        self.tabs
            .active_id()
            .and_then(|id| self.panes.get(&id).cloned())
    }

    /// A tab row's press: activate through the list (which clears the
    /// tab's attention marker through core's transition) — the
    /// newly active pane mounts on the next frame and takes the
    /// keyboard by construction.
    fn select_tab(&mut self, id: TabId, cx: &mut Context<Self>) {
        // A press away from an open rename commits it (the reference
        // bar's rule), then lands on the pressed row.
        self.commit_open_rename(cx);
        let previous = self.tabs.active_id();
        if self.tabs.select(id) {
            let title = self
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| tab.title.clone());
            println!(
                "dropterm: tab select -> {id:?} ({}) at +{}ms",
                title.as_deref().unwrap_or("?"),
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        }
        // Both missed-activity latches clear at the switch
        // (status-activity spec): the outgoing tab's because it
        // ceased to be active, the incoming's because activation is
        // a touch verb — the user is now looking at it.
        for tab_id in [Some(id), previous].into_iter().flatten() {
            if let Some(pane) = self.panes.get(&tab_id) {
                let engine = pane.read(cx).terminal.clone();
                engine.lock().expect("engine lock").clear_missed_activity();
            }
        }
    }

    /// The `+` affordance's press: spawn the pane, record it through
    /// core's insert, and activate — the drawer's never-empty rule
    /// keeps at least this tab alive whatever closes later.
    fn new_tab(&mut self, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        if let Some(id) = self.open_new_tab(cx) {
            println!(
                "dropterm: tab + -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The shared tail of every plain new-tab press — the `+`, the
    /// menu's New Tab row, the keybind (py-5): the configured default
    /// owns the spawn (a set, existing `default_profile` runs its
    /// preset), and the cwd composes the libcosmic `open_new_tab`
    /// way — the preset's live cwd over the active tab's cwd for a
    /// profile, the mode-threaded plain composition otherwise.
    fn open_new_tab(&mut self, cx: &mut Context<Self>) -> Option<TabId> {
        let inherited = self.active_cwd(cx);
        let command = spawn::default_spawn_command(&self.config);
        let cwd = self.default_cwd_for(&command, inherited);
        self.spawn_command_tab(cx, &command, cwd)
    }

    /// The active tab's working directory (the pane's own read), the
    /// inheritance leg of every new-tab composition.
    fn active_cwd(&self, cx: &Context<Self>) -> Option<std::path::PathBuf> {
        self.tabs
            .active_id()
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.read(cx).working_directory())
    }

    /// The cwd a plain default spawn opens in — the libcosmic
    /// `ensure_tabs`/`open_new_tab` chain (py-5): the preset's live
    /// cwd when the default resolved to a profile, else the
    /// mode-threaded plain composition over `inherited`.
    fn default_cwd_for(
        &self,
        command: &spawn::SpawnCommand,
        inherited: Option<std::path::PathBuf>,
    ) -> Option<std::path::PathBuf> {
        match command {
            spawn::SpawnCommand::Profile {
                name, cwd: preset, ..
            } => spawn::live_preset_cwd(name, preset.as_ref()).or(inherited),
            _ => spawn::plain_spawn_cwd(&self.config, None, inherited),
        }
    }

    /// The one pane-spawning body every command spawn rides (py-5) —
    /// the `+`/menu/keybind's default composition, the remote
    /// `new-tab`'s explicit one, the never-empty respawn: the record
    /// through core's insert (the config's placement), the pane
    /// booted from core's spawn resolution (the wrap, the env merge,
    /// the per-profile appearance), the spawn facts recorded on the
    /// tab — the profile id, the `--cmd` ephemeral flag — and a
    /// failed PTY closing the record back (the rollback).
    fn spawn_command_tab(
        &mut self,
        cx: &mut Context<Self>,
        command: &spawn::SpawnCommand,
        cwd: Option<std::path::PathBuf>,
    ) -> Option<TabId> {
        let id = self.tabs.spawn(self.config.new_tab_after_current);
        let request =
            view::PaneRequest::for_command(command, cwd, &self.config, &self.user_schemes);
        let profile_id = request.profile_id.clone();
        let ephemeral = matches!(command, spawn::SpawnCommand::CommandLine(_));
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            &self.config,
            request,
            self.specs.table.as_ref(),
            id,
            Some(self.signals_tx.clone()),
        ) else {
            eprintln!("dropterm: new tab's terminal failed to spawn; closing its record");
            self.tabs.close(id);
            return None;
        };
        // The keyboard's shell verbs ride the weak handle (the
        // shell-chords slice): every pane the shell spawns carries
        // its owner from the first keystroke.
        let shell = cx.entity().downgrade();
        pane.update(cx, |pane, _| pane.adopt_shell(shell));
        self.arm_pane_lua_bus(&pane, cx);
        self.panes.insert(id, pane);
        self.tabs.note_spawn_facts(id, profile_id, ephemeral);
        cx.notify();
        Some(id)
    }

    /// One keyboard shell verb (the shell-chords slice): the pane
    /// matched the chord against the reference table's defaults and
    /// handed the verb up with the key handler's own window — every
    /// arm routes to the funnel the corresponding menu pick already
    /// calls, so the keyboard and the menu can never disagree. The
    /// `pane` id addresses the tab the keys landed in (the active
    /// tab by construction — the pane holding focus is the one
    /// dispatching).
    pub(crate) fn shell_verb(
        &mut self,
        action: &crate::terminal::input::TermAction,
        pane: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use dropterm::core::tabs::{
            MoveDirection, activate_last_target, cycle_next, cycle_prev, select_tab_target,
        };
        println!(
            "dropterm: shell verb {action:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        match action {
            crate::terminal::input::TermAction::NewTab => self.new_tab(cx),
            crate::terminal::input::TermAction::NewTabHome => self.new_tab_home(cx),
            crate::terminal::input::TermAction::DuplicateTab => self.duplicate_tab(pane, cx),
            crate::terminal::input::TermAction::CloseTab => self.request_close(pane, window, cx),
            crate::terminal::input::TermAction::RenameTab => self.start_rename(pane, window, cx),
            crate::terminal::input::TermAction::NextTab
            | crate::terminal::input::TermAction::PrevTab => {
                let active = self.tabs.active_index();
                let target = if matches!(action, crate::terminal::input::TermAction::NextTab) {
                    cycle_next(self.tabs.records(), active)
                } else {
                    cycle_prev(self.tabs.records(), active)
                };
                if let Some(tab) = self.tabs.records().get(target) {
                    self.select_tab(tab.id, cx);
                }
            }
            crate::terminal::input::TermAction::MoveTabLeft
            | crate::terminal::input::TermAction::MoveTabRight => {
                let direction = if matches!(action, crate::terminal::input::TermAction::MoveTabLeft)
                {
                    MoveDirection::Left
                } else {
                    MoveDirection::Right
                };
                if self.tabs.move_by(pane, direction) {
                    println!(
                        "dropterm: tab {pane:?} moved {direction:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            crate::terminal::input::TermAction::ActivateTab(slot) => {
                let len = self.tabs.records().len();
                if let Some(index) = select_tab_target(len, usize::from(*slot))
                    && let Some(tab) = self.tabs.records().get(index)
                {
                    self.select_tab(tab.id, cx);
                }
            }
            crate::terminal::input::TermAction::ActivateLastTab => {
                let len = self.tabs.records().len();
                if let Some(index) = activate_last_target(len)
                    && let Some(tab) = self.tabs.records().get(index)
                {
                    self.select_tab(tab.id, cx);
                }
            }
            crate::terminal::input::TermAction::Settings => {
                // The toggle needs App level — the drawer's build
                // reads the shell (gc-2's finding), and this verb
                // itself lives inside a shell.update (dispatch_
                // shell_verb wraps it; `cx.entity()` only grabs the
                // handle, the borrow stays). `Window::defer` parks
                // the call to the end of the effect cycle, where the
                // menu's and gear's own callers already stand — the
                // same class of split pump's window actions take.
                let shell = cx.entity();
                window.defer(cx, move |_window, cx| {
                    Shell::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                });
            }
            crate::terminal::input::TermAction::ImagesPanel => self.open_images_panel(cx),
            // The chips band's toggle (panel-bands ruling 32): the
            // chord kept the status bar's registry row, and the band's
            // own verb meets it here.
            crate::terminal::input::TermAction::ToggleStatusBar => {
                self.toggle_band(dropterm::core::plugins_manifest::CHIPS_BAND_ID, cx);
            }
            crate::terminal::input::TermAction::ToggleBand(id) => self.toggle_band(id, cx),
            crate::terminal::input::TermAction::TogglePanelRail => self.toggle_panel_rail(cx),
            crate::terminal::input::TermAction::ToggleLeftRail => self.toggle_left_rail_setting(cx),
            crate::terminal::input::TermAction::PanelSummon(id) => {
                if let Some(line) = self.summon_panel(id, cx) {
                    println!("{line}");
                }
            }
            // A script-registered command (script-commands spec):
            // fire-and-forget into the host — the handler runs there
            // under the soft/hard bounds with `{ tab }`, and the
            // shell never waits on an answer (no reply arm exists).
            crate::terminal::input::TermAction::ScriptCommand(name) => {
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: name.clone(),
                        tab: pane.0,
                    });
            }
            crate::terminal::input::TermAction::CommandPalette => self.toggle_palette(window, cx),
            // Quit (the palette's row): the tray Quit's own action,
            // queued for the tick's dispatch — the session persists,
            // then the loop ends.
            crate::terminal::input::TermAction::Quit => self.queue_verb(cli::Action::Quit),
            // The pane-owned verbs never reach this handoff; the
            // catch-all is unreachable by dispatch_shell_verb's gate.
            _ => {}
        }
    }

    /// The home-directory new tab (`Ctrl+Shift+H`, the reference's
    /// "New tab (home directory)"): the explicit home wins over both
    /// cwd modes exactly as a `--cwd` does — the checklist's
    /// "keep their own directories in both modes" row.
    fn new_tab_home(&mut self, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        let command = spawn::default_spawn_command(&self.config);
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        if let Some(id) = self.spawn_command_tab(cx, &command, home) {
            println!(
                "dropterm: tab + home -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The side panel's toggle as one funnel (rail-settings spec): a
    /// bound chord and the palette's row write through the same planned
    /// setting as the Side panel page's switch.
    fn toggle_panel_rail(&mut self, cx: &mut Context<Self>) {
        let next = !self.config.panel_rail_enabled;
        self.write_settings(&dropterm::core::settings::PlannedWrite::PanelRailEnabled(
            next,
        ));
        cx.notify();
    }

    /// The left side panel's toggle as one funnel (left-rail spec),
    /// the right rail's shape: a bound chord and the palette's row
    /// write through the same planned setting as the Side panel
    /// page's second switch.
    fn toggle_left_rail_setting(&mut self, cx: &mut Context<Self>) {
        let next = !self.config.left_rail_enabled;
        self.write_settings(&dropterm::core::settings::PlannedWrite::LeftRailEnabled(
            next,
        ));
        cx.notify();
    }

    /// The catalog the palette opens over: the live inputs (tab
    /// titles, profile list, scheme names, custom binds) and the two
    /// extras, the bands' rows and the script commands'.
    fn palette_catalog(&self) -> Vec<dropterm::core::palette::Command> {
        let custom_binds = &self.config.custom_key_binds;
        let tab_titles: Vec<String> = self
            .tabs
            .records()
            .iter()
            .map(|tab| tab.title.clone())
            .collect();
        let scheme_names = dropterm::core::theme_source::merged_scheme_names(&self.user_schemes);
        // The extras (panel-bands ruling 15): the bands' rows, then the
        // script commands (plugin-manifest advertising), the merged
        // declared + runtime rows, searchable from launch. A declared
        // lazy plugin's row stands with no interpreter alive. The
        // label is the description (the manifest requires one); the
        // chord hint resolves through the same effective-binding the
        // keybind rows use, a bound `script/<name>` showing its chord.
        // The active tab's scope decides which rows stand
        // (profile-plugin-scope): the catalog composes at the open, so
        // the filter reads the scope then and costs nothing before.
        let scope = self.tab_scope(self.tabs.active_id());
        let mut extra = dropterm::core::palette::band_rows(self.bands.ids(), custom_binds);
        extra.extend(
            self.script_commands
                .iter()
                .filter(|row| scope.allows(row.plugin.as_deref()))
                .map(|row| dropterm::core::palette::Command {
                    id: row.id(),
                    label: if row.description.is_empty() {
                        row.name.clone()
                    } else {
                        row.description.clone()
                    },
                    section: dropterm::core::palette::Section::ScriptCommands,
                    chord: dropterm::core::keybinds::effective_binding(&row.id(), custom_binds),
                    verb: dropterm::core::palette::Verb::ScriptCommand(row.name.clone()),
                }),
        );
        // The Panels' rows (panel-float decision 15): one per standing
        // Panel, by id, after the script commands. A declared Panel's
        // row stands from its manifest alone.
        extra.extend(dropterm::core::palette::panel_rows(
            self.panels
                .rows()
                .iter()
                .map(|row| (row.id.as_str(), row.title.as_str())),
            custom_binds,
        ));
        dropterm::core::palette::compose(
            custom_binds,
            &self.config.profiles,
            &tab_titles,
            &scheme_names,
            &extra,
        )
    }

    /// The command palette's toggle — the `command_palette` chord's
    /// shell arm, and the chord again while open (the peers'
    /// `toggle_modal` rule). A pending close-confirm swallows it: one
    /// key-context modal at a time, the palette never opens over
    /// another modal (the inverse ordering cannot arise — the
    /// close-confirm is reached only through a close flow, which the
    /// palette's own rows route through the gate after the palette
    /// has closed). The catalog composes at open over the live
    /// inputs — tab titles, profile list, scheme names, custom binds
    /// — so a mid-session edit is already in the next open, and a
    /// pick that went stale while the palette stood dies in `route`.
    fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_close.is_some() {
            println!(
                "dropterm: palette chord swallowed (the close-confirm holds the modal) at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        // One thing over the terminal (settings-popup spec): while a
        // popup shows, the palette does not open.
        if self.settings.open {
            println!(
                "dropterm: palette chord swallowed (Settings shows) at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        if self.palette.is_some() {
            self.close_palette(cx);
            return;
        }
        let catalog = self.palette_catalog();
        // The palette's two callbacks — the wiring only: the pick
        // closes the palette then routes, every dismissal closes.
        let shell = cx.entity();
        let pick_shell = shell.clone();
        let on_pick: crate::palette::PickFn = std::rc::Rc::new(move |command, window, cx| {
            // Close first, then execute — activate-then-close, never
            // act-under-the-modal (the peers' rule the spec pins).
            pick_shell.update(cx, |shell, cx| {
                shell.close_palette(cx);
                shell.run_pick(command, window, cx);
            });
        });
        let on_dismiss: crate::palette::DismissFn = std::rc::Rc::new(move |_window, cx| {
            shell.update(cx, Shell::close_palette);
        });
        let row_count = catalog.len();
        let toggle = crate::palette::toggle_chord(&self.config.custom_key_binds);
        let palette = cx.new(|cx| {
            crate::palette::Palette::new(catalog, toggle, on_pick, on_dismiss, window, cx)
        });
        palette.update(cx, |palette, cx| palette.focus(window, cx));
        // The close path's repair handle, captured while the read is
        // safe: construction is complete here, and the blur path that
        // makes a close-time read panic has not armed yet.
        self.palette_focus = Some(palette.read(cx).focus_handle(cx));
        println!(
            "dropterm: command palette opened ({row_count} rows) at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.palette = Some(palette);
        cx.notify();
    }

    /// The slot-event's one emit (dialog-slot): the shell routes the
    /// dialog's press and dismissal over the bus — the SL3-proven
    /// path, the payload the contract's own type serializes.
    fn emit_slot_event(&self, event: &dropterm::core::slots::SlotEvent) {
        let Some(bus) = self.lua_bus.as_ref() else {
            println!("dropterm: plugins: slot-event dropped: the plugins host is down");
            return;
        };
        match serde_json::to_value(event) {
            Ok(payload) => bus.emit(dropterm::core::slots::SLOT_EVENT, payload),
            Err(err) => println!("dropterm: plugins: slot-event would not serialize: {err}"),
        }
    }

    /// The dialog's mount (dialog-slot spec, DS2): the render lands
    /// the drain's pending spec here — entity creation only, no
    /// window work (the keyboard is the entity's own first-paint
    /// repair, the palette's precedent). One live seat: a second
    /// mount replaces the first, logged.
    /// The drain's pending dialog mounts at the render's head
    /// (dialog-slot): the pump has no window and the mount carries
    /// none — creation only, the keyboard is the entity's own
    /// first-paint repair. The window builds the input kind's field
    /// state and moves no focus. The focus-escape latch reads after
    /// (the pump closes on it; state changes never land in a render).
    fn mount_pending_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(spec) = self.pending_dialog.take() {
            self.mount_dialog(spec, window, cx);
        }
        // The parked palette-row run (clickable-text spec, link-hooks
        // task 6): the drain's ask had no window, this point does —
        // one application with the pending dialog's.
        if let Some((tab, command)) = self.pending_row_run.take() {
            self.run_pick_on_tab(command, Some(tab), window, cx);
        }
        if self
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.read(cx).focus_escaped())
        {
            // The latch is the pump's to spend (sr-1): it closes
            // there, the repair block hands the keyboard back.
        }
    }

    fn mount_dialog(
        &mut self,
        spec: dropterm::core::slots::DialogSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            println!("dropterm: plugins: dialog replaced (one live seat)");
            self.close_dialog(cx);
        }
        // The palette beside the band's: one color source for the
        // body's spans.
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        let palette = crate::band::ScriptPalette::from_scheme(&colors);
        let shell = cx.entity();
        // The kind's dismissal, built before the spec rides into the
        // entity: the shell is the one place a payload is built. The
        // sink reports it for Escape, the scrim and Cancel; the pump
        // reports it for a focus escape, where no sink runs.
        let dismiss = dropterm::core::slots::SlotEvent {
            surface: "dialog".to_owned(),
            slot: "dialog".to_owned(),
            element_id: String::new(),
            kind: match spec.kind {
                dropterm::core::slots::DialogKind::Buttons(_) => "dismiss",
                dropterm::core::slots::DialogKind::Input { .. } => "input:dismiss",
                dropterm::core::slots::DialogKind::Pick { .. } => "pick:dismiss",
            }
            .to_owned(),
            request_id: spec.request_id.clone(),
            value: None,
        };
        self.dialog_dismiss = Some(dismiss.clone());
        let request_id = dismiss.request_id.clone();
        let on_outcome: crate::dialog_slot::DialogOutcomeFn = std::rc::Rc::new({
            let shell = shell.clone();
            let dismiss_word = dismiss.kind;
            move |outcome, _window, cx| {
                use crate::dialog_slot::DialogOutcome;
                let event = dropterm::core::slots::SlotEvent {
                    surface: "dialog".to_owned(),
                    slot: "dialog".to_owned(),
                    element_id: match &outcome {
                        DialogOutcome::Press(id) | DialogOutcome::Select(id) => id.clone(),
                        DialogOutcome::Submit(_) | DialogOutcome::Dismiss => String::new(),
                    },
                    kind: match &outcome {
                        DialogOutcome::Press(_) => "press",
                        DialogOutcome::Submit(_) => "input:submit",
                        DialogOutcome::Select(_) => "pick:select",
                        DialogOutcome::Dismiss => dismiss_word.as_str(),
                    }
                    .to_owned(),
                    request_id: request_id.clone(),
                    value: match outcome {
                        DialogOutcome::Submit(text) => Some(text),
                        _ => None,
                    },
                };
                shell.update(cx, |shell, cx| {
                    shell.emit_slot_event(&event);
                    shell.close_dialog(cx);
                });
            }
        });
        let engine = self.style_engine.borrow();
        let dialog = cx.new(|cx| {
            crate::dialog_slot::DialogSlot::new(spec, &palette, &engine, on_outcome, window, cx)
        });
        // The close path's repair handles, captured while the read is
        // safe (the palette's own shape): every one the keyboard can
        // rest on, so the repair starts from whichever holds it.
        self.dialog_focus = dialog.read(cx).keyboard_holds();
        println!(
            "dropterm: plugins: dialog opened at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.dialog = Some(dialog);
    }

    /// The dialog's dismissal — Escape, the scrim, the press's own
    /// close, the replacement, the focus escape (via the pump's
    /// latch), and the reload's drain-side close all land here. The
    /// event already went out where one was owed; this is the seat
    /// and the repair. `true` when a dialog actually closed (the
    /// caller notifies).
    /// A departed modal's repair (the palette's and the dialog's one
    /// shape): where the keyboard returns is the target — the active
    /// pane's handle, or the top popup's while one shows — and the
    /// slot drops once anything else holds the keyboard.
    fn repair_modal_focus(
        departed: &mut Option<gpui::FocusHandle>,
        target: Option<&gpui::FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(handle) = departed.take()
            && handle.is_focused(window)
        {
            if let Some(target) = target {
                target.focus(window, cx);
            }
            // Keep watching until the repair lands (anything else
            // holding the keyboard needs no repair).
            if handle.is_focused(window) {
                *departed = Some(handle);
            }
        }
    }

    /// Every departed handle of one modal through the repair: the
    /// dialog's keyboard can rest on more than one, and the hand-back
    /// must start from whichever holds it.
    fn repair_modal_focus_many(
        departed: &mut Vec<gpui::FocusHandle>,
        target: Option<&gpui::FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for handle in std::mem::take(departed) {
            let mut slot = Some(handle);
            Self::repair_modal_focus(&mut slot, target, window, cx);
            if let Some(handle) = slot {
                departed.push(handle);
            }
        }
    }

    fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if self.close_dialog_quiet() {
            cx.notify();
        }
    }

    fn close_dialog_quiet(&mut self) -> bool {
        // The pump's dismissal dies with the seat: a later close path
        // emits its own event, or nothing (a replacement).
        self.dialog_dismiss = None;
        if self.dialog.take().is_none() {
            return false;
        }
        self.dialog_focus_repair = std::mem::take(&mut self.dialog_focus);
        println!(
            "dropterm: plugins: dialog closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        true
    }

    /// The palette's dismissal — the pick's first act, the Esc/scrim/
    /// blur/toggle paths' common tail. The departed list handle rides
    /// the repair slot, captured at open: this path can run inside
    /// the palette's own entity update (the blur listener's shell
    /// update), where reading the entity panics. The render hands the
    /// keyboard back to the active pane once the element is gone.
    pub(crate) fn close_palette(&mut self, cx: &mut Context<Self>) {
        if self.palette.take().is_none() {
            return;
        }
        self.palette_focus_repair = self.palette_focus.take();
        println!(
            "dropterm: command palette dismissed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// One palette pick's landing — the palette is already closed
    /// (the pick closure's first act), and the route table's `None`
    /// is the stale pick's swallowed no-op. Every arm lands in the
    /// funnel its keybind or menu twin drives; nothing here is a new
    /// verb path.
    pub(crate) fn run_pick(
        &mut self,
        command: dropterm::core::palette::Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.tabs.active_id();
        self.run_pick_on_tab(command, active, window, cx);
    }

    /// The landing `run_pick` shares with the palette-row-by-id run
    /// (clickable-text spec, link-hooks task 6): one route, on the
    /// tab it is given — `run_pick` is its active-tab case, so the
    /// two cannot drift. The tab-menu pick is the precedent for a
    /// landing that is not the active tab's.
    fn run_pick_on_tab(
        &mut self,
        command: dropterm::core::palette::Command,
        tab: Option<TabId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::palette::Route;
        let Some(route) = crate::palette::route(
            command.verb,
            &self.config.profiles,
            self.tabs.records().len(),
        ) else {
            println!(
                "dropterm: palette pick {} went stale; swallowed at +{}ms",
                command.id,
                self.boot.elapsed().as_millis()
            );
            return;
        };
        println!(
            "dropterm: palette pick {} -> {route:?} at +{}ms",
            command.id,
            self.boot.elapsed().as_millis()
        );
        match route {
            Route::Pane(action) => {
                let pane = match tab {
                    Some(id) => self.panes.get(&id).cloned(),
                    None => self.active_pane(),
                };
                if let Some(pane) = pane {
                    pane.update(cx, |pane, cx| pane.perform_term_action(action, cx));
                }
            }
            Route::ShellVerb(action) => {
                // The palette's own registry row: the pick's close
                // already delivered the toggle's effect (open ->
                // closed); re-entering the toggle would reopen what
                // the pick just dismissed.
                if matches!(action, crate::terminal::input::TermAction::CommandPalette) {
                    return;
                }
                let Some(id) = tab.or_else(|| self.tabs.active_id()) else {
                    return;
                };
                self.shell_verb(&action, id, window, cx);
            }
            Route::CloseSweep(sweep) => {
                // The tab menu's sweep keyed on the landing tab, every
                // target through the gated front door.
                let Some(id) = tab.or_else(|| self.tabs.active_id()) else {
                    return;
                };
                for target in self.tabs.close_sweep(id, sweep) {
                    self.request_close(target, window, cx);
                }
            }
            Route::NewProfileTab(index) => self.open_profile_tab(index, cx),
            Route::SwitchProfile(index) => {
                if let Some(id) = tab.or_else(|| self.tabs.active_id()) {
                    self.switch_tab_profile(id, index, cx);
                }
            }
            Route::SelectTab(index) => {
                if let Some(tab) = self.tabs.records().get(index) {
                    self.select_tab(tab.id, cx);
                }
            }
            Route::OpenSettings(page) => {
                // App level by the gc2 structural finding — the
                // drawer's build reads the shell.
                let shell = cx.entity();
                window.defer(cx, move |_window, cx| {
                    Shell::open_settings(&shell, page, cx);
                });
            }
            Route::ApplyScheme(name) => {
                // The picker slot matching the resolved theme mode —
                // the applied theme's own bool, the pickers' per-mode
                // pairing (theming's rule).
                let write = if self.theme.1 {
                    dropterm::core::settings::PlannedWrite::ColorSchemeDark(name)
                } else {
                    dropterm::core::settings::PlannedWrite::ColorSchemeLight(name)
                };
                self.write_settings(&write);
                cx.notify();
            }
            Route::ScriptCommand(name) => {
                // The keybind funnel's own dispatch (script-commands
                // spec): fire-and-forget `RunCommand`, the landing
                // tab's id the handler's ctx. A paneless session has
                // no tab to hand the handler — one line, the pick
                // dropped (the stale-pick drop's own culture).
                let Some(id) = tab.or_else(|| self.tabs.active_id()) else {
                    println!(
                        "dropterm: palette pick script/{} dropped: no pane at +{}ms",
                        name,
                        self.boot.elapsed().as_millis()
                    );
                    return;
                };
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand { name, tab: id.0 });
            }
        }
    }

    /// The one place a row runs by id (clickable-text spec,
    /// link-hooks task 8's safety net runs here too): find the row in
    /// the live catalog, park its run for the render's window point —
    /// the drain has no window and the landing needs one, the
    /// pending-dialog's own split. `run` calls it now; the shell's
    /// drains call it through [`HostEvent::RunRow`]. No row with that
    /// id: the verdict names it and nothing is sent. The arguments
    /// ride unused until dropterm-scheme's rule lands.
    pub(crate) fn run_palette_row(
        &mut self,
        tab: TabId,
        name: &str,
        args: &[(String, String)],
        cx: &mut Context<Self>,
    ) {
        let _ = args;
        let command = self
            .palette_catalog()
            .into_iter()
            .find(|row| row.id == name);
        let Some(command) = command else {
            println!(
                "dropterm: link run: no palette row named '{name}' at +{}ms",
                self.boot.elapsed().as_millis()
            );
            self.show_link_verdict(&dropterm::core::links::no_action_named(name));
            cx.notify();
            return;
        };
        self.pending_row_run = Some((tab, command));
        cx.notify();
    }

    /// The verdict's one writer (clickable-text spec, link-hooks
    /// task 6): one short line in the chips band, the paste refusal's
    /// own seat, look and flash. A newer call replaces the older.
    pub(crate) fn show_link_verdict(&mut self, text: &str) {
        self.link_verdict = Some((text.to_owned(), Instant::now() + STATUS_REFUSAL_FLASH));
    }

    /// The hide button's door (close-button spec, R1, 2026-11-30): one
    /// press puts the terminal away through the pane-signal funnel
    /// `Ctrl+Shift+Q` itself rides, decided at the tick's window point.
    /// Never `queue_verb`: every verb passes the toggle debounce first,
    /// which can drop a hide queued right after a show. The shell keeps
    /// running; a tab, its scrollback, and its running program are
    /// intact on the next show.
    fn request_hide(&mut self) {
        println!(
            "dropterm: hide button pressed -> the hide funnel at +{}ms",
            self.boot.elapsed().as_millis()
        );
        if let Err(err) = self.signals_tx.send(view::PaneSignal::Hide) {
            println!("dropterm: hide button signal failed: {err}");
        }
    }

    /// The gated front door every user-initiated close rides — the
    /// strip's `×` and middle-click, the menu's Close rows and sweeps
    /// (the sweeps call it per target): a pinned tab refuses (warn
    /// and no-op, no dialog); with the confirm toggle on and the
    /// tab's foreground child running, the single-slot pending close
    /// arms and the in-surface modal waits for a human decision;
    /// otherwise the close runs now. The gate reads the config and
    /// the pane at request time, so a mid-session toggle flip applies
    /// to the very next close.
    fn request_close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        let Some(tab) = self.tabs.records().iter().find(|tab| tab.id == id) else {
            return;
        };
        if tab.pinned {
            println!(
                "dropterm: refusing to close pinned tab {id:?}; unpin it first at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        let running = self
            .panes
            .get(&id)
            .is_some_and(|pane| pane.read(cx).foreground_child_running());
        if tab_bar::confirm_needed(self.close_confirmation_of_tab(id), running) {
            self.pending_close = Some(id);
            self.close_confirm_focused = None;
            self.modal_focus.focus(window, cx);
            println!(
                "dropterm: close {id:?} gated -> the confirm modal armed at +{}ms",
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        } else {
            self.close_now(id, cx);
        }
    }

    /// The shared close tail every close path funnels into — the
    /// gated front door's immediate arm, the modal's Close Tab, and a
    /// shell exit (never the gate): the record closes through core's
    /// decision, the pane tears down, a pending confirm naming the
    /// tab retires (the stale guard — no later Close may act on it),
    /// and the never-empty respawn answers a last-tab close.
    fn close_now(&mut self, id: TabId, cx: &mut Context<Self>) {
        if self.pending_close == Some(id) {
            self.pending_close = None;
            self.close_confirm_focused = None;
        }
        let Some(decision) = self.tabs.close(id) else {
            return;
        };
        self.panes.remove(&id);
        // The decoded-thumbnail cache follows the data: entries for
        // paths no live ledger holds are unreachable from the panel
        // now, so they go with the tab (ra-2's retention bound).
        let pruned = Self::prune_orphaned_thumbs(&mut self.images_thumbs, &self.tabs);
        if pruned > 0 {
            println!("dropterm: {pruned} orphaned panel thumb(s) dropped with tab {id:?}");
        }
        println!(
            "dropterm: tab {id:?} closed -> {} left, active {:?} at +{}ms",
            self.tabs.records().len(),
            self.tabs.active_id(),
            self.boot.elapsed().as_millis()
        );
        if decision.respawn {
            println!(
                "dropterm: last tab closed -> the never-empty respawn at +{}ms",
                self.boot.elapsed().as_millis()
            );
            // The respawn is a no-user-context plain spawn: the
            // configured default owns it (a `default_profile` preset
            // included), exactly the libcosmic `ensure_tabs` chain.
            let command = spawn::default_spawn_command(&self.config);
            let cwd = self.default_cwd_for(&command, None);
            self.spawn_command_tab(cx, &command, cwd);
        }
        cx.notify();
    }

    /// The decoded-thumbnail cache's lifetime bound (ra-2): the
    /// images panel only ever shows ledgers that are still alive, so
    /// a cached decode whose path sits in no open tab's ledger is
    /// unreachable — it drops. The rule is the union of live ledgers
    /// (a duplicate tab shares its source's paths, so a path held by
    /// a second tab survives the first's close). Generic over the
    /// cached value so the decision pins without a decoded image.
    fn prune_orphaned_thumbs<V>(
        thumbs: &mut HashMap<std::path::PathBuf, V>,
        tabs: &tab_bar::TabList,
    ) -> usize {
        let before = thumbs.len();
        thumbs.retain(|path, _| {
            tabs.records()
                .iter()
                .any(|tab| tab.pasted_images.iter().any(|row| &row.path == path))
        });
        before - thumbs.len()
    }

    /// Cancels the pending close (the modal's Escape, scrim press, or
    /// Cancel): the slot clears and the keyboard returns to the
    /// active pane — the tab, its process, and its selection state
    /// stay untouched (the render's focus repair hands the keyboard
    /// back).
    fn cancel_pending_close(&mut self) {
        if let Some(id) = self.pending_close.take() {
            self.close_confirm_focused = None;
            println!(
                "dropterm: close {id:?} canceled (modal dismissed) at +{}ms",
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// Starts an inline rename of the tab with `id` — the row's
    /// double-click and the menu's Rename row meet here: the Kit
    /// input seeds from the tab's current title, selects its value,
    /// and takes the keyboard (the pane's cooperative claim defers);
    /// Enter commits, Escape cancels, a blur cancels (the reference
    /// bar's own routing). With no tab there is no row to host
    /// the input: a swallowed no-op.
    fn start_rename(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::panels::strip_shows_chrome(self.tabs.records().len()) {
            return;
        }
        let Some(tab) = self.tabs.records().iter().find(|tab| tab.id == id) else {
            return;
        };
        let title = tab.title.clone();
        let state = cx.new(|cx| InputState::new(window, cx).default_value(title));
        state.update(cx, |state, cx| state.select_all(window, cx));
        state.read(cx).focus_handle(cx).focus(window, cx);
        let events = cx.subscribe(
            &state,
            |shell, _state, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => shell.commit_open_rename(cx),
                InputEvent::Blur => shell.cancel_open_rename(cx),
                _ => {}
            },
        );
        self.rename = Some(RenameEdit {
            tab: id,
            state,
            _events: events,
        });
        println!(
            "dropterm: tab {id:?} rename started at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// Commits the open rename, if any — the input's Enter and every
    /// click-away path (a press on another row, a corner affordance,
    /// a menu pick, a drop): the draft becomes the tab's user rename
    /// through core, shown at once.
    fn commit_open_rename(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.rename.take() else {
            return;
        };
        self.rename_focus_repair = Some(edit.state.read(cx).focus_handle(cx));
        let draft = edit.state.read(cx).value().to_string();
        if self.tabs.commit_rename(edit.tab, &draft) {
            println!(
                "dropterm: tab {:?} renamed -> {draft:?} at +{}ms",
                edit.tab,
                self.boot.elapsed().as_millis()
            );
        }
        cx.notify();
    }

    /// Cancels the open rename, if any — the input's Escape (through
    /// the strip's key context) and its blur: the draft is discarded,
    /// it must not commit over a title arriving from outside.
    fn cancel_open_rename(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = self.rename.take() {
            self.rename_focus_repair = Some(edit.state.read(cx).focus_handle(cx));
            println!(
                "dropterm: tab {:?} rename canceled at +{}ms",
                edit.tab,
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        }
    }

    /// Ends the open rename when its input can no longer be shown
    /// (the reference bar's prune rule): the renamed tab is gone, or
    /// the strip lays no rows at all. Runs on the tick's
    /// tab-state pass.
    fn prune_rename(&mut self, cx: &mut Context<Self>) {
        let hosted = self.rename.as_ref().is_some_and(|edit| {
            crate::panels::strip_shows_chrome(self.tabs.records().len())
                && self.tabs.records().iter().any(|tab| tab.id == edit.tab)
        });
        if !hosted {
            self.cancel_open_rename(cx);
        }
    }

    /// A completed tab drag's drop (reorder): the dragged tab moves
    /// to the dropped row's index through core's reorder (the click
    /// away from an open rename commits first — the reference bar's
    /// rule).
    fn tab_moved(&mut self, dragged: TabId, to: usize, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        if self.tabs.move_to(dragged, to) {
            println!(
                "dropterm: tab {dragged:?} dragged to index {to} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        }
    }

    /// A row was pressed (tab-drag-preview): the pointer's x is the
    /// grip a lift of this tab takes, when the press becomes a drag.
    fn note_tab_press(&mut self, id: TabId, pointer_x: f32) {
        self.tab_press = Some((id, pointer_x));
    }

    /// A row lifted (tab-drag-preview): the shell holds the drag from
    /// the lift — the tab, its own index, the pointer, and the grip
    /// inside the row. The grip is the press's place in the row: the
    /// lift's own offset less the pointer's travel since the press, so
    /// the floating row keeps the hold the press gave it (GPUI's
    /// constructor reports the pointer's place at the lift, not the
    /// press). A tab the list no longer holds lifts nothing.
    fn tab_drag_started(
        &mut self,
        dragged: TabId,
        offset_x: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self.tabs.records().iter().position(|tab| tab.id == dragged) else {
            return;
        };
        let pointer_x = f32::from(window.mouse_position().x);
        let grip_x = self
            .tab_press
            .take()
            .filter(|(pressed, _)| *pressed == dragged)
            .map_or(offset_x, |(_, pressed_x)| {
                offset_x - (pointer_x - pressed_x)
            });
        self.tab_drag = Some(tab_bar::DragPreview::lift(dragged, from, pointer_x, grip_x));
        cx.notify();
    }

    /// A lifted row's pointer moved over the strip (tab-drag-preview):
    /// the landing slot and the pointer follow it, and the strip paints
    /// the rows it displaces from the next frame on.
    fn tab_drag_hover(
        &mut self,
        dragged: TabId,
        to: usize,
        pointer_x: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(preview) = self
            .tab_drag
            .as_mut()
            .filter(|preview| preview.dragged == dragged)
        else {
            return;
        };
        preview.to = to;
        preview.pointer_x = pointer_x;
        cx.notify();
    }

    /// A release over the strip (tab-drag-preview): the dragged tab
    /// lands at the slot its preview showed, through the same move a
    /// drop always made, and the preview retires with it.
    fn tab_drag_dropped(&mut self, dragged: TabId, cx: &mut Context<Self>) {
        let Some(preview) = self
            .tab_drag
            .take()
            .filter(|preview| preview.dragged == dragged)
        else {
            return;
        };
        self.tab_moved(dragged, preview.to, cx);
    }

    /// A preview whose drag GPUI no longer holds is a release off the
    /// strip: dropped here, at the render that paints the rows back —
    /// the surface may have lost the gesture without its window (a hide
    /// mid-drag), so the render is the one place every ending passes.
    /// Returns whether one dropped.
    fn settle_tab_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tab_drag.is_some() && !cx.has_active_drag() {
            self.tab_drag = None;
            return true;
        }
        false
    }

    /// One per-tab menu pick — every row's verb routed to its shell
    /// call, scoped to the clicked tab (the click away from an open
    /// rename commits first).
    fn tab_menu_pick(
        &mut self,
        id: TabId,
        pick: tab_bar::TabMenuPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use dropterm::core::tabs::CloseSweep;
        use tab_bar::TabMenuPick;
        self.commit_open_rename(cx);
        match pick {
            TabMenuPick::NewTab => self.new_tab(cx),
            TabMenuPick::Rename => self.start_rename(id, window, cx),
            TabMenuPick::Duplicate => self.duplicate_tab(id, cx),
            TabMenuPick::Pin => {
                if self.tabs.toggle_pin(id) {
                    println!(
                        "dropterm: tab {id:?} pin toggled at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabMenuPick::Move(direction) => {
                if self.tabs.move_by(id, direction) {
                    println!(
                        "dropterm: tab {id:?} moved {direction:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabMenuPick::Close => self.request_close(id, window, cx),
            TabMenuPick::CloseOthers | TabMenuPick::CloseRight => {
                // Every sweep target rides the gated front door, one
                // at a time (the running ones prompt — the single-slot
                // confirmation ends armed on the leftmost of them).
                let sweep = if pick == TabMenuPick::CloseOthers {
                    CloseSweep::Others
                } else {
                    CloseSweep::Right
                };
                for target in self.tabs.close_sweep(id, sweep) {
                    self.request_close(target, window, cx);
                }
            }
            // The section header's muted press only dismisses (the
            // GNOME rule) — nothing routes.
            TabMenuPick::SwitchProfileHeader => {}
            TabMenuPick::SwitchProfile(profile_index) => {
                self.switch_tab_profile(id, profile_index, cx);
            }
            // A plugin's `tab-menu` row (plugin-tab-menu spec): the
            // command runs on the clicked tab through the palette's
            // door, the handler's ctx `{ tab, settings }`, and nothing
            // activates the tab. The host holds the scope gate and the
            // lazy load behind the row's dispatch.
            TabMenuPick::Command(name) => {
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand { name, tab: id.0 });
            }
        }
    }

    /// A menu profile launch (py-5, the reference `NewProfileTab`):
    /// the submenu pick resolves through core's `profile_pick` — a
    /// stale index (a config edited while the menu was open) warns and
    /// no-ops — and the spawn composes the preset's live cwd over the
    /// active tab's, the `open_new_tab` chain's profile arm.
    fn open_profile_tab(&mut self, profile_index: usize, cx: &mut Context<Self>) {
        self.commit_open_rename(cx);
        let Some(command) = spawn::profile_pick(&self.config, profile_index) else {
            println!(
                "dropterm: profile launch: no profile at index {profile_index} \
                 ({} configured)",
                self.config.profiles.len()
            );
            return;
        };
        let inherited = self.active_cwd(cx);
        let cwd = match &command {
            spawn::SpawnCommand::Profile {
                name, cwd: preset, ..
            } => spawn::live_preset_cwd(name, preset.as_ref()).or(inherited),
            // profile_pick only ever builds the Profile arm.
            _ => inherited,
        };
        if let Some(id) = self.spawn_command_tab(cx, &command, cwd) {
            println!(
                "dropterm: profile tab -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
    }

    /// The menu one open shows (context-menu-rows): the live scan and
    /// the live list composed fresh at the open, over the site the pane
    /// read off the click and the scope of the tab it opened on, and,
    /// second, the listed addresses nothing declares.
    fn menu_entries(
        &self,
        site: &dropterm::core::context_menu::MenuSite,
        scope: Option<&PluginScope>,
    ) -> (Vec<dropterm::core::context_menu::MenuEntry>, Vec<String>) {
        dropterm::core::context_menu::compose_menu(
            &self.config.profiles,
            &self.plugin_manifests,
            self.config.context_menu_rows.as_deref(),
            site,
            scope,
        )
    }

    /// The More folder's live checkmark state: the two bands read
    /// `panels.ron`'s memory, the two rails the running config.
    /// Read at each open, so a stale menu never shows a stale mark.
    fn more_state(&self) -> dropterm::core::context_menu::MoreState {
        let band_visible = |id: &str| self.bands.get(id).is_some_and(|band| !band.hidden);
        dropterm::core::context_menu::MoreState {
            tab_bar_visible: band_visible(dropterm::core::plugins_manifest::SHELL_BAND_ID),
            status_bar_visible: band_visible(dropterm::core::plugins_manifest::CHIPS_BAND_ID),
            right_panel_visible: self.config.panel_rail_enabled,
            left_panel_visible: self.config.left_rail_enabled,
        }
    }

    /// The menu rows the user's list names that no plugin declares
    /// (context-menu-rows): one quiet line at each of the two moments
    /// that reveal one, the rescan and the config echo. Nothing missing
    /// is silent.
    fn note_menu_rows(&self) {
        let undeclared = self.undeclared_menu_rows();
        if !undeclared.is_empty() {
            println!("dropterm: plugins: menu rows configured but not declared: {undeclared:?}");
        }
    }

    /// The addresses `context_menu_rows` lists that no plugin declares,
    /// the list [`Self::note_menu_rows`] logs. Composed with no scope:
    /// the log reports the list as written, whatever the active tab's
    /// profile admits.
    fn undeclared_menu_rows(&self) -> Vec<String> {
        self.menu_entries(&dropterm::core::context_menu::MenuSite::default(), None)
            .1
    }

    /// One terminal context-menu pick (gpui-chrome, py-5 the profile
    /// folders) — every row's verb routed to the path its keybind
    /// uses: the clipboard and scrollback cluster through the active
    /// pane's own action funnel, the tab and settings verbs through
    /// the shell calls the tab menu's rows already use, and the two
    /// folder picks through the profile paths py-5 opened (a launch
    /// and the active tab's in-place respawn). The click away from an
    /// open rename commits first, exactly like a tab-menu pick.
    fn context_menu_pick(
        &mut self,
        pick: crate::context_menu::Pick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::context_menu::{MoreItem, PickRoute, ShellPick};
        println!(
            "dropterm: context menu pick {pick:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.commit_open_rename(cx);
        match pick {
            crate::context_menu::Pick::Item(item) => match crate::context_menu::route(item) {
                PickRoute::Pane(action) => {
                    let Some(pane) = self.active_pane() else {
                        return;
                    };
                    pane.update(cx, |pane, cx| pane.perform_term_action(action, cx));
                }
                PickRoute::Shell(ShellPick::NewTab) => self.new_tab(cx),
                PickRoute::Shell(ShellPick::RenameTab) => {
                    if let Some(id) = self.tabs.active_id() {
                        self.start_rename(id, window, cx);
                    }
                }
                PickRoute::Shell(ShellPick::DuplicateTab) => {
                    if let Some(id) = self.tabs.active_id() {
                        self.duplicate_tab(id, cx);
                    }
                }
                PickRoute::Shell(ShellPick::Quit) => self.queue_verb(cli::Action::Quit),
                // The Settings row never reaches the in-update arm: the
                // drawer's build reads the shell (the gc2 finding), so
                // the pick closure below routes it outside the update
                // borrow — this arm is unreachable for it.
                PickRoute::Shell(ShellPick::Settings) => {
                    println!("dropterm: context menu pick Settings (routed outside the update)");
                }
            },
            crate::context_menu::Pick::NewProfileTab(profile_index) => {
                self.open_profile_tab(profile_index, cx);
            }
            crate::context_menu::Pick::SwitchProfile(profile_index) => {
                if let Some(id) = self.tabs.active_id() {
                    self.switch_tab_profile(id, profile_index, cx);
                }
            }
            crate::context_menu::Pick::More(item) => match item {
                // Hide rides the hide button's own funnel — never
                // `queue_verb` (the toggle debounce can drop a hide
                // queued right after a show); the toggles land in the
                // same funnels their chords and palette rows use.
                MoreItem::HideDropTerm => self.request_hide(),
                MoreItem::ShowTabBar => {
                    self.toggle_band(dropterm::core::plugins_manifest::SHELL_BAND_ID, cx);
                }
                MoreItem::ShowStatusBar => {
                    self.toggle_band(dropterm::core::plugins_manifest::CHIPS_BAND_ID, cx);
                }
                MoreItem::ShowCommandPalette => self.toggle_palette(window, cx),
                MoreItem::ShowRightSidePanel => self.toggle_panel_rail(cx),
                MoreItem::ShowLeftSidePanel => self.toggle_left_rail_setting(cx),
            },
            crate::context_menu::Pick::Command(pick) => {
                // The palette pick's own rule (script-commands): a
                // paneless session has no tab to hand the handler —
                // one line, the pick dropped. The host dispatches by
                // name, as the palette does; the plugin id stops here.
                let Some(id) = self.tabs.active_id() else {
                    println!(
                        "dropterm: context menu pick {}/{} dropped: no pane at +{}ms",
                        pick.plugin,
                        pick.command,
                        self.boot.elapsed().as_millis()
                    );
                    return;
                };
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunMenuCommand {
                        name: pick.command,
                        tab: id.0,
                        site: pick.site,
                    });
            }
        }
    }

    /// The one path every profile write takes (`write_config`'s
    /// discipline for the list-shaped key): persist through core,
    /// the echo drives every apply.
    pub(crate) fn write_profile(&mut self, write: &dropterm::core::settings::ProfileWrite) {
        println!(
            "dropterm: profile write at +{}ms",
            self.boot.elapsed().as_millis()
        );
        if let Err(err) = write.persist(&dropterm::core::config::store::store_dir(), &self.config) {
            eprintln!("dropterm: failed to persist profile write: {err}");
        }
    }

    /// The Profiles page's gestures, each one landing in core's
    /// model and (at most) one write — the libcosmic arms' rules
    /// verbatim, the draft lock held by the disabled rendering (no
    /// list gesture is reachable while a draft is open).
    pub(crate) fn profile_select(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(profile) = self.config.profiles.get(index) {
            self.settings.profile_selection = Some(index);
            self.settings.profile_draft =
                Some(dropterm::core::settings::ProfileDraft::edit(index, profile));
            cx.notify();
        }
    }

    pub(crate) fn profile_add(&mut self, cx: &mut Context<Self>) {
        self.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        cx.notify();
    }

    pub(crate) fn profile_clone(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(source) = self.config.profiles.get(index) {
            self.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::clone_of(
                source,
                &self.config.profiles,
            ));
            cx.notify();
        }
    }

    pub(crate) fn profile_draft_field(
        &mut self,
        field: dropterm::core::settings::ProfileField,
        text: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            draft.set_field_text(field, text);
            cx.notify();
        }
    }

    /// A scheme pick buffers into the draft (the recolor lands on
    /// Save) and retires the scheme's stale error.
    pub(crate) fn profile_draft_scheme(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(pick) = dropterm::core::settings::profile_scheme_write(row, &self.user_schemes)
            && let Some(draft) = self.settings.profile_draft.as_mut()
        {
            draft.scheme = pick.field_value();
            draft
                .errors
                .retain(|(at, _)| *at != dropterm::core::settings::ProfileField::Scheme);
            cx.notify();
        }
    }

    /// A font-family pick buffers into the draft through the one pure
    /// rule, read against the list the dropdown was built from (the
    /// drawer's scan, held here so a click never resolves against a
    /// list it did not show). A stale row writes nothing.
    pub(crate) fn profile_draft_font_name(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(pick) =
            dropterm::core::settings::profile_font_write(row, &self.settings.font_families)
            && let Some(draft) = self.settings.profile_draft.as_mut()
        {
            draft.font_name = pick.field_value();
            cx.notify();
        }
    }

    /// A confirmed row of one of the form's "Input and suggestions"
    /// dropdowns (per-profile settings, profile-pane-options O5). The
    /// row resolves through the field's own fixed row list — a
    /// boolean's "Use the global setting / On / Off", the mode's "Use
    /// the global setting / Rich / Native" — and writes the draft's
    /// field; every dropdown of the section shares this one handler,
    /// keyed by its field. A stale row, a field without a dropdown, or
    /// no draft open writes nothing and opens none.
    pub(crate) fn profile_draft_pick(
        &mut self,
        field: dropterm::core::settings::ProfileField,
        row: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            match field {
                dropterm::core::settings::ProfileField::InputMode => {
                    if let Some(pick) = dropterm::core::settings::profile_mode_write(row) {
                        draft.input_mode = pick.field_value();
                        cx.notify();
                    }
                }
                field => {
                    if let Some(pick) = dropterm::core::settings::profile_boolean_write(row)
                        && draft.set_boolean_pick(field, pick.field_value())
                    {
                        cx.notify();
                    }
                }
            }
        }
    }

    /// The opacity override's pick (the follow-global toggle with the
    /// slider beside it): off writes `None`, on writes the slider's
    /// figure, and the model retires the field's stale error. With no
    /// draft open, nothing moves.
    pub(crate) fn profile_draft_opacity(&mut self, on: bool, value: u8, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            draft.set_opacity_override(on, value);
            cx.notify();
        }
    }

    /// One press on the profile form's plugin pick list
    /// (profile-plugin-scope): the draft's list moves through the one
    /// pure rule, read against the live scan. With no draft open,
    /// nothing moves.
    pub(crate) fn profile_draft_plugin_toggle(
        &mut self,
        id: &str,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let scanned: Vec<&str> = self
            .plugin_manifests
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect();
        let Some(draft) = self.settings.profile_draft.as_mut() else {
            return;
        };
        draft.plugins = dropterm::core::settings::plugin_pick_toggle(
            &scanned,
            draft.plugins.as_deref(),
            id,
            checked,
        );
        cx.notify();
    }

    pub(crate) fn profile_draft_env_add(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            draft
                .env_rows
                .push(dropterm::core::settings::ProfileEnvRow::default());
            draft.errors.clear();
            cx.notify();
        }
    }

    pub(crate) fn profile_draft_env_remove(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.profile_draft.as_mut() {
            // A stale index (the "-" button's capture double-fired
            // before the re-render) removes nothing, never panics —
            // the guarded core remove (ra-3).
            if draft.remove_env_row(index) {
                draft.errors.clear();
                cx.notify();
            }
        }
    }

    /// The transactional commit: one plan, at most one whole-list
    /// write plus the paired rename cascade, then the form closes on
    /// the row it wrote; an invalid Save writes nothing and errors
    /// every offending field at once.
    pub(crate) fn profile_draft_save(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.settings.profile_draft.clone() else {
            return;
        };
        let pre_append_len = self.config.profiles.len();
        let plan = dropterm::core::settings::plan_profile_save(
            &draft,
            &self.config.profiles,
            self.config.default_profile.as_deref(),
            &self.user_schemes,
        );
        match plan {
            dropterm::core::settings::ProfileSavePlan::Write {
                profiles,
                default_after_rename,
            } => {
                self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(profiles));
                if let Some(new_default) = default_after_rename {
                    self.write_profile(&dropterm::core::settings::ProfileWrite::DefaultProfile(
                        Some(new_default),
                    ));
                }
                self.settings.profile_selection = Some(
                    dropterm::core::settings::selection_after_save(&draft.mode, pre_append_len),
                );
                self.settings.profile_draft = None;
                println!(
                    "dropterm: profile saved at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            dropterm::core::settings::ProfileSavePlan::Invalid { errors } => {
                if let Some(open) = self.settings.profile_draft.as_mut() {
                    open.errors = errors;
                }
                println!(
                    "dropterm: profile save rejected (fields erroring) at +{}ms",
                    self.boot.elapsed().as_millis()
                );
            }
            // A stale edit or an unchanged draft closes clean — the
            // list moved under the form, or Save had nothing to do.
            _ => {
                self.settings.profile_draft = None;
            }
        }
        cx.notify();
    }

    pub(crate) fn profile_draft_cancel(&mut self, cx: &mut Context<Self>) {
        self.settings.profile_draft = None;
        cx.notify();
    }

    /// The Plugins page's accept gesture (profile-contrib PR3): the
    /// offer is re-read from the live scan and re-planned against the
    /// live list — `offer_plan`, the core's — so nothing the card
    /// showed when it rendered is trusted at the click. A `Write`
    /// lands through the one profile write path, the two calls the
    /// form's Save makes, and the config echo's reload refreshes every
    /// profile consumer, the page's cards included. Every other plan is
    /// one line and no write.
    pub(crate) fn profile_offer_accept(
        &mut self,
        plugin_id: &str,
        offer_id: &str,
        cx: &mut Context<Self>,
    ) {
        let Some((declared, plan)) = dropterm::core::plugins_manifest::offer_plan(
            &self.plugin_manifests,
            plugin_id,
            offer_id,
            &self.config.profiles,
            self.config.default_profile.as_deref(),
            &self.user_schemes,
        ) else {
            println!(
                "dropterm: plugins: profile '{offer_id}' from plugin '{plugin_id}' is no \
                 longer declared; nothing written"
            );
            return;
        };
        let name = declared.profile.name.trim().to_owned();
        let written = match plan {
            dropterm::core::settings::ProfileSavePlan::Write {
                profiles,
                default_after_rename,
            } => Some((profiles, default_after_rename)),
            dropterm::core::settings::ProfileSavePlan::Unchanged => {
                println!(
                    "dropterm: plugins: profile '{name}' from plugin '{plugin_id}' already \
                     matches; nothing written"
                );
                None
            }
            dropterm::core::settings::ProfileSavePlan::Invalid { errors } => {
                println!(
                    "dropterm: plugins: profile '{name}' from plugin '{plugin_id}' refused by \
                     the profile form: {}; nothing written",
                    errors.first().map_or_else(
                        || "an empty rejection".to_owned(),
                        |(_, error)| error.message().to_owned()
                    )
                );
                None
            }
            dropterm::core::settings::ProfileSavePlan::StaleEdit => {
                println!(
                    "dropterm: plugins: profile '{name}' from plugin '{plugin_id}' has no row \
                     left to update; nothing written"
                );
                None
            }
        };
        let Some((profiles, default_after_rename)) = written else {
            return;
        };
        let verb =
            if dropterm::core::settings::profile_named(&self.config.profiles, &name).is_some() {
                "updated"
            } else {
                "added"
            };
        self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(profiles));
        if let Some(new_default) = default_after_rename {
            self.write_profile(&dropterm::core::settings::ProfileWrite::DefaultProfile(
                Some(new_default),
            ));
        }
        println!("dropterm: plugins: profile '{name}' {verb} from plugin '{plugin_id}'");
        cx.notify();
    }

    /// The delete cluster: Arm swaps the armed row (single-row
    /// arming), Confirm deletes through the plan (one whole-list
    /// write plus the paired auto-clear), Keep disarms.
    pub(crate) fn profile_delete_arm(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settings.profile_delete_armed =
            (self.settings.profile_delete_armed != Some(index)).then_some(index);
        cx.notify();
    }

    pub(crate) fn profile_delete_confirm(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settings.profile_delete_armed = None;
        if let Some((profiles, paired)) = dropterm::core::settings::plan_profile_delete(
            &self.config.profiles,
            index,
            self.config.default_profile.as_deref(),
        ) {
            self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(profiles));
            if let Some(write) = paired {
                self.write_profile(&write);
            }
        }
        cx.notify();
    }

    pub(crate) fn profile_delete_keep(&mut self, cx: &mut Context<Self>) {
        self.settings.profile_delete_armed = None;
        cx.notify();
    }

    pub(crate) fn profile_reorder(
        &mut self,
        index: usize,
        direction: dropterm::core::settings::ReorderDirection,
        cx: &mut Context<Self>,
    ) {
        // A boundary press plans nothing (the model's own no-op).
        if let Some(write) =
            dropterm::core::settings::plan_profile_reorder(&self.config.profiles, index, direction)
        {
            self.write_profile(&dropterm::core::settings::ProfileWrite::Profiles(write));
        }
        cx.notify();
    }

    /// The default-profile picker's pick: commit on change through
    /// the module's planner (a stale index rejects inside).
    pub(crate) fn profile_pick_default(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(write) =
            dropterm::core::settings::default_picker_write(&self.config.profiles, row)
        {
            self.write_profile(&write);
        }
        cx.notify();
    }

    /// The store every keybinds read and write goes to: a test's, else the
    /// real one (`write_settings`'s rule).
    fn keybinds_store_dir(&self) -> std::path::PathBuf {
        // A test that reached the keybinds without a scratch store would
        // read a person's `keybinds.ron`, and the whole-map write replaces
        // the file's one key. Refused before the directory is answered.
        #[cfg(test)]
        assert!(
            self.settings_dir.is_some(),
            "a test's keybinds read or write needs a scratch store: set `settings_dir`"
        );
        self.settings_dir
            .clone()
            .unwrap_or_else(dropterm::core::config::store::store_dir)
    }

    /// The map a keybinds gesture plans from: the file's current map when
    /// it parses, else the running config's. The config lags the file
    /// while a hand edit's echo is pending, and until a later echo lands
    /// when the echo's quiet window dropped the first one, so a gesture
    /// that planned from the config would write the lagging map back over
    /// the file and erase the hand edit. The file's map is never behind
    /// the config: a Settings write persists before it lands.
    fn key_binds_to_plan_from(
        &self,
    ) -> std::collections::BTreeMap<String, dropterm::core::keybinds::Binding> {
        dropterm::core::config::store::peek(
            &self
                .keybinds_store_dir()
                .join(dropterm::core::config::store::KEYBINDS_FILE),
        )
        .map_or_else(
            || self.config.custom_key_binds.clone(),
            |section: dropterm::core::config::KeybindsSection| section.custom_key_binds,
        )
    }

    /// The one path every keybinds write takes: persist the whole
    /// `custom_key_binds` map to the store a test names, else the real
    /// one (`write_settings`'s rule, so no test's keybinds write can
    /// touch a person's config file). Once the file took it, the map
    /// lands on the running config and every standing pane at once (the
    /// rail keys' exception, keybind-clear KC6): the echo drops the
    /// signal of a write that lands inside its quiet window, and a
    /// write that only persisted left the running config behind the
    /// file for the next gesture to plan from. Answers whether the file
    /// took the write; a failed persist applies nothing.
    fn write_keybinds(
        &mut self,
        write: &dropterm::core::settings::KeybindsWrite,
        cx: &mut Context<Self>,
    ) -> bool {
        println!(
            "dropterm: keybinds write ({} custom entr{}) at +{}ms",
            write.0.len(),
            if write.0.len() == 1 { "y" } else { "ies" },
            self.boot.elapsed().as_millis()
        );
        let dir = self.keybinds_store_dir();
        if let Err(err) = write.persist(&dir) {
            eprintln!("dropterm: failed to persist keybinds write: {err}");
            return false;
        }
        self.config.custom_key_binds.clone_from(&write.0);
        self.hand_the_fleet_its_binds(cx);
        true
    }

    /// The Keybindings page's gestures (the libcosmic arms' rules):
    /// arm a row's capture (clearing any standing conflict), disarm,
    /// revert a row's custom entry (its defaults come back at once),
    /// clear a row's binding (the empty-key entry; no chord
    /// fires the action until the entry goes), and buffer the search
    /// box. A committed write reaches the running config and every open
    /// tab at once (keybind-clear KC6).
    pub(crate) fn keybind_capture_start(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.keybind_conflict = None;
        println!("dropterm: keybind capture armed for {id}");
        self.settings.keybind_capture = Some(id);
        // The drawer holds the keyboard while armed: its focus handle
        // takes it, the pane's claim resumes when the capture ends.
        self.settings_capture_focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn keybind_capture_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keybind_capture_disarm(cx);
        // The keyboard returns to the open popup (settings-popup spec:
        // the capture's hand-off has a seat to leave from), or, with
        // none showing, to the active pane (the modal repair's rule).
        if let Some(popup) = self.top_popup_focus() {
            popup.focus(window, cx);
        } else if let Some(pane) = self.active_pane() {
            pane.read(cx).focus_handle().focus(window, cx);
        }
    }

    /// The armed capture's end with no focus move, for the close
    /// action's first layer (Escape while armed): the popup's handle
    /// already holds the keyboard there, since arming focused it.
    pub(crate) fn keybind_capture_disarm(&mut self, cx: &mut Context<Self>) {
        println!("dropterm: keybind capture canceled");
        self.settings.keybind_capture = None;
        cx.notify();
    }

    /// The armed capture's key gate — every press the drawer sees
    /// while armed: Escape cancels, bare modifiers stay armed, any
    /// other chord commits through the verdict (the conflict shown
    /// inline, the write only on Commit).
    pub(crate) fn keybind_capture_key(
        &mut self,
        keystroke: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.settings.keybind_capture.clone() else {
            return;
        };
        if keystroke.key == "escape" {
            self.keybind_capture_end(window, cx);
            return;
        }
        let Some(key) = dropterm::core::keybinds::capture_key_name(&keystroke.key) else {
            return;
        };
        let mut modifiers = Vec::new();
        if keystroke.modifiers.control {
            modifiers.push(dropterm::core::keybinds::ModifierName::Ctrl);
        }
        if keystroke.modifiers.shift {
            modifiers.push(dropterm::core::keybinds::ModifierName::Shift);
        }
        if keystroke.modifiers.alt {
            modifiers.push(dropterm::core::keybinds::ModifierName::Alt);
        }
        if keystroke.modifiers.platform {
            modifiers.push(dropterm::core::keybinds::ModifierName::Super);
        }
        let binding = dropterm::core::keybinds::Binding { modifiers, key };
        // The gate and the plan read one map: the file's, which a hand
        // edit not yet echoed has ahead of the running config.
        let current = self.key_binds_to_plan_from();
        match dropterm::core::keybinds::capture_verdict(
            &id,
            &binding,
            &current,
            &self.script_commands,
        ) {
            dropterm::core::keybinds::CaptureVerdict::Commit => {
                let write =
                    dropterm::core::keybinds::with_custom_binding(&current, &id, binding.clone());
                if self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write), cx) {
                    println!(
                        "dropterm: keybind captured for {id}: {}",
                        dropterm::core::keybinds::binding_display(&binding)
                    );
                }
                self.keybind_capture_end(window, cx);
            }
            // Already the row's own: a silent disarm.
            dropterm::core::keybinds::CaptureVerdict::Own => {
                self.keybind_capture_end(window, cx);
            }
            dropterm::core::keybinds::CaptureVerdict::Conflict(holder) => {
                self.settings.keybind_conflict = Some((id, holder));
                cx.notify();
            }
            dropterm::core::keybinds::CaptureVerdict::Unsupported => {
                eprintln!("dropterm: captured chord cannot be stored; dropping capture");
                self.keybind_capture_end(window, cx);
            }
        }
    }

    pub(crate) fn keybind_revert(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.keybind_conflict = None;
        let write =
            dropterm::core::keybinds::without_custom_binding(&self.key_binds_to_plan_from(), id);
        if self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write), cx) {
            println!("dropterm: keybind reverted for {id}");
        }
        cx.notify();
    }

    /// The Keybindings page's Clear (keybind-clear KD3, KD4): the row's
    /// entry becomes the cleared one, so no chord fires the action
    /// until a capture or a Revert replaces the entry. Revert's twin:
    /// the conflict line goes, the whole map is written, one log line.
    pub(crate) fn keybind_clear(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.keybind_conflict = None;
        let write =
            dropterm::core::keybinds::with_cleared_binding(&self.key_binds_to_plan_from(), id);
        if self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write), cx) {
            println!("dropterm: keybind cleared for {id}");
        }
        cx.notify();
    }

    pub(crate) fn keybind_search(&mut self, text: String, cx: &mut Context<Self>) {
        self.settings.keybind_search = text;
        cx.notify();
    }

    /// The sidebar search's one funnel (settings-search SS2): a
    /// query's start pins the origin page, its clear lands on the
    /// page the selection rule names — the picked page, else the
    /// origin (assumption 4). Display-only state: nothing writes.
    pub(crate) fn settings_search(&mut self, text: String, cx: &mut Context<Self>) {
        if self.settings.search.is_empty() && !text.is_empty() {
            self.settings.search_origin = self.settings.page;
            self.settings.search_picked = None;
        } else if !self.settings.search.is_empty() && text.is_empty() {
            self.settings.page = dropterm::core::settings::page_after_clear(
                self.settings.search_picked,
                self.settings.search_origin,
            );
            self.settings.search_picked = None;
        }
        self.settings.search = text;
        cx.notify();
    }

    /// Duplicates the tab with `source` (the menu's row): a fresh
    /// plain-shell pane in its cwd carrying its rename pin, landing
    /// after the active tab and activated (the record through core;
    /// the pane through the one spawning body — always a plain shell,
    /// never the default profile, ruling 1's duplicate leg).
    fn duplicate_tab(&mut self, source: TabId, cx: &mut Context<Self>) {
        let cwd = self
            .panes
            .get(&source)
            .and_then(|pane| pane.read(cx).working_directory());
        let id = self.tabs.spawn_duplicate(source);
        let command = spawn::SpawnCommand::Shell(self.config.resolved_shell());
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            &self.config,
            view::PaneRequest::for_command(&command, cwd, &self.config, &self.user_schemes),
            self.specs.table.as_ref(),
            id,
            Some(self.signals_tx.clone()),
        ) else {
            eprintln!("dropterm: duplicate tab's terminal failed to spawn; closing its record");
            self.tabs.close(id);
            return;
        };
        let shell = cx.entity().downgrade();
        pane.update(cx, |pane, _| pane.adopt_shell(shell));
        self.arm_pane_lua_bus(&pane, cx);
        self.panes.insert(id, pane);
        self.tabs.note_spawn_facts(id, None, false);
        println!(
            "dropterm: tab {source:?} duplicated -> {id:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// One forwarded tab verb's application (py-5), at the tick's
    /// apply point where pane spawning's App context lives — the
    /// libcosmic dispatch's semantics verbatim: close and rename are
    /// quiet state edits (nothing re-shows), while new-tab, select,
    /// duplicate, and switch-profile show the surface through the
    /// same show path a `new-tab` takes (mid-slide-out included).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn apply_tab_verb(
        &mut self,
        action: cli::Action,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        match action {
            cli::Action::NewTab { cwd, cmd, profile } => {
                self.open_remote_tab(cwd.as_ref(), cmd, profile, actions, cx);
            }
            cli::Action::CloseTab { tab_index } => self.close_remote_tab(tab_index, cx),
            cli::Action::SelectTab { index } => self.select_remote_tab(index, cx, actions),
            cli::Action::RenameTab { title, tab_index } => {
                self.rename_remote_tab(&title, tab_index, cx);
            }
            cli::Action::DuplicateTab { tab_index } => {
                self.duplicate_remote_tab(tab_index, actions, cx);
            }
            cli::Action::SwitchProfileTab { profile, tab_index } => {
                self.switch_remote_profile_tab(&profile, tab_index, actions, cx);
            }
            // The surface verbs never queue here.
            _ => {}
        }
    }

    /// The remote `new-tab`'s spawn (the libcosmic `spawn_remote_tab`
    /// port): `--cmd` wins its arm outright, `--profile` resolves
    /// against the live config (a gone name warns and spawns the
    /// plain shell), an explicit `--cwd` keeps the spawn a plain
    /// shell even under a default profile (the user overrode the
    /// preset wholesale), and the bare remainder is the one branch
    /// the configured default owns. The cwd composes per arm — the
    /// explicit live directory over the preset's over the active
    /// tab's — and the spawn rides the one spawning body.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn open_remote_tab(
        &mut self,
        cwd: Option<&std::path::PathBuf>,
        cmd: Option<String>,
        profile: Option<String>,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        // Flag presence, not live-ness: an explicit --cwd guards the
        // plain-shell branch even when the directory turns out dead
        // (the user asked for an override; a dead one warns and
        // degrades within that override, never back to the default
        // profile).
        let explicit_cwd = cwd.is_some();
        let explicit = spawn::live_dir("--cwd", cwd);
        let inherited = self.active_cwd(cx);
        let command = match (cmd, profile) {
            (Some(line), _) => spawn::SpawnCommand::CommandLine(line),
            (None, Some(name)) => dropterm::core::profile::find(&self.config.profiles, &name)
                .map_or_else(
                    || {
                        println!("dropterm: no profile named {name}; spawning the shell instead");
                        spawn::SpawnCommand::Shell(self.config.resolved_shell())
                    },
                    |profile| spawn::SpawnCommand::Profile {
                        name: profile.name.clone(),
                        command: profile.command.clone(),
                        cwd: profile.cwd.clone(),
                        env: profile.env.clone(),
                    },
                ),
            (None, None) if explicit_cwd => {
                spawn::SpawnCommand::Shell(self.config.resolved_shell())
            }
            (None, None) => spawn::default_spawn_command(&self.config),
        };
        let spawn_cwd = match &command {
            spawn::SpawnCommand::Profile {
                name, cwd: preset, ..
            } => explicit
                .clone()
                .or_else(|| spawn::live_preset_cwd(name, preset.as_ref()))
                .or(inherited.clone()),
            spawn::SpawnCommand::CommandLine(_) => {
                dropterm::core::tabs::resolve_new_tab_cwd(explicit, inherited)
            }
            spawn::SpawnCommand::Shell(_) => {
                spawn::plain_spawn_cwd(&self.config, explicit, inherited)
            }
        };
        if let Some(id) = self.spawn_command_tab(cx, &command, spawn_cwd) {
            println!(
                "dropterm: remote new-tab -> {id:?} ({} tabs) at +{}ms",
                self.tabs.records().len(),
                self.boot.elapsed().as_millis()
            );
        }
        self.show_intent(cx, actions);
    }

    /// The remote `close-tab` (the libcosmic `close_remote_tab`
    /// port): the 1-based `--tab-index` resolves through core —
    /// absent means the active tab — and the close rides the same
    /// gated decision the front door runs, windowless (the modal's
    /// render arm-completion takes the keyboard when it paints). An
    /// unresolvable target warns and no-ops: the fire-and-forget call
    /// has no reply to carry the failure.
    fn close_remote_tab(&mut self, tab_index: Option<usize>, cx: &mut Context<Self>) {
        let len = self.tabs.records().len();
        match dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index()) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                self.request_close_windowless(id, cx);
            }
            None => {
                println!("dropterm: close-tab: no tab at --tab-index {tab_index:?} ({len} open)");
            }
        }
    }

    /// The gated close's windowless arm (py-5): the same decision the
    /// front door runs — a pinned tab refuses (warn, no-op), a
    /// running foreground child under the confirm toggle arms the
    /// modal, everything else closes now — but with no window on the
    /// stack the modal's focus claim cannot run here; the render's
    /// arm-completion takes the keyboard when the modal first paints.
    fn request_close_windowless(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.records().iter().find(|tab| tab.id == id) else {
            return;
        };
        if tab.pinned {
            println!(
                "dropterm: refusing to close pinned tab {id:?}; unpin it first at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        let running = self
            .panes
            .get(&id)
            .is_some_and(|pane| pane.read(cx).foreground_child_running());
        if tab_bar::confirm_needed(self.close_confirmation_of_tab(id), running) {
            self.pending_close = Some(id);
            self.close_confirm_focused = None;
            println!(
                "dropterm: close {id:?} gated -> the confirm modal armed (windowless) \
                 at +{}ms",
                self.boot.elapsed().as_millis()
            );
            cx.notify();
        } else {
            self.close_now(id, cx);
        }
    }

    /// The remote `select-tab`: the strict 1-based `N` resolves
    /// through core, the activation rides the list's own select
    /// (attention retirement included), and the surface shows — an
    /// unresolvable target is a quiet no-op (nothing re-shows; a
    /// script's failed select must not disturb what the user is
    /// looking at).
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn select_remote_tab(
        &mut self,
        one_based: usize,
        cx: &Context<Self>,
        actions: &mut Vec<Action>,
    ) {
        match dropterm::core::tabs::select_tab_target(self.tabs.records().len(), one_based) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                if self.tabs.select(id) {
                    println!(
                        "dropterm: select-tab {one_based} -> {id:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                }
                self.show_intent(cx, actions);
            }
            None => println!(
                "dropterm: select-tab: no tab at index {one_based} ({} open)",
                self.tabs.records().len()
            ),
        }
    }

    /// The remote `rename-tab`: the target resolves like close-tab's,
    /// any inline rename open on that tab is discarded first (a
    /// pending draft must not commit over the remote title), then
    /// core's `commit_rename` applies the payload — a non-empty TITLE
    /// pins the override, the empty TITLE clears it. Quiet.
    fn rename_remote_tab(&mut self, title: &str, tab_index: Option<usize>, cx: &mut Context<Self>) {
        let len = self.tabs.records().len();
        match dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index()) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                if self.rename.as_ref().is_some_and(|edit| edit.tab == id) {
                    self.rename = None;
                }
                self.tabs.commit_rename(id, title);
                println!(
                    "dropterm: rename-tab -> {id:?} {:?} at +{}ms",
                    title,
                    self.boot.elapsed().as_millis()
                );
                cx.notify();
            }
            None => {
                println!("dropterm: rename-tab: no tab at --tab-index {tab_index:?} ({len} open)");
            }
        }
    }

    /// The remote `duplicate-tab`: the target — absent means the
    /// active tab — resolves through core; an explicit but
    /// unresolvable index warns and degrades to the active tab (the
    /// same source the warning names). The spawn rides the menu's own
    /// `duplicate_tab` body (after-active landing, activation, the
    /// fresh-shell-in-cwd rule), and the surface shows.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn duplicate_remote_tab(
        &mut self,
        tab_index: Option<usize>,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        let len = self.tabs.records().len();
        let target =
            dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index());
        if target.is_none() && tab_index.is_some() {
            println!(
                "dropterm: duplicate-tab: no tab at --tab-index {tab_index:?} ({len} open); \
                 duplicating the active tab instead"
            );
        }
        let source = target
            .or(Some(self.tabs.active_index()))
            .and_then(|index| self.tabs.records().get(index))
            .map(|tab| tab.id);
        if let Some(source) = source {
            self.duplicate_tab(source, cx);
        }
        self.show_intent(cx, actions);
    }

    /// The remote `switch-profile-tab`: the name resolves exactly and
    /// case-sensitively against the live config, the target like
    /// every remote tab verb's; the respawn rides the shared in-place
    /// body. Unresolvable inputs warn and edit nothing — unlike
    /// duplicate-tab there is no sensible bare fallback — while the
    /// surface half still shows.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn switch_remote_profile_tab(
        &mut self,
        profile: &str,
        tab_index: Option<usize>,
        actions: &mut Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        let Some(profile_index) = self
            .config
            .profiles
            .iter()
            .position(|candidate| candidate.name == profile)
        else {
            println!("dropterm: switch-profile-tab: no profile named {profile}");
            self.show_intent(cx, actions);
            return;
        };
        let len = self.tabs.records().len();
        let Some(target) =
            dropterm::core::tabs::remote_target_index(len, tab_index, self.tabs.active_index())
        else {
            println!(
                "dropterm: switch-profile-tab: no tab at --tab-index {tab_index:?} \
                 ({len} open)"
            );
            self.show_intent(cx, actions);
            return;
        };
        let id = self.tabs.records()[target].id;
        self.switch_tab_profile(id, profile_index, cx);
        self.show_intent(cx, actions);
    }

    /// The in-place profile respawn (py-5, the libcosmic
    /// `switch_tab_profile` port): the tab keeps its slot, activation
    /// state, and sticky user rename while its pane is replaced by a
    /// fresh PTY running the preset — the respawn cwd is the preset's
    /// live directory when it has one, else the tab's own — and the
    /// field half lands through core's `plan_respawn`. A failed PTY
    /// keeps the live tab untouched.
    fn switch_tab_profile(&mut self, id: TabId, profile_index: usize, cx: &mut Context<Self>) {
        let Some(command) = spawn::profile_pick(&self.config, profile_index) else {
            return;
        };
        let spawn::SpawnCommand::Profile {
            name, cwd: preset, ..
        } = &command
        else {
            return;
        };
        let respawn_cwd = spawn::live_preset_cwd(name, preset.as_ref()).or_else(|| {
            self.panes
                .get(&id)
                .and_then(|pane| pane.read(cx).working_directory())
        });
        let old_override = self
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.title_override.clone());
        let request = view::PaneRequest::for_command(
            &command,
            respawn_cwd.clone(),
            &self.config,
            &self.user_schemes,
        );
        // The repair seed, captured before the swap: the outgoing
        // pane's keyboard dangles with its handle (the window's focus
        // id stays on the unmounted element — nothing blurs it), and
        // the incoming pane's claim defers to the holder. The render's
        // repair consumes the slot (the rename input's own shape).
        let departed_focus = self.panes.get(&id).map(|pane| pane.read(cx).focus_handle());
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            &self.config,
            request,
            self.specs.table.as_ref(),
            id,
            Some(self.signals_tx.clone()),
        ) else {
            eprintln!("dropterm: profile respawn's terminal failed to spawn; keeping the live tab");
            return;
        };
        // The swap: the old pane drops with its entry (the child dies
        // the close path's own way), and the respawn's field half —
        // the resolved title, the kept pin, the persistent profile
        // seat — lands through core's plan.
        let shell = cx.entity().downgrade();
        pane.update(cx, |pane, _| pane.adopt_shell(shell));
        self.arm_pane_lua_bus(&pane, cx);
        drop(self.panes.insert(id, pane));
        self.respawn_focus_repair = departed_focus;
        let fields = dropterm::core::tabs::plan_respawn(id, old_override.as_deref(), name);
        self.tabs.apply_respawn(id, fields);
        println!(
            "dropterm: tab {id:?} respawned under profile {name:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// Every trigger's one door (settings-popup spec, R1, 2026-11-30):
    /// the chord, the context-menu row, the gear, a palette row, and
    /// the band's menu row. With Settings closed it opens on `page`;
    /// with it open it switches the page. It opens no window and sends
    /// no hide: Settings is a popup over the terminal, built at the
    /// shell's first render after the open. Call at App level, as every
    /// door does; a caller inside a shell update defers first
    /// (`Window::defer`), the chord's own shape. Swallowed while a
    /// tab's close confirmation is up (R6).
    pub(crate) fn open_settings(
        shell: &Entity<Shell>,
        page: dropterm::core::settings::SettingsPage,
        cx: &mut App,
    ) {
        // A trigger does nothing while a tab's close confirmation is
        // up (R6), the palette's own guard: the modal holds the
        // keyboard and its scrim covers the gear, but a palette
        // already open when a remote close arms the modal still
        // reaches this door, as does the chord's deferred call.
        if shell.read(cx).pending_close.is_some() {
            println!(
                "dropterm: settings trigger swallowed (the close-confirm holds the modal) at +{}ms",
                shell.read(cx).boot.elapsed().as_millis()
            );
            return;
        }
        if shell.read(cx).settings.open {
            shell.update(cx, |shell, cx| {
                shell.set_settings_page(page, cx);
                println!(
                    "dropterm: settings page -> {page:?} at +{}ms",
                    shell.boot.elapsed().as_millis()
                );
            });
            return;
        }
        shell.update(cx, |shell, cx| {
            // The open commits an open rename first, exactly like the
            // reference bar's corner affordances.
            shell.commit_open_rename(cx);
            // One thing over the terminal (settings-popup spec): the
            // palette leaves before Settings stands.
            shell.close_palette(cx);
            // A close's repair slot dies with the reopen: the popup's
            // own claim (keyboard rule 2) holds the keyboard now.
            shell.settings_focus_repair = None;
            shell.settings.open = true;
            shell.settings.page = page;
            println!(
                "dropterm: settings opening at {page:?} at +{}ms",
                shell.boot.elapsed().as_millis()
            );
            cx.notify();
        });
        // The settings chord inside the popup binds at open (SW3): the
        // action's effective chord, a custom override included, answers
        // to the same press the pane's own map does. A rebind during one
        // open applies at the next (the newest binding wins in gpui; the
        // plan owns the trade).
        let binds = shell.read(cx).config.custom_key_binds.clone();
        if let Some(keystroke) = crate::palette::settings_chord_keystroke(&binds) {
            let predicate = gpui::KeyBindingContextPredicate::parse("settings-window")
                .unwrap()
                .into();
            match gpui::KeyBinding::load(
                &keystroke,
                Box::new(DismissSettings),
                Some(predicate),
                false,
                None,
                cx,
            ) {
                Ok(binding) => cx.bind_keys([binding]),
                Err(err) => eprintln!("dropterm: settings chord binding failed: {err:?}"),
            }
        }
    }

    /// Every close route's landing (settings-popup spec, R1, R6): the
    /// header's close button, Escape with nothing left to peel, and the
    /// chord from inside. The view leaves, and the drafts and the
    /// per-open page state reset, the reopen-fresh rule the window's
    /// close ran. It writes nothing, hides nothing, and sends nothing:
    /// the terminal never changed for the popup.
    pub(crate) fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.settings_view = None;
        // The repair slot (keyboard rule 3): the handle outlives the
        // popup, so the pane's claim would never fire on its own.
        self.settings_focus_repair = Some(self.settings_capture_focus.clone());
        self.settings.buffer.clear();
        self.settings.keybind_search.clear();
        self.settings.keybind_capture = None;
        self.settings.keybind_conflict = None;
        // The search rides the same reopen-fresh rule (settings-search
        // SS2): query, origin, and pick drop with the popup.
        self.settings.search.clear();
        self.settings.search_origin = dropterm::core::settings::SettingsPage::Appearance;
        self.settings.search_picked = None;
        self.settings.pending_reverts.clear();
        self.settings.profile_selection = None;
        self.settings.profile_draft = None;
        self.settings.profile_delete_armed = None;
        println!(
            "dropterm: settings closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The top popup's focus handle while one shows (settings-popup
    /// spec, keyboard rule 2): the card's while it shows, then the
    /// wizard's while one stands, then Settings' while it is open
    /// (onboarding-popup spec, POP3; about-popup PAB5). The rules bind
    /// the top popup alone, so a popup beneath never claims while
    /// another shows over it.
    fn top_popup_focus(&self) -> Option<gpui::FocusHandle> {
        if let Some(focus) = self.about_focus.as_ref() {
            return Some(focus.clone());
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(wizard) = self.wizard.as_ref() {
                return Some(wizard.focus.clone());
            }
        }
        self.settings
            .open
            .then(|| self.settings_capture_focus.clone())
    }

    /// The departed handles' repairs, the render's own focus work
    /// after the popup's claim: a rename input's slot, a respawned
    /// pane's, the palette's list, a dialog's, a closed popup's own.
    /// Where the keyboard returns is the repair target — the top
    /// popup's handle while one shows, the active pane's otherwise —
    /// because a repair that landed on the pane under a showing popup
    /// would hold the keyboard there until the next render's claim: a
    /// frame of typing into the terminal. Each slot drops once anything
    /// else holds the keyboard.
    fn repair_departed_handles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repair_target = self
            .top_popup_focus()
            .or_else(|| self.active_pane().map(|pane| pane.read(cx).focus_handle()));
        // The rename's own repair: a departed input's handle hands the
        // keyboard to the repair target, the slot dropping once
        // anything else holds it.
        if let Some(departed) = self.rename_focus_repair.take()
            && departed.is_focused(window)
        {
            if let Some(target) = repair_target.as_ref() {
                target.focus(window, cx);
            }
            // Keep watching until the repair lands.
            if departed.is_focused(window) {
                self.rename_focus_repair = Some(departed);
            }
        }
        // The respawn's own repair: a profile respawn's departed pane
        // hands the keyboard to the repair target the same way (its
        // handle belongs to no live pane, so the tab swap's repair
        // can't catch it), the slot dropping once anything else holds
        // it.
        if let Some(departed) = self.respawn_focus_repair.take()
            && departed.is_focused(window)
        {
            if let Some(target) = repair_target.as_ref() {
                target.focus(window, cx);
            }
            if departed.is_focused(window) {
                self.respawn_focus_repair = Some(departed);
            }
        }
        // The palette's, the dialog's, and a closed popup's slots walk
        // the same repair, one handle at a time.
        let Self {
            palette_focus_repair,
            settings_focus_repair,
            #[cfg(target_os = "linux")]
            wizard_focus_repair,
            about_focus_repair,
            dialog_focus_repair,
            ..
        } = self;
        Self::repair_modal_focus(palette_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus(settings_focus_repair, repair_target.as_ref(), window, cx);
        #[cfg(target_os = "linux")]
        Self::repair_modal_focus(wizard_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus(about_focus_repair, repair_target.as_ref(), window, cx);
        Self::repair_modal_focus_many(dialog_focus_repair, repair_target.as_ref(), window, cx);
    }

    /// The width picks the page list's shape (settings-popup spec, R2):
    /// read into the settings state every frame, and the view is told
    /// when it moves.
    fn read_the_width_into_settings_nav(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nav = dropterm::core::popup::nav_mode(window.bounds().size.width.as_f32());
        if self.settings.nav != nav {
            self.settings.nav = nav;
            if let Some(view) = self.settings_view.clone() {
                view.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// A showing popup keeps the keyboard (settings-popup spec,
    /// keyboard rule 2), claimed in the shell's own render: with a
    /// top popup showing, a window with no focused element, or a pane
    /// holding the keyboard, gives it to the popup's handle, the
    /// tab-swap repair's shape. The popup's own inputs and popovers
    /// hold their own handles and are never touched, and the modal's
    /// handle is no pane's. This also carries a popup across a hide
    /// and show: the show path focuses nothing, and the pane's
    /// cooperative claim would otherwise take the keyboard on the
    /// first frame.
    fn keep_the_keyboard_on_the_top_popup(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.top_popup_focus() else {
            return;
        };
        match window.focused(cx) {
            None => popup.focus(window, cx),
            Some(handle) => {
                let a_pane_holds = self
                    .panes
                    .values()
                    .any(|pane| pane.read(cx).focus_handle() == handle);
                if a_pane_holds {
                    popup.focus(window, cx);
                }
            }
        }
    }

    /// The view is built at the shell's first render after an open
    /// (settings-popup PSP1): `open_settings` runs at App level with no
    /// window, and the Kit states need one. The build reads the shell,
    /// so it cannot run under the render's lease (gpui refuses a second
    /// lease of an entity): it is parked to the end of the effect
    /// cycle, where the old window's build stood.
    fn ensure_settings_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.open || self.settings_view.is_some() {
            return;
        }
        let shell = cx.entity();
        window.defer(cx, move |window, cx| {
            // A close may have landed inside the cycle.
            if !shell.read(cx).settings.open {
                return;
            }
            let view = crate::settings::SettingsWindow::new(shell.clone(), window, cx);
            shell.update(cx, |shell, cx| {
                shell.settings_view = Some(view);
                cx.notify();
            });
        });
    }

    /// The page swap's one door (settings-window SW7): leaving the
    /// Profiles page clears its draft and any armed delete — core's
    /// `apply_profile_draft_transition(Clear)` finally gains its
    /// caller — so the page never carries a stale half-form.
    pub(crate) fn set_settings_page(
        &mut self,
        page: dropterm::core::settings::SettingsPage,
        cx: &mut Context<Self>,
    ) {
        if self.settings.page == dropterm::core::settings::SettingsPage::Profiles
            && page != dropterm::core::settings::SettingsPage::Profiles
            && (self.settings.profile_draft.is_some()
                || self.settings.profile_delete_armed.is_some())
        {
            dropterm::core::settings::apply_profile_draft_transition(
                &mut self.settings.profile_draft,
                dropterm::core::settings::ProfileDraftTransition::Clear,
            );
            self.settings.profile_delete_armed = None;
        }
        self.settings.page = page;
        // A page chosen while the search stands is the picked page
        // the clear rule lands on (settings-search SS2, assumption 4).
        if !self.settings.search.is_empty() {
            self.settings.search_picked = Some(page);
        }
        cx.notify();
    }

    /// The one write path every drawer commit rides (the libcosmic
    /// `write_config`'s discipline): clamp, persist through the
    /// store, and let the watcher's echo drive every apply — the
    /// drawer never applies anything itself, and drawer writes and
    /// hand edits remain one event stream. The rail's keys (rail-settings
    /// spec) and the keybind gestures (keybind-clear KC6) are the
    /// exceptions: a write to one of them lands on the running config
    /// at once, because the echo drops the signal of a write that lands
    /// inside its quiet window.
    pub(crate) fn write_settings(&mut self, write: &dropterm::core::settings::PlannedWrite) {
        let dir = self
            .settings_dir
            .clone()
            .unwrap_or_else(dropterm::core::config::store::store_dir);
        self.write_settings_in(write, &dir);
    }

    /// [`Self::write_settings`] over a chosen store dir, so a pin can
    /// write to a scratch store, never the real one. The persist comes
    /// first: a rail key's value lands on the running config only
    /// after the file took it, and a failed persist applies nothing.
    fn write_settings_in(
        &mut self,
        write: &dropterm::core::settings::PlannedWrite,
        dir: &std::path::Path,
    ) {
        let write = write.clamped();
        let key = write.key();
        println!(
            "dropterm: settings write {} at +{}ms",
            key.key_name(),
            self.boot.elapsed().as_millis()
        );
        if let Err(err) = write.persist(dir, &self.config) {
            eprintln!(
                "dropterm: failed to persist settings write {}: {err}",
                key.key_name()
            );
            return;
        }
        write.apply_live(&mut self.config);
        // The rails' width writes land on the containers at once too
        // (rail-resize spec), each deferring to an armed drag on its
        // rail - the settle's own write finds an empty slot and
        // applies itself.
        if matches!(
            write,
            dropterm::core::settings::PlannedWrite::PanelRailWidthPx(_)
                | dropterm::core::settings::PlannedWrite::LeftRailWidthPx(_)
        ) {
            self.sync_rail_widths();
        }
    }

    /// One title sync (the tick's apply point): each pane's polled
    /// OSC 0/2 report and cwd read are latched on its record. The
    /// report is the ask's material and never a title's (panel-bands
    /// ruling 33: a tab is `Terminal N` unless a plugin names it), so
    /// the pass retitles nothing itself. The same pass gathers the
    /// ask material, every tab's row (its latched report, folder, and
    /// profile name), and asks through the Lua host for each provider
    /// with tabs due: the title provider's for the due rows, the
    /// strip's decoration source's and the tab rows source's for the
    /// whole list (panel-bands decision 13; tab-rows spec). The tab
    /// rows row carries the tab's name too, so a rename is a change
    /// for that seat alone. Change-gated, never a per-tick ask, and
    /// nobody is asked with no provider known (tab-titles spec).
    fn sync_tab_titles(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.tabs.records().iter().map(|tab| tab.id).collect();
        for id in ids {
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let (report, cwd) = {
                let pane = pane.read(cx);
                (pane.shell_title(), pane.working_directory())
            };
            self.tabs.sync_title(id, report, cwd);
        }
        let rows = self.tabs.ask_rows();
        let titles = self.tab_titles.ask_due(&rows);
        let chips = self.tabs.chips_ask_rows();
        let tab_rows = self.tabs.rows_asks();
        // The decoration source and the tab rows source receive the
        // whole list whenever their gate fires, so the due rows are the
        // gate's word alone.
        if let Some((token, _)) = self.tab_chips.ask_due(&chips) {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabChips { token, tabs: chips });
        }
        if let Some((token, _)) = self.tab_rows.ask_due(&tab_rows) {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabRows {
                    token,
                    tabs: tab_rows,
                });
        }
        if let Some((token, tabs)) = titles {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabTitles { token, tabs });
        }
    }

    /// The RAM watch's beat (ram-telemetry rt-2): every 10th tick of
    /// the 100 ms loop is the 1 Hz sample — the tick's own cadence
    /// divided, no new timer, no new thread.
    fn tick_mem_watch(&mut self, cx: &mut Context<Self>) {
        self.tick_n = self.tick_n.saturating_add(1);
        if dropterm::core::mem::tick_samples(self.tick_n) {
            self.sample_memory(cx);
        }
    }

    /// The tick's system-mode check (theme-defaults td-2), beside
    /// [`Self::tick_mem_watch`]: a portal-read revision bump is an OS
    /// dark/light flip — staged through the same identity-gated
    /// funnel a config echo uses, so geometry-only echoes still never
    /// re-theme and the applied theme follows the OS without a
    /// restart.
    fn tick_system_mode(&mut self) {
        let revision = dropterm::core::system_mode::revision();
        if revision != self.system_mode_revision {
            self.system_mode_revision = revision;
            let config = self.config.clone();
            self.stage_theme_if_changed(&config);
        }
    }

    /// One RAM sample (ram-telemetry): the panes' tracked PTY child
    /// pids feed the children columns — one bounded status read per
    /// pane, a dead shell reads nothing — beside the own-process
    /// reading, landing as one row in the rotating log under XDG
    /// state.
    fn sample_memory(&mut self, cx: &mut Context<Self>) {
        let children: Vec<u32> = self
            .panes
            .values()
            .filter_map(|pane| pane.read(cx).shell_pid())
            .collect();
        // The RAM figure stays dashed on Windows (windows-desktop, P67):
        // no Windows reader is written — the sampler finds no `/proc`,
        // every sample answers false, and no memory.log row is ever
        // written. One line says so, the first time only; the known
        // issues and the memory-diagnostics pages carry the row.
        #[cfg(target_os = "windows")]
        {
            static MEM_GAP_LOGGED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !self.mem.sample(&children)
                && !MEM_GAP_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed)
            {
                println!(
                    "dropterm: the memory log is not written on Windows — the RAM figure \
                     stays dashed"
                );
            }
        }
        #[cfg(not(target_os = "windows"))]
        self.mem.sample(&children);
    }

    /// One attention poll (the tick's apply point beside the title
    /// sync): each pane's latched bell/output signals land on its tab
    /// through core's transitions — inactive tabs only; the active
    /// tab's signals drop, the user is already looking at it (the
    /// reference app's own rule, decided here at the poll because the
    /// pane cannot know which tab is active).
    fn poll_tab_attention(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.tabs.records().iter().map(|tab| tab.id).collect();
        for id in ids {
            let Some(pane) = self.panes.get(&id) else {
                continue;
            };
            let (bell, output) = pane.update(cx, |pane, _| pane.take_attention());
            if !bell && !output {
                continue;
            }
            // A bell while the surface is hidden posts one desktop
            // notification per tab per hide period (gpui-parity Task
            // 3; the libcosmic event arm's port — any tab, the active
            // one included, because a hidden surface shows no marker
            // the user can see). While visible the marker alone
            // carries the signal.
            if bell
                && crate::notify::should_notify(
                    matches!(self.machine.state, SurfaceState::Hidden),
                    self.bell_notification_of_tab(id),
                    self.tabs.bell_latched(id),
                )
            {
                self.tabs.note_bell_notified(id);
                let title = self
                    .tabs
                    .records()
                    .iter()
                    .find(|tab| tab.id == id)
                    .map_or_else(|| "Terminal".to_string(), |tab| tab.title.clone());
                println!("dropterm: bell in {title:?} while hidden -> one notification");
                crate::notify::post_bell_notification(title);
            }
            let active = self.tabs.active_id() == Some(id);
            self.tabs.note_attention(id, bell, output);
            if active {
                // Output on the active tab while the surface is
                // hidden leaves no other trace — the markers accrue
                // only for inactive tabs — so the engine's
                // missed-activity latch is that trace
                // (status-activity spec), armed here at the poll the
                // reference arms at the wakeup.
                if output && matches!(self.machine.state, SurfaceState::Hidden) {
                    let engine = pane.read(cx).terminal.clone();
                    engine.lock().expect("engine lock").note_missed_activity();
                }
                continue;
            }
            let marker = self
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| tab.attention);
            println!(
                "dropterm: tab {id:?} attention -> {} ({}) at +{}ms",
                marker.map_or("none", |state| state.marker().unwrap_or("none")),
                if bell { "bell" } else { "output" },
                self.boot.elapsed().as_millis(),
            );
        }
        // An open rename whose host vanished ends here (the close
        // paths' orphan rule).
        self.prune_rename(cx);
    }

    /// The scrolled chip's jump verb (gn-2): the active pane's
    /// engine scrolls to the bottom, the one deliberate action a
    /// chip makes, the same engine call the libcosmic click rides.
    fn scroll_active_to_bottom(&mut self, cx: &mut Context<Self>) {
        let Some(pane) = self.active_pane() else {
            return;
        };
        let engine = pane.read(cx).terminal.clone();
        engine
            .lock()
            .expect("engine lock")
            .scroll(dropterm::core::terminal::TerminalScroll::Bottom);
        println!(
            "dropterm: status scrolled-chip jump -> bottom at +{}ms",
            self.boot.elapsed().as_millis()
        );
    }

    /// A tab chip's `scroll_to_bottom` (tab-rows spec, R6; TR15): the
    /// chip's own pane jumps, active or not, through the pane's own
    /// funnel. The engine's scroll is a touch and clears the
    /// missed-activity mark; the jump is not a look at the tab, so a
    /// mark that stood is set again.
    fn scroll_tab_to_bottom(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(pane) = self.panes.get(&id) else {
            return;
        };
        let terminal = pane.read(cx).terminal.clone();
        let marked = terminal.lock().expect("engine lock").missed_activity();
        pane.update(cx, |pane, cx| {
            pane.perform_term_action(crate::terminal::input::TermAction::ScrollToBottom, cx);
        });
        if marked {
            terminal.lock().expect("engine lock").note_missed_activity();
        }
    }

    /// The bands the column lays (panel-bands): the set's bands that
    /// stand, each at its resolved edge. A band stands on content:
    /// the strip band by its own rule, any tab or one docked view
    /// (decision 2, superseded 2026-12-02 at the owner's call); the
    /// chips band on the shell's own chips or a seated view (decision
    /// 8); every other band on a seated view.
    /// A band the user hid stands in no list.
    fn standing(
        &self,
        anchor: Edge,
    ) -> Vec<(&crate::panels::BandContainer, crate::panels::BandEdge)> {
        self.bands.standing(anchor, |id| self.band_stands(id))
    }

    /// Whether the band `id` has content to lay, the rule `standing`
    /// reads: what stands is what the column builds an element for.
    fn band_stands(&self, id: &str) -> bool {
        let views = self.panel_rail.band_views(id);
        if id == dropterm::core::plugins_manifest::SHELL_BAND_ID {
            return crate::panels::strip_stands(self.tabs.records().len(), views.len());
        }
        !views.is_empty()
            || (id == dropterm::core::plugins_manifest::CHIPS_BAND_ID && self.has_native_chips())
    }

    /// The chip flashing its `✓`, the copy's confirm, when it is one
    /// of `chips`: a band paints the flash only on a chip it lays.
    fn copied_among(&self, chips: &[ChipVm]) -> Option<ChipKey> {
        self.chip_copied
            .as_ref()
            .filter(|(key, _)| chips.iter().any(|chip| chip.key == *key))
            .map(|(key, _)| key.clone())
    }

    /// Whether the shell holds a chip of its own, so `native_chips`
    /// lays one and the chips band stands on it (panel-bands decision
    /// 8): a progress item, a paste's refusal still in its window, or
    /// a link verdict standing (link-hooks task 6).
    fn has_native_chips(&self) -> bool {
        self.script_progress.is_some()
            || self.paste_refusal.is_some()
            || self.link_verdict.is_some()
    }

    /// The standing bands' elements (panel-bands), in declaration
    /// order, each under its band's id: the column's rows take theirs
    /// by name. A chips band is the chips of the shell's own and of
    /// its seated views in registration order; the strip band is the
    /// band's frame around the tab section. A band's fit width is its
    /// own laid width as its last frame recorded it; until a frame
    /// lands the window's bounds stand in. A band grows to wrap its
    /// chips up to half the column, the cap its handle's drag clamps
    /// to (the owner's ruling of 2026-12-03).
    fn standing_bands(
        &mut self,
        pane_background: Option<alacritty_terminal::vte::ansi::Rgb>,
        cx: &mut Context<Self>,
    ) -> Vec<(String, gpui::AnyElement)> {
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        let (strip, fg) = tab_bar::strip_pair(pane_background);
        let bg = pane_background.map_or(tab_bar::hsla(0, 0, 0), |rgb| {
            tab_bar::hsla(rgb.r, rgb.g, rgb.b)
        });
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, bg);
        let anchor = self.inputs.geometry.edge;
        let red = colors[alacritty_terminal::vte::ansi::NamedColor::Red]
            .map(|rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let bright = colors[alacritty_terminal::vte::ansi::NamedColor::BrightRed]
            .map(|rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let attention = crate::band::attention_color(red, bright, fg, strip);
        // The chips band stands on the shell's own chips too (panel-
        // bands decision 8): a progress item is content before any
        // plugin view answers.
        let mut own = self.native_chips(attention, fg);
        let standing: Vec<(String, crate::panels::BandEdge, u32)> = self
            .standing(anchor)
            .into_iter()
            .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
            .collect();
        let window_width = self
            .last_bounds
            .map_or(0.0, |bounds| f32::from(bounds.size.width));
        let cap_px = crate::panels::BandContainer::cap(self.column_px());
        let shell = cx.entity();
        // The engine is borrowed off its own handle, so the closure
        // below can still reach the shell's other fields.
        let engine = Rc::clone(&self.style_engine);
        let engine = engine.borrow();
        standing
            .into_iter()
            .map(|(id, edge, height_px)| {
                let on_resize = Self::band_on_resize(&shell);
                let on_menu_pick = Self::band_on_menu_pick(&shell);
                if id == dropterm::core::plugins_manifest::SHELL_BAND_ID {
                    let section = self.strip_section(
                        strip,
                        fg,
                        &engine,
                        &palette,
                        edge,
                        crate::band::lane_height(height_px),
                        cx,
                    );
                    let frame = crate::band::BandFrame::new(
                        &id,
                        edge,
                        height_px,
                        strip,
                        fg,
                        self.band_font.clone(),
                        section,
                    )
                    .on_resize(on_resize)
                    .on_menu_pick(on_menu_pick);
                    return (id, frame.into_any_element());
                }
                // The shell's own chips lead the chips band, and are
                // the chips that drop first (panel-bands decision 8).
                let (chips, drops_first) = if id == dropterm::core::plugins_manifest::CHIPS_BAND_ID
                {
                    let mut all = std::mem::take(&mut own);
                    let drops_first = all.len();
                    all.extend(self.band_chips(&id, &engine, &palette, fg));
                    (all, drops_first)
                } else {
                    (self.band_chips(&id, &engine, &palette, fg), 0)
                };
                let (laid, width) = self.band_fit_width(&id, window_width);
                let copied = self.copied_among(&chips);
                let shell_for_press = shell.clone();
                let band = BandView::new(
                    &id,
                    edge,
                    height_px,
                    width,
                    chips,
                    strip,
                    fg,
                    self.band_font.clone(),
                    laid,
                )
                .copied(copied)
                .drops_first(drops_first)
                .grows_to(cap_px)
                .on_resize(on_resize)
                .on_menu_pick(on_menu_pick)
                .on_press(move |key, click, _window, cx| {
                    shell_for_press.update(cx, |shell, cx| shell.band_chip_pressed(key, click, cx));
                });
                (id, band.into_any_element())
            })
            .collect()
    }

    /// A band's handle drag, aimed back at the shell entity.
    fn band_on_resize(shell: &Entity<Self>) -> impl Fn(&str, f32, &mut Window, &mut App) + 'static {
        let shell = shell.clone();
        move |id: &str, height: f32, _window: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| shell.band_resized(id, height, cx));
        }
    }

    /// A band's menu pick, aimed back at the shell entity.
    fn band_on_menu_pick(
        shell: &Entity<Self>,
    ) -> impl Fn(&str, BandMenuPick, &mut Window, &mut App) + 'static {
        let shell = shell.clone();
        move |id: &str, pick: BandMenuPick, _window: &mut Window, cx: &mut App| {
            Self::band_menu_pick(&shell, id, pick, cx);
        }
    }

    /// A band's fit width is its own laid width as its last frame
    /// recorded it; until a frame lands the window's bounds stand in.
    /// Returns the laid cell too, the frame keeps teaching it.
    fn band_fit_width(&mut self, id: &str, window_width: f32) -> (Rc<Cell<f32>>, f32) {
        let laid = self
            .band_widths
            .entry(id.to_owned())
            .or_insert_with(|| Rc::new(Cell::new(0.0)))
            .clone();
        let width = if laid.get() > 0.0 {
            laid.get()
        } else {
            window_width
        };
        (laid, width)
    }

    /// The strip band's section (panel-bands decision 12): the tab
    /// strip, with the chips of the views docked in the band in its
    /// slot after the last tab row. The band's frame around it is the
    /// caller's: the section owns its rows alone, and `row_height` is
    /// the lane the frame leaves them (tab-rows spec: a wrapping tab
    /// takes the lines that fit from it).
    #[expect(
        clippy::too_many_arguments,
        reason = "the section's whole composition beside its inputs: one element, one wiring site"
    )]
    fn strip_section(
        &self,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        edge: crate::panels::BandEdge,
        row_height: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let chips = self.band_chips(
            dropterm::core::plugins_manifest::SHELL_BAND_ID,
            engine,
            palette,
            fg,
        );
        let copied = self.copied_among(&chips);
        let on_press = Self::chip_press_route(cx.entity());
        let docked: Vec<gpui::AnyElement> = chips
            .into_iter()
            .map(|chip| {
                let flashing = copied.as_ref() == Some(&chip.key);
                crate::band::DockedChip::new(
                    chip,
                    flashing,
                    self.band_font.clone(),
                    fg,
                    Rc::clone(&on_press),
                )
                .into_any_element()
            })
            .collect();
        self.tab_strip(cx, strip, fg, edge, row_height)
            .docked(docked)
            .into_any_element()
    }

    /// The shell's own chips (panel-bands decision 8): the progress
    /// chip while a script progress item stands, then the paste-refusal
    /// verdict while its window stands. Both lead the chips band and
    /// drop before the plugin chips do. The verdict reads in the
    /// scheme's attention red, the pair resolved through the strip's
    /// own luminance flip.
    fn native_chips(&self, attention: gpui::Hsla, fg: gpui::Hsla) -> Vec<ChipVm> {
        let chip = |id: &str, text: String, color: gpui::Hsla, tip, click| ChipVm {
            key: ChipKey {
                seat: ChipSeat::View(SHELL_CHIPS.to_owned()),
                chip: id.to_owned(),
            },
            runs: vec![crate::band::StyledRun {
                text,
                color,
                background: None,
                weight: None,
                slant: None,
                decoration: None,
            }],
            badge: None,
            tip,
            fill: gpui::Hsla { a: 0.1, ..fg },
            text: color,
            outline: gpui::Hsla { a: 0.25, ..fg },
            click,
        };
        let mut chips = Vec::new();
        if let Some(item) = &self.script_progress {
            chips.push(chip(
                "progress",
                format!("{PROGRESS_GLYPH} {}", item.display()),
                fg,
                Some(item.tip()),
                ChipClick::Progress,
            ));
        }
        if let Some((refusal, _)) = self.paste_refusal {
            chips.push(chip(
                "refusal",
                status::refusal_display(refusal),
                attention,
                None,
                ChipClick::Inert,
            ));
        }
        // The link verdict (clickable-text spec, link-hooks task 6):
        // one chip after the refusal's, the refusal's own look — the
        // seat a refused paste uses, the links' text.
        if let Some((verdict, _)) = &self.link_verdict {
            chips.push(chip(
                "link-verdict",
                verdict.clone(),
                attention,
                None,
                ChipClick::Inert,
            ));
        }
        chips
    }

    /// A band's chips (panel-bands): its seated views' chip entries
    /// in registration order, each with the look the engine resolves
    /// for its class, through the palette the rail and the strip
    /// resolve through.
    fn band_chips(
        &self,
        band: &str,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        fg: gpui::Hsla,
    ) -> Vec<ChipVm> {
        // The sections lay once per band per paint, not once per
        // seated view: `sections_laid` re-lays and clones every
        // section's rows, and this loop runs it inside the view's own
        // filter_map — O(views × all-rows) allocations each frame.
        let laid = self.panel_rail.sections_laid(engine);
        self.panel_rail
            .band_views(band)
            .into_iter()
            .filter_map(|view| {
                let section = laid.iter().find(|section| section.id == view.id)?;
                Some(section.rows.iter().filter_map(|item| match item {
                    LaidItem::Chip(chip) => Some(chip_vm(
                        ChipSeat::View(view.id.clone()),
                        chip,
                        engine,
                        palette,
                        fg,
                    )),
                    _ => None,
                }))
            })
            .flatten()
            .collect()
    }

    /// Where every chip's click goes, a band's or a tab row's
    /// (panel-bands decision 7; tab-rows spec): the shell's one press
    /// fork.
    fn chip_press_route(shell: Entity<Self>) -> Rc<crate::band::ChipPressFn> {
        Rc::new(move |key, click, _window, cx| {
            shell.update(cx, |shell, cx| shell.band_chip_pressed(key, click, cx));
        })
    }

    /// A chip's click (panel-bands decision 7; tab-rows spec, R6). In
    /// a band, `copy` writes the clipboard, `action` runs its host verb
    /// on the active pane, and a chip with neither reaches its view's
    /// owning plugin alone. Inside a tab, `action` runs on the chip's
    /// own tab, active or not, and a press reaches the plugin holding
    /// the tab rows seat. The first two send nothing to Lua.
    fn band_chip_pressed(&mut self, key: &ChipKey, click: &ChipClick, cx: &mut Context<Self>) {
        match (&key.seat, click) {
            (ChipSeat::View(view), ChipClick::Press) => {
                self.lua_host.panel_chip(view, &key.chip);
            }
            (ChipSeat::Tab(tab), ChipClick::Press) => {
                self.lua_host.tab_chip(*tab, &key.chip);
            }
            (_, ChipClick::Copy(payload)) => self.chip_copy(key, payload, cx),
            (
                ChipSeat::Tab(tab),
                ChipClick::Action(dropterm::core::slots::ChipAction::ScrollToBottom),
            ) => {
                self.scroll_tab_to_bottom(TabId(*tab), cx);
            }
            (_, ChipClick::Action(dropterm::core::slots::ChipAction::ScrollToBottom)) => {
                self.scroll_active_to_bottom(cx);
            }
            // The images panel's word (py-6 revival): the panel opens
            // over the active tab, wherever the chip sits — the door
            // the band menu row and the chord ride.
            (_, ChipClick::Action(dropterm::core::slots::ChipAction::OpenImagesPanel)) => {
                self.open_images_panel(cx);
            }
            // The progress chip's click forks on the standing item
            // (panel-bands decision 8): the cancel intent while the
            // item is cancellable, and the copy otherwise.
            (_, ChipClick::Progress) => {
                let Some(item) = self.script_progress.clone() else {
                    return;
                };
                if let Some(cancel) = status::progress_cancel(&item) {
                    self.emit_slot_event(&cancel);
                } else {
                    self.chip_copy(key, &item.display(), cx);
                }
            }
            // A verdict reports; a click on it does nothing.
            (_, ChipClick::Inert) => {}
        }
    }

    /// A chip's copy (panel-bands decision 7): the clipboard write
    /// and the `✓` flash.
    fn chip_copy(&mut self, key: &ChipKey, payload: &str, cx: &mut Context<Self>) {
        println!(
            "dropterm: band chip copy {}.{} ({} bytes) at +{}ms",
            key.seat.label(),
            key.chip,
            payload.len(),
            self.boot.elapsed().as_millis()
        );
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(payload.to_owned()));
        self.chip_copied = Some((key.clone(), Instant::now() + STATUS_COPY_FLASH));
        cx.notify();
    }

    /// A move of a band's handle (panel-bands ruling 5): the height
    /// the pointer's travel asks for, which the band reports
    /// unclamped, lands in the clamp (a 20 px floor and half the
    /// column), and the file's write waits the debounce out, so a
    /// drag's moves coalesce.
    fn band_resized(&mut self, id: &str, height: f32, cx: &mut Context<Self>) {
        if !height.is_finite() {
            return;
        }
        let column_px = self.column_px();
        let Some(band) = self.bands.get_mut(id) else {
            return;
        };
        band.resize(px_height(height), column_px);
        self.bands_changed(BANDS_WRITE_DEBOUNCE);
        cx.notify();
    }

    /// The column's height in px, as the window's bounds last gave it:
    /// `u32::MAX` until a frame lands, so a clamp has no cap.
    fn column_px(&self) -> u32 {
        self.last_bounds
            .map_or(u32::MAX, |bounds| px_height(f32::from(bounds.size.height)))
    }

    /// A press on a row of a band's menu (panel-bands ruling 30), at
    /// the App level: the Settings door opens a window, which no
    /// shell update may wrap, the way the strip's gear does it. Every
    /// other pick lands in the shell.
    fn band_menu_pick(shell: &Entity<Self>, id: &str, pick: BandMenuPick, cx: &mut App) {
        if pick == BandMenuPick::Settings {
            Self::open_settings(
                shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
            return;
        }
        shell.update(cx, |shell, cx| shell.band_menu_pick_in(id, pick, cx));
    }

    /// The menu's other picks (panel-bands ruling 30): the band's
    /// three doors change the band and write its state, and the two
    /// of the strip's doors that ride the shell take its own paths.
    fn band_menu_pick_in(&mut self, id: &str, pick: BandMenuPick, cx: &mut Context<Self>) {
        match pick {
            BandMenuPick::MoveToTop => {
                if let Some(band) = self.bands.get_mut(id) {
                    band.move_to(crate::panels::BandEdge::Top);
                }
                self.bands_changed(Duration::ZERO);
                cx.notify();
            }
            BandMenuPick::MoveToBottom => {
                if let Some(band) = self.bands.get_mut(id) {
                    band.move_to(crate::panels::BandEdge::Bottom);
                }
                self.bands_changed(Duration::ZERO);
                cx.notify();
            }
            BandMenuPick::Hide => self.hide_band(id, cx),
            BandMenuPick::NewTab => self.new_tab(cx),
            BandMenuPick::PastedImages => self.open_images_panel(cx),
            // The App-level door took it before this ran.
            BandMenuPick::Settings => {}
        }
    }

    /// Hide a band (panel-bands): its flag turns, its seat and its
    /// views' content stand, and the state is written.
    fn hide_band(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(band) = self.bands.get_mut(id) {
            band.hide();
        }
        self.bands_changed(Duration::ZERO);
        cx.notify();
    }

    /// A band's toggle (panel-bands ruling 15): the `Ctrl+Shift+B`
    /// chord for the chips band, a bound `toggle_band_<id>` chord, and
    /// the palette's row all land here. The flag flips in the band set
    /// and the state file is written; `config.ron` is not touched. A
    /// band nothing declares any more plans nothing, at one line: its
    /// id still resolves, since the ids parse structurally.
    pub(crate) fn toggle_band(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(band) = self.bands.get_mut(id) else {
            println!(
                "dropterm: panels: no band {id} to toggle at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        };
        band.hidden = !band.hidden;
        self.bands_changed(Duration::ZERO);
        cx.notify();
    }

    /// A change to a band (panel-bands ruling 9): the state file is
    /// written at the tick's apply point, `delay` from now at the
    /// latest. The session save's shape: a change inside a pending
    /// debounce brings its write no later than `delay` allows, never
    /// postpones it.
    fn bands_changed(&mut self, delay: Duration) {
        let due = Instant::now() + delay;
        self.bands_due = Some(self.bands_due.map_or(due, |pending| pending.min(due)));
    }

    /// The band state file's pending write, when it is due: one write
    /// of the whole file, and nothing pending after it.
    pub(crate) fn pump_panels_save(&mut self) {
        if let Some(due) = self.bands_due
            && Instant::now() >= due
        {
            self.bands_due = None;
            self.write_panels_state();
        }
    }

    /// The panel state file, written whole and atomically
    /// (panel-bands spec): every band as it stands, the entries
    /// nothing declares, and (panel-float) every floating Panel's
    /// remembered bounds. A failed write costs one line and leaves the
    /// old file; the next change tries again.
    fn write_panels_state(&self) {
        let mut file = self.bands.to_file();
        file.panels = self.floating.stored().clone();
        let text = file.encode();
        if let Err(err) = dropterm::core::session::write_text_atomic(&self.panels_state, &text) {
            println!(
                "dropterm: panels: {} would not write: {err}",
                self.panels_state.display()
            );
        }
    }

    /// The pasted chip's door (py-6): the panel opens over the active
    /// tab's ledger, its missing thumbnails decoding off the UI
    /// thread's clock — the reference panel's batch-open arm.
    fn open_images_panel(&mut self, cx: &mut Context<Self>) {
        // The chord's toggle (the palette's own rule; the walk row's
        // "a repeat press closes the open panel"): the same door
        // shuts the panel — the keyboard-first close, since the pane
        // keeps its keys under the veil and the shell's Escape is
        // the shell's byte.
        if self.images_panel.is_open() {
            self.close_images_panel(cx);
            return;
        }
        // One thing over the terminal (settings-popup spec): while a
        // popup shows, the images panel does not open.
        if self.settings.open {
            println!(
                "dropterm: images panel swallowed (Settings shows) at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return;
        }
        // No focus claim: the panel never holds the keyboard — the
        // pane keeps it under the veil (the paste-cover rule).
        self.images_panel.open(None);
        println!(
            "dropterm: images panel open at +{}ms",
            self.boot.elapsed().as_millis()
        );
        let Some(id) = self.tabs.active_id() else {
            cx.notify();
            return;
        };
        let missing: Vec<std::path::PathBuf> = self
            .tabs
            .pasted_images(id)
            .map(|rows| {
                rows.iter()
                    .map(|row| row.path.clone())
                    .filter(|path| !self.images_thumbs.contains_key(path))
                    .collect()
            })
            .unwrap_or_default();
        if missing.is_empty() {
            cx.notify();
            return;
        }
        cx.spawn(async move |shell, cx| {
            let thumbs = cx
                .background_spawn(async move {
                    missing
                        .iter()
                        .filter_map(|path| {
                            crate::images_panel::decode_thumb(path).map(|handle| {
                                println!("dropterm: panel thumb decoded {}", path.display());
                                (path.clone(), handle)
                            })
                        })
                        .collect::<HashMap<_, _>>()
                })
                .await;
            if let Err(err) = shell.update(cx, |shell, cx| {
                shell.images_thumbs.extend(thumbs);
                cx.notify();
            }) {
                println!("dropterm: panel thumb store dropped ({err})");
            }
        })
        .detach();
        cx.notify();
    }

    /// The panel's close door: the open drops with the armed pair
    /// (an armed pair never survives the close).
    fn close_images_panel(&mut self, cx: &mut Context<Self>) {
        let _claim = self.images_panel.close();
        println!(
            "dropterm: images panel closed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The system-launch verbs' close consequence (the 2026-11-20
    /// owner ruling, the open-behavior record's supersession): a
    /// landed launch — the row's Open or the header's Open folder
    /// handing its path to the system — closes the drawer for the
    /// launch. The launched window is the feedback and the drawer
    /// gets out of its way; the close takes an armed delete pair
    /// with it like every close. A refused launch (the verb's own
    /// warn) never reaches here — nothing opened, the panel stays
    /// put.
    ///
    /// The surface follows (the ruling's second leg): a grab-holding
    /// surface (`hide_on_focus_loss` on) loses its keyboard to the
    /// viewer and the focus-loss hide walks it out on its own; a
    /// stay-open surface (`off`) shares focus and never loses it that
    /// way, so the landed launch hands its own Hide through the
    /// pane-signal channel — the same funnel the Hide action rides,
    /// decided at the tick's window point (sr-1's lesson), never
    /// inside the verb's event handler.
    fn system_open_landed(&mut self, cx: &mut Context<Self>) {
        self.close_images_panel(cx);
        if !dropterm::core::surface_lifecycle::focus_loss_hides(self.inputs.hide_on_focus_loss)
            && let Err(err) = self.signals_tx.send(view::PaneSignal::Hide)
        {
            println!("dropterm: launch hide signal failed: {err}");
        }
    }

    /// The covering report's rule, lifted off the one signal it
    /// first rode: ANY paste that lands text on the grid — an image
    /// paste's path, the panel's own re-paste, or a plain keyboard
    /// text paste — is the paste's one visible trace, so whatever
    /// veil stands over the band (the images panel's drawer and its
    /// 50% backdrop) drops first: the armed pair dies with the close
    /// and a standing refusal verdict retires as stale news.
    fn paste_landed(&mut self, cx: &mut Context<Self>) {
        if self.images_panel.is_open() {
            println!("dropterm: paste closes the standing images panel");
            self.close_images_panel(cx);
        }
        self.paste_refusal = None;
    }

    /// One landed image paste, the [`PaneSignal::ImagePasted`]
    /// handler (paste-ledger spec): the pane already pasted the cache
    /// file's path at its prompt; the shell records the row on the
    /// pane's tab — the pasted-images chip's input — through the
    /// shared [`Shell::paste_landed`] clearance, and the chip reopens
    /// the panel.
    fn note_pasted_image(
        &mut self,
        id: TabId,
        path: std::path::PathBuf,
        bytes: &[u8],
        cx: &mut Context<Self>,
    ) {
        println!(
            "dropterm: pane {id:?} pasted {} ({} bytes) -> the tab's ledger",
            path.display(),
            bytes.len()
        );
        self.paste_landed(cx);
        self.tabs.note_pasted_image(id, path, bytes);
    }

    /// One images-panel verb (py-6, the reference handlers' port):
    /// the row verbs through the paths the reference rides, the
    /// cluster's arm/disarm through the single-arm seat, and the
    /// doors.
    fn images_verb(
        &mut self,
        verb: crate::images_panel::PanelVerb,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::images_panel::PanelVerb;
        match verb {
            PanelVerb::Open(path) => {
                // The OpenHyperlink precedent: hand it to the system
                // viewer, one warn on refusal — and a landed launch
                // closes the panel (the 2026-11-20 owner ruling, the
                // open-behavior record's supersession).
                match open::that_detached(&path) {
                    Ok(()) => self.system_open_landed(cx),
                    Err(err) => println!("dropterm: failed to open {}: {err}", path.display()),
                }
            }
            PanelVerb::CopyPath(path) => {
                let text = path.to_string_lossy().into_owned();
                println!(
                    "dropterm: panel copy path {} at +{}ms",
                    path.display(),
                    self.boot.elapsed().as_millis()
                );
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }
            PanelVerb::CopyImage(path) => {
                // The backend's own road (windows-desktop, P15): the
                // data-control write on Linux, GPUI on Windows. No road
                // on mac yet — the binding drops, silent like the
                // module's other absent roads.
                #[cfg(target_os = "linux")]
                crate::terminal::clipboard::copy_image_file(path);
                #[cfg(target_os = "windows")]
                crate::terminal::clipboard::copy_image_file(path, cx);
                #[cfg(not(any(target_os = "linux", target_os = "windows")))]
                let _ = path;
            }
            PanelVerb::Repaste(path) => {
                // The same channel a text paste uses — bracketed
                // paste rides it unchanged — and the same clearance
                // every paste rides (the covering report's rule): the
                // path this verb writes must not land under the
                // panel's own veil, so the panel yields first.
                self.paste_landed(cx);
                if let Some(pane) = self.active_pane() {
                    let engine = pane.read(cx).terminal.clone();
                    let text = path.to_string_lossy();
                    let mut engine = engine.lock().expect("engine lock");
                    engine.paste(&text);
                    engine.needs_update = true;
                    drop(engine);
                    println!(
                        "dropterm: panel re-paste {} at +{}ms",
                        path.display(),
                        self.boot.elapsed().as_millis()
                    );
                }
            }
            PanelVerb::ArmDelete(path) => {
                // The pair swaps to the pressed row: the single-arm
                // seat both disarms any other armed row and never
                // leaves two pairs standing.
                if let PanelContainer::Overlay(overlay) = &mut self.images_panel {
                    overlay.armed = Some(path);
                }
                cx.notify();
            }
            PanelVerb::KeepDelete => {
                if let PanelContainer::Overlay(overlay) = &mut self.images_panel {
                    overlay.armed = None;
                }
                cx.notify();
            }
            PanelVerb::ConfirmDelete(path) => {
                let id = self.tabs.active_id();
                let dropped = id.is_some_and(|id| self.tabs.forget_pasted_image(id, &path));
                if let PanelContainer::Overlay(overlay) = &mut self.images_panel {
                    overlay.armed = None;
                }
                self.images_thumbs.remove(&path);
                if dropped {
                    println!(
                        "dropterm: panel deleted {} at +{}ms",
                        path.display(),
                        self.boot.elapsed().as_millis()
                    );
                    // The row's file, best-effort off-thread — the
                    // cache file is the paste's only durable copy, so
                    // the delete owns it too.
                    std::thread::spawn(move || {
                        if let Err(err) = std::fs::remove_file(&path) {
                            println!(
                                "dropterm: panel file removal failed for {}: {err}",
                                path.display()
                            );
                        }
                    });
                }
                cx.notify();
            }
            PanelVerb::OpenCache => {
                // The OpenHyperlink precedent for the folder: the file
                // manager, one warn on refusal — including the no-XDG
                // case (a refusal keeps the panel; nothing opened). A
                // landed launch closes the panel like Open's.
                match dropterm::core::paste_cache::paste_cache_dir() {
                    Some(dir) => match open::that_detached(&dir) {
                        Ok(()) => self.system_open_landed(cx),
                        Err(err) => println!("dropterm: failed to open {}: {err}", dir.display()),
                    },
                    None => println!(
                        "dropterm: paste cache unavailable: no XDG cache directory resolves"
                    ),
                }
            }
            PanelVerb::Close => self.close_images_panel(cx),
        }
    }

    /// Every show clears the missed-activity latches
    /// (status-activity spec): showing is a touch verb — the user is
    /// looking at the surface again, and the halo's news is spent.
    /// Detected at the tick off the hidden reading's flip.
    fn clear_activity_on_show(&mut self, cx: &mut Context<Self>) {
        let hidden = matches!(self.machine.state, SurfaceState::Hidden);
        if self.was_hidden && !hidden {
            // The show arms one panel ask (panel-bands ruling 20): the
            // ask pauses while the drop-down is hidden, so the bands
            // paint as they stand at each summon.
            self.panel_rail.note_shown();
            for pane in self.panes.values() {
                let engine = pane.read(cx).terminal.clone();
                engine.lock().expect("engine lock").clear_missed_activity();
            }
            // The show re-arms the bell-notification latches: the next
            // hide period starts clean, a bell after the next hide
            // notifying again.
            self.tabs.clear_bell_latches();
        }
        self.was_hidden = hidden;
    }

    /// The Lua host's outbound drain (the L4 log drain): log lines
    /// print, every registry's sync lands in its own state, and a
    /// translated dirty request pulls the rail's re-ask. Never
    /// blocks — [`LuaHost::try_event`] on the tick, the
    /// pty-test-gate pin.
    /// Hand one pane the Lua bus inlet (event-hooks spec): the
    /// shell's side of the dir-gate — a no-plugins boot holds no
    /// inlet, so the pane never gets one and its engine events stay
    /// off the channel entirely.
    fn arm_pane_lua_bus(&self, pane: &Entity<TerminalPane>, cx: &mut Context<Self>) {
        if let Some(bus) = self.lua_bus.clone() {
            pane.update(cx, |pane, _| pane.set_lua_bus(bus));
        }
    }

    /// The rail's titled sections' truth (panel-slot): the registry
    /// report lands here; the drain-side close rides it the dialog's
    /// way — a reload cleared the interpreter's seats.
    fn note_panel_views(
        &mut self,
        views: Vec<dropterm::core::lua_host::PanelViewRow>,
        cx: &mut Context<Self>,
    ) {
        // The rails' gap lines wait for this report (rail-sections
        // spec, left-rail spec). Both latch before the early return,
        // so a first report of no views counts.
        self.rail_section_notices.note_registry_report();
        self.left_rail_section_notices.note_registry_report();
        // A parked summon performs once at the report it receives
        // (panel-float decision 7), before the early return: a bare
        // report is the one a parked summon waits for when nobody was
        // woken. The registry is brought up to date first, so the
        // Panel's new members are its own when the summon decides.
        let parked = std::mem::take(&mut self.pending_summons);
        let changed = views != self.panel_views;
        if changed {
            let ids: Vec<&str> = views.iter().map(|row| row.id.as_str()).collect();
            println!(
                "dropterm: plugins: panel views {ids:?} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            self.panel_views.clone_from(&views);
            self.panel_rail.note_views(views);
            self.derive_panels();
        }
        let mut performed = false;
        for (id, parked) in parked {
            if let Some(panel) = self.panels.row(&id) {
                // The row's summon performs the declared act; a
                // `float` call floats whatever the act says. Either
                // carries its suggestion to the float it may open.
                let decision = match parked {
                    Parked::Declared(_) => self.summon_decision(panel),
                    Parked::Float(_) => Summon::Float(id.clone()),
                };
                let bounds = match parked {
                    Parked::Declared(bounds) | Parked::Float(bounds) => bounds,
                };
                self.perform_summon(&id, decision, bounds, cx);
                performed = true;
            }
        }
        if changed {
            self.close_dialog(cx);
        }
        if changed || performed {
            cx.notify();
        }
    }

    /// The rail's two gap lines (rail-sections spec): the resolver
    /// over the live state, handed to the memo, which returns a line
    /// when its list changed and is not empty. The tick loop calls it
    /// once per tick and prints what comes back, whatever the gate
    /// says, since a gap is the user's to see with the rail off too.
    /// Because the evaluation is per tick, any write to the list is
    /// seen at the next tick, through the config echo or not.
    fn note_rail_sections(&mut self) -> Vec<String> {
        let views = self.panel_rail.rail_views();
        let order = order_rail_sections(
            &views,
            self.output_channels.sections(),
            self.config.panel_rail_sections.as_deref(),
        );
        self.rail_section_notices.note(&order)
    }

    /// The left rail's two gap lines (left-rail spec): the right's
    /// read one rail over, with no channel and the left list, latched
    /// by the same registry report. Its lines say `left rail
    /// sections`; the gate is not read, as the right's is not.
    fn note_left_rail_sections(&mut self) -> Vec<String> {
        let views = self.panel_rail.views_on(PanelSeat::LeftRail);
        let order = self.rail_order(&views, &self.output_channels, PanelSeat::LeftRail);
        self.left_rail_section_notices.note(&order)
    }

    /// The Side panel page's rows for `seat`'s rail (rail-settings
    /// spec, left-rail spec): one read of that rail's running list,
    /// the registry's rows on that rail, and the open channels, which
    /// stand on the right rail alone. Nothing is stored: the page
    /// rebuilds the rows on every render and every press, so a second
    /// copy can never go stale.
    pub(crate) fn rail_setting_rows(&self, seat: PanelSeat) -> Vec<RailSettingRow> {
        let views = self.panel_rail.views_on(seat);
        match seat {
            PanelSeat::RightRail => rail_setting_rows(
                self.config.panel_rail_sections.as_deref(),
                &views,
                self.output_channels.sections(),
            ),
            PanelSeat::LeftRail => rail_setting_rows(
                self.config.left_rail_sections.as_deref(),
                &views,
                std::iter::empty(),
            ),
        }
    }

    /// The write a rail's list press commits (left-rail spec): the
    /// seat's own list key. Both presses write through it, so a press
    /// can never reach the other rail's list.
    fn rail_sections_write(
        seat: PanelSeat,
        list: Vec<String>,
    ) -> dropterm::core::settings::PlannedWrite {
        match seat {
            PanelSeat::RightRail => dropterm::core::settings::PlannedWrite::PanelRailSections(list),
            PanelSeat::LeftRail => dropterm::core::settings::PlannedWrite::LeftRailSections(list),
        }
    }

    /// One press of a row's toggle on the Side panel page
    /// (rail-settings spec): the plan is drawn against the live rows,
    /// by address, and written through the one settings write path,
    /// which lands it on the running config at once. A press that
    /// changes nothing writes nothing.
    pub(crate) fn rail_section_toggle(
        &mut self,
        seat: PanelSeat,
        address: &str,
        ticked: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(list) = plan_rail_section_toggle(&self.rail_setting_rows(seat), address, ticked)
        {
            self.write_settings(&Self::rail_sections_write(seat, list));
        }
        cx.notify();
    }

    /// One press of a row's Up or Down on the Side panel page
    /// (rail-settings spec): the toggle's own shape over the move
    /// planner.
    pub(crate) fn rail_section_move(
        &mut self,
        seat: PanelSeat,
        address: &str,
        direction: dropterm::core::settings::ReorderDirection,
        cx: &mut Context<Self>,
    ) {
        if let Some(list) =
            plan_rail_section_move(&self.rail_setting_rows(seat), address, direction)
        {
            self.write_settings(&Self::rail_sections_write(seat, list));
        }
        cx.notify();
    }

    /// One channel's open (output-channels spec): the seat is taken
    /// — idempotent, the store's own rule — and the log lines the
    /// open costs come back for the drain to print: the creation
    /// line, on the seat's first open only, and — once per session —
    /// the notice that the rail's gate is off, since a section may
    /// stand where nothing shows it.
    fn open_output_channel(
        &mut self,
        plugin: &str,
        name: &str,
        panel: Option<String>,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        if self.output_channels.open(plugin, name, panel) {
            lines.push(format!(
                "dropterm: plugins: output channel '{name}' opened by '{plugin}'"
            ));
            if !self.config.panel_rail_enabled && self.output_channels.note_opened_unseen() {
                lines.push(
                    "dropterm: plugins: output channels are not visible: the rail is off (panel_rail_enabled)"
                        .to_owned(),
                );
            }
        }
        self.derive_panels();
        lines
    }

    /// The channels whose plugin left the last scan (output-channels
    /// spec): swept, and the one line their leaving costs when any
    /// dropped — a sweep with nothing to drop is quiet.
    fn sweep_output_channels(&mut self) -> Option<String> {
        let swept = self.output_channels.sweep(
            self.plugin_manifests
                .iter()
                .map(|plugin| plugin.id.as_str()),
        );
        self.derive_panels();
        (swept > 0).then(|| {
            format!(
                "dropterm: plugins: {swept} output channel{} swept: their plugins left the scan",
                if swept == 1 { "" } else { "s" }
            )
        })
    }

    /// The commands registry's sync (script-commands spec): the
    /// keybind editor's runtime rows, merged with the manifest-declared
    /// set one seat per slug (plugin-manifest advertising — the
    /// manifest wins the row when a slug stands in both), the
    /// reload-close riding the dialog's rule.
    fn note_script_commands(
        &mut self,
        commands: Vec<dropterm::core::keybinds::CommandRow>,
        cx: &mut Context<Self>,
    ) {
        self.runtime_script_commands = commands;
        self.remerge_script_commands(cx);
    }

    /// Re-merge the declared and runtime command sets into the
    /// advertising rows — the rescan's own re-entry point, so a
    /// manifest change drops or adds its rows without touching the
    /// runtime seats.
    fn remerge_script_commands(&mut self, cx: &mut Context<Self>) {
        let merged = merge_script_command_rows(
            &self.declared_command_rows(),
            self.runtime_script_commands.clone(),
        );
        if merged == self.script_commands {
            return;
        }
        let names: Vec<&str> = merged.iter().map(|command| command.name.as_str()).collect();
        println!(
            "dropterm: plugins: commands registry {names:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.script_commands = merged;
        self.close_dialog(cx);
        cx.notify();
    }

    /// The manifest-declared commands as advertising rows, in dir
    /// order — the scan's registry speaking, no interpreter.
    fn declared_command_rows(&self) -> Vec<dropterm::core::keybinds::CommandRow> {
        declared_command_rows_of(&self.plugin_manifests)
    }

    /// The settings store's path (plugin-manifest PM5): the config
    /// dir's own file — derived from the plugins dir's parent so the
    /// derivation cannot drift from the dir the host scans (and so a
    /// test's scratch plugins dir carries its own isolated store).
    fn plugins_store_path(&self) -> std::path::PathBuf {
        self.lua_host.plugins_dir().parent().map_or_else(
            || {
                dropterm::core::config::store::store_dir()
                    .join(dropterm::core::plugins_manifest::STORE_FILE_NAME)
            },
            |dir| dir.join(dropterm::core::plugins_manifest::STORE_FILE_NAME),
        )
    }

    /// One Plugins page editor's write (plugin-manifest PM5): the
    /// declared row gates the value — an unknown row or a wrong-typed
    /// value sets the row's inline error and keeps the prior store
    /// value standing; a valid one clears the error, updates the
    /// shell's values, writes the store atomically, and pushes the
    /// host's carry. The window is the store's only writer.
    pub(crate) fn plugin_setting_write(
        &mut self,
        plugin_id: &str,
        key: &str,
        value: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let row = self
            .plugin_manifests
            .iter()
            .find(|plugin| plugin.id == plugin_id)
            .and_then(|plugin| plugin.settings.iter().find(|row| row.key == key));
        let Some(row) = row else {
            self.plugin_setting_errors.insert(
                (plugin_id.to_owned(), key.to_owned()),
                "no declared row for this key".to_owned(),
            );
            cx.notify();
            return;
        };
        if !dropterm::core::plugins_manifest::value_matches_kind(&row.kind, &value) {
            self.plugin_setting_errors.insert(
                (plugin_id.to_owned(), key.to_owned()),
                format!("the value does not match the row's '{}' type", {
                    // The kind word the manifest speaks, for the message.
                    match &row.kind {
                        dropterm::core::plugins_manifest::SettingKind::Boolean { .. } => "boolean",
                        dropterm::core::plugins_manifest::SettingKind::String { .. } => "string",
                        dropterm::core::plugins_manifest::SettingKind::Number { .. } => "number",
                        dropterm::core::plugins_manifest::SettingKind::Enum { .. } => "enum",
                        dropterm::core::plugins_manifest::SettingKind::Array { .. } => "array",
                        dropterm::core::plugins_manifest::SettingKind::Object { .. } => "object",
                    }
                }),
            );
            cx.notify();
            return;
        }
        self.plugin_setting_errors
            .remove(&(plugin_id.to_owned(), key.to_owned()));
        self.plugin_settings_values
            .entry(plugin_id.to_owned())
            .or_default()
            .insert(key.to_owned(), value);
        let path = self.plugins_store_path();
        if let Err(err) =
            dropterm::core::plugins_manifest::write_store(&path, &self.plugin_settings_values)
        {
            println!("dropterm: plugins: the settings store would not write: {err}");
        }
        self.push_plugin_settings();
        cx.notify();
    }

    /// One editor row's inline error (plugin-manifest PM5).
    pub(crate) fn plugin_setting_error(&self, plugin_id: &str, key: &str) -> Option<&String> {
        self.plugin_setting_errors
            .get(&(plugin_id.to_owned(), key.to_owned()))
    }

    /// The settings store's push (plugin-manifest PM4): the shell's
    /// current per-plugin values cross to the host as one passive
    /// command — the boot arm and the settings save's own step (the
    /// Plugins page calls it after its writes, PM5).
    fn push_plugin_settings(&self) {
        self.lua_host
            .send(dropterm::core::lua_host::HostCommand::SettingsSync {
                values: self.plugin_settings_values.clone(),
            });
    }

    /// The tab mirror's push (panel-bands decision 16): the fleet's
    /// ids in strip order cross to the host whenever they change, one
    /// passive command on the tick's apply point. The `dropterm.tabs`
    /// verbs are judged against what stood at the last push, so one
    /// for a tab this tick opened or closed is judged a tick late.
    fn push_tabs_mirror(&mut self) {
        let ids: Vec<u32> = self.tabs.records().iter().map(|tab| tab.id.0).collect();
        if ids != self.tabs_mirror {
            self.tabs_mirror = ids;
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::TabsSync {
                    tabs: self.tabs_mirror.clone(),
                });
        }
    }

    /// The labels mirror's push (tab-labels), `push_tabs_mirror`'s
    /// shape: each labelled tab's id and label cross to the host
    /// whenever the set changes, so a command run's ctx reads the
    /// ctx tab's standing label. One passive command; no load rides
    /// it.
    fn push_tab_labels(&mut self) {
        let labels: Vec<(u32, dropterm::core::tabs::TabLabel)> = self
            .tabs
            .records()
            .iter()
            .filter_map(|tab| tab.label.clone().map(|label| (tab.id.0, label)))
            .collect();
        if labels != self.tab_labels {
            self.tab_labels = labels;
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::TabLabelsSync {
                    labels: self.tab_labels.clone(),
                });
        }
    }

    /// The plugin scope of the tab `id`, resolved from the live config
    /// at the call: the per-tab lookup every shell-side filter reads.
    /// `None` (no active tab) is every plugin. Nothing is baked at
    /// spawn, so a profile edit holds from the next dispatch.
    fn tab_scope(&self, id: Option<TabId>) -> PluginScope {
        let profile = id.and_then(|id| self.tabs.profile_id_of(id));
        plugin_scope(&self.config.profiles, profile)
    }

    /// Each tab's plugin rows for its own right-click menu
    /// (plugin-tab-menu spec), composed under that tab's own scope:
    /// a tab whose profile leaves every declaring plugin out stands
    /// in no entry, and its menu shows no `Plugins` entry.
    fn tab_plugin_rows(
        &self,
    ) -> HashMap<TabId, Vec<dropterm::core::context_menu::PluginTabMenuRow>> {
        self.tabs
            .records()
            .iter()
            .filter_map(|tab| {
                let scope = self.tab_scope(Some(tab.id));
                let rows = dropterm::core::context_menu::compose_tab_menu(
                    &self.plugin_manifests,
                    Some(&scope),
                );
                (!rows.is_empty()).then_some((tab.id, rows))
            })
            .collect()
    }

    /// The scope map over the live tabs, the shape
    /// [`dropterm::core::lua_host::HostCommand::SetTabScopes`]
    /// carries: a tab stands in it only under [`PluginScope::Only`],
    /// since an absent tab runs every plugin.
    fn tab_scopes(&self) -> TabScopes {
        self.tabs
            .records()
            .iter()
            .filter_map(|tab| match self.tab_scope(Some(tab.id)) {
                PluginScope::Only(plugins) => Some((tab.id.0, plugins)),
                PluginScope::Every => None,
            })
            .collect()
    }

    /// The scope map's push, [`Self::push_tabs_mirror`]'s shape: the
    /// whole map crosses to the host whenever it differs from the
    /// last one sent. The gate opens on the host's own initial state
    /// (an empty map), so an unscoped fleet never pushes and never
    /// spawns the host over it.
    ///
    /// A tab whose scope moved loses what the now-refused plugins
    /// left on it: its decoration clears and a provider-set title
    /// withdraws, under its rename. The shell cannot tell which
    /// plugin holds a seat, so every changed tab clears and both ask
    /// gates re-ask the whole list once, refilling the tabs an
    /// allowed plugin still names. Tabs whose scope stood are not
    /// touched, and a map change no live tab felt (a scoped tab
    /// closed) re-asks nobody.
    fn sync_tab_scopes(&mut self) {
        let scopes = self.tab_scopes();
        if scopes == self.tab_scopes_pushed {
            return;
        }
        let ids: Vec<TabId> = self.tabs.records().iter().map(|tab| tab.id).collect();
        let mut changed = false;
        for id in ids {
            let before = self
                .tab_scopes_pushed
                .get(&id.0)
                .map_or(PluginScope::Every, |plugins| {
                    PluginScope::Only(plugins.clone())
                });
            if before == self.tab_scope(Some(id)) {
                continue;
            }
            changed = true;
            self.tabs.note_decoration(id, None);
            self.tabs.note_script_title(id, None);
        }
        if changed {
            self.tab_titles.invalidate();
            self.tab_chips.invalidate();
        }
        self.tab_scopes_pushed = scopes.clone();
        self.lua_host
            .send(dropterm::core::lua_host::HostCommand::SetTabScopes { scopes });
    }

    /// The Panel mirror's push (panel-verbs spec): the standing
    /// Panels' ids in row order cross to the host whenever they
    /// change, one passive command on the tick's apply point,
    /// [`Self::push_tabs_mirror`]'s shape. Never at construction: the
    /// host thread spawns on its first work item, and a push is not
    /// what should spawn it in every session.
    fn push_panels_mirror(&mut self) {
        let ids: Vec<String> = self
            .panels
            .rows()
            .iter()
            .map(|row| row.id.clone())
            .collect();
        if ids != self.panels_mirror {
            self.panels_mirror = ids;
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::PanelsSync {
                    panels: self.panels_mirror.clone(),
                });
        }
    }

    /// The watcher's shell-side half (plugin-manifest): the scan
    /// re-runs and the advertising rows re-merge, so a manifest edit
    /// or removal lands on the rows at the same reload the host's
    /// interpreter feels.
    fn rescan_manifests(&mut self, cx: &mut Context<Self>) {
        let mut scan = dropterm::core::plugins_manifest::scan(self.lua_host.plugins_dir());
        dropterm::core::plugins_manifest::merge_embedded(&mut scan, self.lua_host.embedded());
        for line in &scan.logs {
            println!("dropterm: plugins: {line}");
        }
        self.plugin_manifests = scan.plugins;
        // The clipboard watch follows the fresh scan (clipboard-signal
        // spec): a plugin that stopped declaring `clipboard-watch`
        // lets the watch go, and one that started stands it up.
        self.lua_host.clipboard_watch_permitted(
            &dropterm::core::plugins_manifest::clipboard_watchers(&self.plugin_manifests),
        );
        // The bands follow the fresh scan (panel-bands): a band keeps
        // its state across a plugin's reload.
        self.bands.redeclare(&self.plugin_manifests);
        // The channels outlive the interpreter, never the plugin: a
        // plugin the scan no longer sees takes its channels with it
        // (output-channels spec).
        if let Some(line) = self.sweep_output_channels() {
            println!("{line}");
            cx.notify();
        }
        // The Panels follow the fresh scan (panel-float): a declared
        // Panel stands from its manifest alone.
        if self.derive_panels() {
            cx.notify();
        }
        // The manifest sheets feed the engine (style-engine SE3):
        // the whole scan's rules, dir order — chrome restyles from
        // launch and on every watcher reload, no interpreter.
        let rules = self
            .plugin_manifests
            .iter()
            .flat_map(|plugin| plugin.styles.iter().cloned())
            .collect();
        self.style_engine.borrow_mut().replace_manifest(rules);
        self.remerge_script_commands(cx);
        self.note_menu_rows();
    }

    /// The tab a `dropterm.tabs` verb names, when it still stands
    /// (panel-bands decision 16): the mirror the verb was judged
    /// against may be a fleet change behind, and a verb for a tab
    /// that closed costs one line and nothing else.
    fn standing_tab(&self, verb: &str, tab: u32) -> Option<TabId> {
        let id = TabId(tab);
        if self.tabs.records().iter().any(|record| record.id == id) {
            Some(id)
        } else {
            println!("dropterm: plugins: tabs {verb} dropped: tab {tab} is gone");
            None
        }
    }

    /// One `dropterm.tabs` verb, applied through the path the strip's
    /// own callback takes, by the tab's id (panel-bands decision 16).
    /// A refusal only the shell can know costs one line and nothing
    /// else: a tab gone since the mirror's last push, a pinned tab's
    /// move, or a profile name the config does not carry.
    fn apply_plugin_tab_verb(&mut self, verb: TabVerb, cx: &mut Context<Self>) {
        // The reference bar's rule, as on every strip callback: a
        // press away from an open rename commits it first.
        self.commit_open_rename(cx);
        match verb {
            TabVerb::New { profile } => match profile {
                None => self.new_tab(cx),
                Some(name) => {
                    // The `+`'s dropdown names a profile by its index
                    // into the config's list (py-5).
                    match self
                        .config
                        .profiles
                        .iter()
                        .position(|profile| profile.name == name)
                    {
                        Some(index) => self.open_profile_tab(index, cx),
                        None => {
                            println!(
                                "dropterm: plugins: tabs new dropped: no profile named {name}"
                            );
                        }
                    }
                }
            },
            TabVerb::Select { tab } => {
                if let Some(id) = self.standing_tab("select", tab) {
                    self.select_tab(id, cx);
                }
            }
            TabVerb::Close { tab } => {
                if let Some(id) = self.standing_tab("close", tab) {
                    self.request_close_windowless(id, cx);
                }
            }
            TabVerb::Rename { tab, title } => {
                if let Some(id) = self.standing_tab("rename", tab)
                    && self.tabs.commit_rename(id, &title)
                {
                    println!(
                        "dropterm: plugins: tab {id:?} renamed -> {title:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabVerb::Duplicate { tab } => {
                if let Some(id) = self.standing_tab("duplicate", tab) {
                    self.duplicate_tab(id, cx);
                }
            }
            TabVerb::Move { tab, to } => {
                let row = self
                    .tabs
                    .records()
                    .iter()
                    .position(|record| record.id.0 == tab);
                match row {
                    None => println!("dropterm: plugins: tabs move dropped: tab {tab} is gone"),
                    Some(from) if self.tabs.records()[from].pinned => {
                        println!("dropterm: plugins: tabs move dropped: tab {tab} is pinned");
                    }
                    // The row it already holds: nothing to do, and
                    // nothing to say.
                    Some(from) if from == to => {}
                    Some(_) if to >= self.tabs.records().len() => println!(
                        "dropterm: plugins: tabs move dropped: tab {tab} cannot move to index {to} of {}",
                        self.tabs.records().len()
                    ),
                    // The drag's own drop.
                    Some(_) => self.tab_moved(TabId(tab), to, cx),
                }
            }
            TabVerb::Pin { tab } => {
                if let Some(id) = self.standing_tab("pin", tab)
                    && self.tabs.toggle_pin(id)
                {
                    println!(
                        "dropterm: plugins: tab {id:?} pin toggled at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
            TabVerb::Label { tab, label } => {
                if let Some(id) = self.standing_tab("label", tab)
                    && self.tabs.set_label(id, label)
                {
                    println!(
                        "dropterm: plugins: tab {id:?} label written at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                    cx.notify();
                }
            }
        }
    }

    /// The tick's drain: every event off the Lua host lands here, one
    /// arm per event.
    #[expect(
        clippy::too_many_lines,
        reason = "the host's whole out-arm in one walk: every event's own arm, the pump's shape"
    )]
    fn drain_lua_host(&mut self, cx: &mut Context<Self>) {
        while let Some(event) = self.lua_host.try_event() {
            match event {
                dropterm::core::lua_host::HostEvent::Log(line) => println!("{line}"),
                dropterm::core::lua_host::HostEvent::SegmentsDirty => {
                    // A script pulled its own refresh through the
                    // reserved emit: the pull is the one cadence's
                    // second trigger (panel-slot), and the rail
                    // re-asks with it.
                    self.panel_rail.note_dirty();
                }
                dropterm::core::lua_host::HostEvent::OpenDialog { spec } => {
                    self.pending_dialog = Some(spec);
                    cx.notify();
                }
                dropterm::core::lua_host::HostEvent::OutputOpen {
                    plugin,
                    name,
                    panel,
                } => {
                    let lines = self.open_output_channel(&plugin, &name, panel);
                    for line in &lines {
                        println!("{line}");
                    }
                    if !lines.is_empty() {
                        cx.notify();
                    }
                }
                dropterm::core::lua_host::HostEvent::OutputLine { plugin, name, text } => {
                    self.output_channels.line(&plugin, &name, text);
                    cx.notify();
                }
                dropterm::core::lua_host::HostEvent::OutputClear { plugin, name } => {
                    self.output_channels.clear(&plugin, &name);
                    cx.notify();
                }
                // The progress seat's whole report (progress-slot
                // spec): stored as it came, an empty one included, and
                // the band's next refresh lays it.
                dropterm::core::lua_host::HostEvent::Progress { item } => {
                    self.script_progress = item;
                    cx.notify();
                }
                dropterm::core::lua_host::HostEvent::PanelViewsSync { views } => {
                    self.note_panel_views(views, cx);
                }
                dropterm::core::lua_host::HostEvent::PanelAnswer {
                    token,
                    stale,
                    values,
                } => {
                    self.panel_rail.apply_reply(token, stale, values);
                    cx.notify();
                }
                dropterm::core::lua_host::HostEvent::TabVerb(verb) => {
                    self.apply_plugin_tab_verb(verb, cx);
                }
                dropterm::core::lua_host::HostEvent::PanelVerb {
                    call,
                    panel,
                    bounds,
                } => self.apply_panel_verb(call, &panel, bounds, cx),
                dropterm::core::lua_host::HostEvent::TabChipsProvider { sources } => {
                    // The report's list against the last one
                    // (tab-chips-compose). An empty list closes the
                    // gate and clears nothing, one source leaving's
                    // rule; the same non-empty list again is no
                    // arrival, so a reload that registers the same
                    // sources asks nobody; and a different non-empty
                    // list arms one whole-list re-ask, so a source
                    // that joined is asked at once and one that left
                    // withdraws its keys, the round's reply replacing
                    // every tab's decoration.
                    let changed = sources != self.tab_chips_sources;
                    self.tab_chips.note_provider(!sources.is_empty());
                    if changed && !sources.is_empty() {
                        self.tab_chips.invalidate();
                    }
                    self.tab_chips_sources = sources;
                }
                dropterm::core::lua_host::HostEvent::TabRowsProvider { present } => {
                    self.tab_rows.note_provider(present);
                    // A load that ends with no source returns every
                    // tab to the app's own (tab-rows spec, R11). The
                    // badge seat above keeps its decorations painted
                    // when its source leaves; this seat clears.
                    if !present && self.tabs.clear_content() {
                        cx.notify();
                    }
                }
                dropterm::core::lua_host::HostEvent::TabChips {
                    token,
                    stale,
                    values,
                } => self.land_tab_chips(token, stale, values, cx),
                dropterm::core::lua_host::HostEvent::TabRows {
                    token,
                    stale,
                    values,
                } => self.land_tab_rows(token, stale, values, cx),
                dropterm::core::lua_host::HostEvent::TabTitleProvider { present } => {
                    self.tab_titles.note_provider(present);
                    self.close_dialog(cx);
                }
                dropterm::core::lua_host::HostEvent::CommandsSync { commands } => {
                    self.note_script_commands(commands, cx);
                }
                dropterm::core::lua_host::HostEvent::StylesSync { plugin, rules } => {
                    // The caller's whole sheet, replacing (SE3): the
                    // plugin's old rules leave, the new rules join at
                    // the arrival end, and the surfaces repaint by
                    // the standing notify.
                    self.style_engine
                        .borrow_mut()
                        .replace_runtime_sheet(&plugin, rules);
                    cx.notify();
                }
                dropterm::core::lua_host::HostEvent::StylesReset => {
                    // A fresh interpreter: every runtime sheet died
                    // with the old one (SE3) — the shell drops all
                    // runtime sheets, manifest sheets standing.
                    let dropped = self.style_engine.borrow_mut().clear_runtime_sheets();
                    if dropped > 0 {
                        println!(
                            "dropterm: plugins: {dropped} runtime style rules dropped at reload"
                        );
                        cx.notify();
                    }
                }
                dropterm::core::lua_host::HostEvent::SendText { tab, text } => {
                    // Fire-and-forget the other way (script-commands
                    // spec): the tick writes the bytes to the named
                    // pane's PTY as raw input — the typed-input path,
                    // no bracketed paste — and a dead tab drops with
                    // one line, nothing written.
                    let id = TabId(tab);
                    match self.panes.get(&id) {
                        Some(pane) => {
                            let engine = pane.read(cx).terminal.clone();
                            let mut engine = engine.lock().expect("engine lock");
                            engine.input_scroll(text.into_bytes());
                            engine.needs_update = true;
                        }
                        None => {
                            println!("dropterm: plugins: send_text dropped: tab {tab} is gone");
                        }
                    }
                }
                dropterm::core::lua_host::HostEvent::TabTitles {
                    token,
                    stale,
                    values,
                } => {
                    // The stale ladder's landing step: a matched reply
                    // writes each tab's script answer (None = the
                    // default-title fallback) and re-resolves under
                    // the live mode — the rename above it untouched;
                    // a stale or superseded reply dropped whole
                    // upstream keeps every prior.
                    if let Some(values) = self.tab_titles.apply_reply(token, stale, values) {
                        for value in values {
                            let id = dropterm::core::tabs::TabId(value.tab);
                            if self.tabs.note_script_title(id, value.title)
                                && let Some(tab) =
                                    self.tabs.records().iter().find(|tab| tab.id == id)
                            {
                                println!("dropterm: tab {id:?} script title -> {}", tab.title);
                            }
                        }
                        cx.notify();
                    }
                }
                dropterm::core::lua_host::HostEvent::LinkAnswer { stale, .. } => {
                    // The link-open ask's reply (clickable-text spec).
                    // Nothing asks yet — the open side is that module's
                    // — and the stale rule stands the day it does: a
                    // trip past the soft bound drops whole at the
                    // drain, like every ask's.
                    let _ = stale;
                }
                // The open_url request's landing (clickable-text
                // spec, link-hooks task 7): the opener seam runs, and
                // a landed open with hide set rides the images
                // panel's own funnel — the same
                // `system_open_landed` the panel's Open verb lands
                // through. A refusal is one line, the address and
                // the error named, nothing else moves.
                dropterm::core::lua_host::HostEvent::OpenUrl { url, hide } => {
                    match (self.open_url_opener)(&url) {
                        Ok(()) => {
                            if hide {
                                self.system_open_landed(cx);
                            }
                        }
                        Err(err) => {
                            println!("dropterm: plugins: open_url refused '{url}': {err}");
                        }
                    }
                }
                // The hide request rides the funnel the user's own
                // hide takes: one signal on the wire, decided at the
                // tick's window point (link-hooks task 7).
                dropterm::core::lua_host::HostEvent::Hide => self.request_hide(),
                // The run request: the palette row by id, on the
                // dispatch's own ctx tab, through `run_palette_row`'s
                // one road (link-hooks task 7).
                dropterm::core::lua_host::HostEvent::RunRow { tab, name, args } => {
                    self.run_palette_row(TabId(tab), &name, &args, cx);
                }
            }
        }
    }

    /// The tab-chips reply's landing step (panel-bands decision 13),
    /// the titles' own shape: a matched reply writes each tab's
    /// decoration (`None` clears it), a tab the source malformed is
    /// absent and keeps its prior, and a stale or superseded reply
    /// drops whole.
    fn land_tab_chips(
        &mut self,
        token: u64,
        stale: bool,
        values: Vec<dropterm::core::tabs::TabChipValue>,
        cx: &mut Context<Self>,
    ) {
        if let Some(values) = self.tab_chips.apply_reply(token, stale, values) {
            for value in values {
                self.tabs
                    .note_decoration(TabId(value.tab), value.decoration);
            }
            cx.notify();
        }
    }

    /// The tab rows reply's landing step (tab-rows spec), the
    /// decoration's own shape: a matched reply writes each tab's
    /// content (`None` is the app's own tab and clears it), a tab the
    /// source malformed is absent and keeps its prior, and a stale or
    /// superseded reply drops whole.
    fn land_tab_rows(
        &mut self,
        token: u64,
        stale: bool,
        values: Vec<dropterm::core::tabs::TabRowValue>,
        cx: &mut Context<Self>,
    ) {
        if let Some(values) = self.tab_rows.apply_reply(token, stale, values) {
            for value in values {
                self.tabs.note_content(TabId(value.tab), value.content);
            }
            cx.notify();
        }
    }

    /// The status gather (panel-bands): the tick's snapshot of the
    /// active tab's facts, read off the engine and the filesystem
    /// once, which the mirror carries to every band view's ctx. The
    /// render path performs zero filesystem reads by construction.
    /// The tick also clears the refusal verdict's and the copied
    /// chip's seats when their windows pass, keeps the clock's text,
    /// and logs the command timer's boundary rows.
    #[expect(
        clippy::too_many_lines,
        reason = "the reference app's own assembly shape: every seat's read beside its gate, one StatusInputs build"
    )]
    fn refresh_status_band(&mut self, cx: &mut Context<Self>) {
        // The refusal verdict's expiry (the audit's F7): the tick
        // clears the chip when its 3 s window passes.
        if let Some((_, until)) = self.paste_refusal
            && Instant::now() >= until
        {
            self.paste_refusal = None;
            cx.notify();
        }
        // The link verdict's expiry (clickable-text spec, link-hooks
        // task 6): the refusal's own window, the same tick.
        if let Some((_, until)) = self.link_verdict
            && Instant::now() >= until
        {
            self.link_verdict = None;
            cx.notify();
        }
        // A band chip's copy flash (panel-bands): the copy's own
        // window.
        if let Some((_, until)) = self.chip_copied
            && Instant::now() >= until
        {
            self.chip_copied = None;
            cx.notify();
        }
        // The clock recomputes each tick and flips exactly at the
        // minute boundary (a pure format of now, never a timer of
        // this shell's own; the tick is the wake). Always gathered:
        // a band view's ctx carries it.
        let text = status::clock_text(&jiff::Zoned::now());
        if self.status_clock.as_deref() != Some(text.as_str()) {
            // The minute-boundary row (gn-1's walk evidence): the
            // text flips only at a boundary, so each logged flip
            // names the tick the clock turned on.
            println!(
                "dropterm: status clock flipped to {text} at +{}ms",
                self.boot.elapsed().as_millis()
            );
            // The flip is the paint the clock chip needs: notify
            // here, not every tick (the scaffold's unconditional
            // notify rebuilt the tree ten times a second busy or
            // idle).
            cx.notify();
        }
        self.status_clock = Some(text);
        let Some(pane) = self.active_pane() else {
            // No pane, no facts: the mirror a band view reads empties.
            self.status_mirror = serde_json::Value::Null;
            return;
        };
        // Every engine read the inputs need, under one guard — then
        // the two filesystem reads outside it (the reference's own
        // split: the comm read and the `.git` walk are the band's
        // lone syscalls, refreshed at event points, never per
        // frame). Every read is ungated (panel-bands): the mirror a
        // band view's ctx carries needs every fact whatever the old
        // band's keys hide, and those keys gate their own seats at
        // the resolve.
        let engine = pane.read(cx).terminal.clone();
        let (
            foreground,
            cwd,
            zoom_adj,
            grid,
            spawn_grid,
            scrolled_back,
            reported_cwd,
            exit_status,
            (live_running, running_elapsed),
            frozen_duration,
            progress,
            program_status,
            missed_activity,
            attention_red,
            attention_bright_red,
        ) = {
            let mut engine = engine.lock().expect("engine lock");
            // A dead reporter's last number never outlives its
            // window: the decay lands at the tick within 100 ms of
            // the deadline (the reference sleeps to the instant;
            // this shell's tick is the wake).
            engine.expire_progress();
            let frozen_duration = engine.command_frozen();
            let colors = engine.colors();
            let scheme_red = |rgb: alacritty_terminal::vte::ansi::Rgb| {
                (
                    f32::from(rgb.r) / 255.0,
                    f32::from(rgb.g) / 255.0,
                    f32::from(rgb.b) / 255.0,
                )
            };
            (
                engine.foreground_process_name(),
                engine.working_directory(),
                engine.zoom_adj(),
                engine.grid(),
                engine.spawn_grid(),
                engine.scrolled_back_lines(),
                // The path seat's authoritative source (osc7-cwd
                // spec), gathered ungated like the ssh stand-in it
                // outranks: the branch rule reads the fact even when
                // the path key hides the seat.
                engine.reported_cwd(),
                engine.command_exit(),
                engine.command_live(),
                frozen_duration,
                engine.reported_progress(),
                engine.program_status(),
                engine.missed_activity(),
                colors[alacritty_terminal::vte::ansi::NamedColor::Red as usize].map(scheme_red),
                colors[alacritty_terminal::vte::ansi::NamedColor::BrightRed as usize]
                    .map(scheme_red),
            )
        };
        // The live elapsed's figure flips per second while a command
        // runs: that flip is the paint the command chip needs, so the
        // tick notifies on it (the scaffold notified every 100 ms
        // unconditionally). Frozen pairs are static — nothing ticks.
        let elapsed_figure = running_elapsed.map(|elapsed| elapsed.as_secs());
        if self.status_elapsed_figure != elapsed_figure {
            self.status_elapsed_figure = elapsed_figure;
            cx.notify();
        }
        // The ssh stand-in (status-remote spec): the cmdline read
        // waits for an ssh foreground, and the engine re-verifies the
        // comm before the read itself. Always gathered: the mirror
        // carries it.
        let ssh_destination = (foreground.as_deref() == Some("ssh"))
            .then(|| engine.lock().expect("engine lock").ssh_destination())
            .flatten();
        // The narration name for the frozen pairing (command-lifecycle
        // OQ-1): the last comm sampled running on this tab, kept
        // per-tab so a switch can never pair one tab's name with
        // another's duration.
        if let (Some(id), Some(name)) = (self.tabs.active_id(), foreground.as_deref()) {
            self.tabs.note_running_comm(id, name.to_string());
        }
        let frozen_name = self
            .tabs
            .active_id()
            .and_then(|id| self.tabs.running_comm(id));
        // Always gathered, the `.git` walk included: the mirror
        // carries the branch.
        let branch = status::git_branch(cwd.as_deref());
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let shell = self.config.resolved_shell();
        let frozen =
            frozen_duration.map(|duration| (frozen_name.clone().unwrap_or_default(), duration));
        // The inputs, built once a tick and ungated (panel-bands):
        // the mirror a band view's ctx carries needs every fact.
        let inputs = StatusInputs {
            home: home.as_deref(),
            cwd: cwd.as_deref(),
            reported_cwd: reported_cwd.clone(),
            hostname: self.hostname.as_deref(),
            shell: &shell,
            // The profile seat (py-5): the active tab's id resolved
            // against the live config — a deleted or renamed profile
            // reads absent, never a stale name.
            profile_name: self
                .tabs
                .active_id()
                .and_then(|id| self.tabs.profile_id_of(id))
                .and_then(|id| dropterm::core::profile::find(&self.config.profiles, id))
                .map(|profile| profile.name.as_str()),
            zoom_adj,
            // The zoom step every spawn builds from — core's own
            // default, the same leg the libcosmic assembly reads.
            zoom_step_mul_100: dropterm::core::terminal::TerminalOptions::default()
                .font_size_zoom_step_mul_100,
            foreground: foreground.as_deref(),
            branch: branch.as_deref(),
            grid: Some(grid),
            spawn_grid: Some(spawn_grid),
            tab_position: self.tabs.position().map(|(index, total)| {
                (
                    u16::try_from(index + 1).unwrap_or(u16::MAX),
                    u16::try_from(total).unwrap_or(u16::MAX),
                )
            }),
            clock: self.status_clock.as_deref(),
            running_elapsed: live_running.then_some(running_elapsed).flatten(),
            frozen: frozen
                .as_ref()
                .map(|(name, duration)| (name.as_str(), *duration)),
            exit_status,
            scrolled_back: Some(scrolled_back),
            // The pasted chip (py-6): the active tab's ledger count —
            // the chip's visibility is its conditionality, zero
            // pastes reads the same as absent.
            pasted: self
                .tabs
                .active_id()
                .and_then(|id| self.tabs.pasted_images(id))
                .map(<[dropterm::core::tabs::PastedImage]>::len),
            progress,
            program_status,
            ssh_destination: ssh_destination.as_deref(),
            missed_activity,
            attention_red,
            attention_bright_red,
            // The host's last progress report (progress-slot spec):
            // a store, never a gather; the resolver gates it on its key.
            script_progress: self.script_progress.as_ref(),
        };
        // The mirror (panel-bands): every fact, ungated, as a band
        // view's ctx carries it.
        self.status_mirror = dropterm::core::lua_host::status_ctx(&inputs);
        // The command timer's boundary rows (the duration rows' walk
        // evidence): one row at each start (the live elapsed's first
        // stand) and each finish (the frozen pair's landing), never
        // per tick.
        let timer_state = (
            live_running.then_some(running_elapsed).flatten().is_some(),
            frozen.clone(),
            exit_status,
        );
        if timer_state != self.command_timer_logged {
            println!(
                "dropterm: status timer live={} frozen={:?} exit={:?} at +{}ms",
                timer_state.0,
                timer_state.1,
                timer_state.2,
                self.boot.elapsed().as_millis()
            );
            self.command_timer_logged = timer_state;
        }
    }

    /// The strip element with every interaction wired (the strip is
    /// view-only: each callback routes one shell call, itself routed
    /// through core).
    #[expect(
        clippy::let_and_return,
        reason = "the one binding names the built element between the long builder chain and the return"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "one builder chain wires the strip's whole gesture surface: rows, corner, rename, the drag's three reports"
    )]
    fn tab_strip(
        &self,
        cx: &mut Context<Self>,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        edge: crate::panels::BandEdge,
        row_height: f32,
    ) -> tab_bar::TabBarView {
        let shell = cx.entity();
        // The strip's palette beside the band's (SE3): same scheme,
        // the strip's own fg and background — one color source.
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        let bg = resolve_theme(&self.config, &self.user_schemes).colors
            [alacritty_terminal::vte::ansi::NamedColor::Background]
            .map_or(strip, |rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, bg);
        let scroll = std::rc::Rc::clone(&self.strip_scroll);
        let rows = self.laid_rows(&palette, fg);
        let copied = self.chip_copied.as_ref().map(|(key, _)| key.clone());
        let on_press = Self::chip_press_route(shell.clone());
        let bar = tab_bar::TabBarView::new(rows, strip, fg, scroll)
            .styled(std::rc::Rc::clone(&self.style_engine), palette)
            .row_height(row_height)
            .edge(edge)
            .chip_press(self.band_font.clone(), copied, on_press)
            .on_select({
                let shell = shell.clone();
                move |id, window, cx: &mut App| {
                    let pointer_x = f32::from(window.mouse_position().x);
                    shell.update(cx, |shell, cx| {
                        shell.note_tab_press(id, pointer_x);
                        shell.select_tab(id, cx);
                    });
                }
            })
            .on_close({
                let shell = shell.clone();
                move |id, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.request_close(id, window, cx));
                }
            })
            .on_rename({
                let shell = shell.clone();
                move |id, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.start_rename(id, window, cx));
                }
            })
            // The drag's reports (tab-drag-preview): the lift, each
            // move over the strip, and the drop, all into the shell
            // that owns the drag.
            .on_drag_start({
                let shell = shell.clone();
                move |dragged, grab_x, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| {
                        shell.tab_drag_started(dragged, grab_x, window, cx);
                    });
                }
            })
            .on_drag_hover({
                let shell = shell.clone();
                move |dragged, to, pointer_x, _window, cx: &mut App| {
                    shell.update(cx, |shell, cx| {
                        shell.tab_drag_hover(dragged, to, pointer_x, cx);
                    });
                }
            })
            .on_move({
                let shell = shell.clone();
                move |dragged, _window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.tab_drag_dropped(dragged, cx));
                }
            })
            .on_menu_pick({
                let shell = shell.clone();
                move |id, pick, window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.tab_menu_pick(id, pick, window, cx));
                }
            })
            .on_cancel_rename({
                let shell = shell.clone();
                move |_window, cx: &mut App| {
                    shell.update(cx, Shell::cancel_open_rename);
                }
            })
            .on_new_tab({
                let shell = shell.clone();
                move |_window, cx: &mut App| {
                    shell.update(cx, Shell::new_tab);
                }
            })
            // The `+` dropdown's pick (py-5): the plain row rides the
            // `+`'s own funnel, a profile row launches the preset.
            .on_plus_menu({
                let shell = shell.clone();
                move |profile, _window, cx: &mut App| match profile {
                    None => shell.update(cx, Shell::new_tab),
                    Some(index) => {
                        shell.update(cx, |shell, cx| shell.open_profile_tab(index, cx));
                    }
                }
            })
            .profile_names(
                self.config
                    .profiles
                    .iter()
                    .map(|profile| profile.name.clone())
                    .collect(),
            )
            // Each tab's plugin rows (plugin-tab-menu spec), composed
            // per tab under that tab's own scope at the render.
            .plugin_menu_rows(self.tab_plugin_rows())
            // The drag in flight (tab-drag-preview): the shell's
            // preview, when there is one.
            .drag(self.tab_drag)
            // The hide button (close-button R1 to R3): shown while the
            // key is on, its arrow by the edge, its tip naming the
            // chord the keybind table holds for the hide action.
            .hide_button(self.hide_button())
            .settings_tip(Some("Settings".into()))
            .on_settings({
                let shell = shell.clone();
                move |_window: &mut gpui::Window, cx: &mut App| {
                    Self::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                }
            })
            .on_hide({
                let shell = shell.clone();
                move |_window, cx: &mut App| {
                    shell.update(cx, |shell, _| shell.request_hide());
                }
            })
            .when_some(
                self.rename
                    .as_ref()
                    .map(|edit| (edit.tab, edit.state.clone())),
                |bar, (tab, state)| bar.renaming(tab, state),
            );
        bar
    }

    /// The strip's rows, each wearing the content the tab rows source
    /// answered for its tab (tab-rows spec).
    fn laid_rows(
        &self,
        palette: &crate::band::ScriptPalette,
        fg: gpui::Hsla,
    ) -> Vec<tab_bar::RowVm> {
        let engine = self.style_engine.borrow();
        let mut rows = self.tabs.rows();
        for (row, record) in rows.iter_mut().zip(self.tabs.records()) {
            row.content = record
                .content
                .as_ref()
                .map(|content| Self::lay_tab_content(record.id.0, content, &engine, palette, fg));
        }
        rows
    }

    /// One tab's content as the strip lays it (tab-rows spec, R4,
    /// R10): each chip through the band's chip painter under the tab's
    /// address, each text row as a view's is laid, and the class and
    /// the wrap choice as the source gave them.
    fn lay_tab_content(
        tab: u32,
        content: &dropterm::core::tabs::TabContent,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        fg: gpui::Hsla,
    ) -> tab_bar::RowContent {
        use dropterm::core::slots::PanelItem;
        tab_bar::RowContent {
            class: content.class.clone(),
            wrap: content.wrap,
            items: content
                .rows
                .iter()
                .flatten()
                .filter_map(|item| match item {
                    PanelItem::Chip(chip) => Some(tab_bar::RowItem::Chip(chip_vm(
                        ChipSeat::Tab(tab),
                        chip,
                        engine,
                        palette,
                        fg,
                    ))),
                    PanelItem::Row(row) => {
                        Some(tab_bar::RowItem::Text(tab_text(row, engine, palette)))
                    }
                    // The parse refuses a field row inside a tab (TR9).
                    PanelItem::Field(_) => None,
                })
                .collect(),
        }
    }

    /// The hide button the strip is handed (close-button spec, R1 to
    /// R3, 2026-11-30): nothing while the key is off; otherwise the
    /// arrow by the terminal's edge and a tip naming the chord the
    /// keybind table holds for the hide action, the default or a
    /// rebound one. A cleared `hide` names no chord: the bare label.
    fn hide_button(&self) -> Option<tab_bar::HideButton> {
        self.config
            .hide_button_enabled
            .then(|| tab_bar::HideButton {
                icon: tab_bar::hide_button_icon(self.inputs.geometry.edge),
                tip: dropterm::core::keybinds::effective_binding(
                    "hide",
                    &self.config.custom_key_binds,
                )
                .map_or_else(
                    || "Hide DropTerm".to_owned(),
                    |chord| format!("Hide DropTerm ({chord})"),
                )
                .into(),
            })
    }

    /// The band, translated by the live slide: GPUI's animation
    /// element drives the frames (the chunk's ruling — GPUI's
    /// animation replaces the libcosmic draw-time translation), while
    /// the position is core's own slide model, one clock for pixels
    /// and wire alike — a re-targeted slide remounts the frame driver
    /// through the epoch-keyed animation id, the translation staying
    /// continuous off the machine's `started`.
    /// The drag edge's grab strip: the reference bar's `BAR_HEIGHT`
    /// (8 px) at the drawer's free edge — thin enough to read as a
    /// handle's footprint rather than chrome, tall enough to grab.
    /// The press arms the drag; the strip paints the band chrome it
    /// merges into (`strip`, the pair the bands and the tab strip
    /// ride) — an unpainted slot would show the desktop behind
    /// the drawer through the border as a free-edge gap, and the
    /// adjacent band's border hairline still draws the chrome seam.
    /// At rest it wears `DRAG_EDGE_CURSOR`, announcing what it
    /// resizes before it is pressed.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn drag_edge_strip(cx: &mut Context<Self>, strip: gpui::Hsla) -> gpui::AnyElement {
        let shell = cx.entity();
        gpui::div()
            .w_full()
            .flex_none()
            .h(gpui::px(DRAG_EDGE_PX))
            .bg(strip)
            .cursor(DRAG_EDGE_CURSOR)
            .on_mouse_down(gpui::MouseButton::Left, move |event, _window, cx| {
                queue_shell_actions(&shell, cx, |shell, actions| {
                    shell.drag_edge_press(event.position.y.as_f32(), actions);
                });
            })
            .into_any_element()
    }

    /// The drag capture (the 2026-11-16 grow-drag lesson): div
    /// move/up listeners are hover-gated inside their hitbox wrapper,
    /// and a grow drag leaves the surface on its first pixel — a 10%
    /// drawer could never receive a downward move. These raw window
    /// listeners (re-registered each paint by this canvas) ride the
    /// wayland implicit grab: every move and the release reach the
    /// pressed window wherever the pointer roams, hitboxes be damned
    /// — the reference bar's own capture shape. The same canvas holds
    /// the drag's pointer (`DRAG_HELD_CURSOR`, window-wide, on every
    /// frame the drag is armed): the reference bar's "an active drag
    /// grabs the cursor wherever it roams". The rail width drag
    /// (rail-resize spec) rides the same canvas: one capture shape,
    /// one routing — an armed rail drag takes the move first (its
    /// window width snapshotted at paint), the grab-bar path
    /// otherwise; whichever drag is armed takes the release.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn drag_capture(cx: &mut Context<Self>) -> gpui::AnyElement {
        let move_shell = cx.entity();
        let up_shell = move_shell.clone();
        gpui::canvas(
            move |_, _, _| (),
            move |_, (), window: &mut Window, cx: &mut App| {
                // A window-wide style can be asked for in paint alone,
                // so it is re-asked on every frame a drag stands —
                // the press, each move, and the release all notify the
                // shell through `queue_shell_actions`, so the armed
                // frames and the first one after them are painted.
                let rail_armed = move_shell.read(cx).rail_drag.is_some();
                if rail_armed {
                    window.set_window_cursor_style(RAIL_DRAG_CURSOR);
                } else if move_shell.read(cx).machine.drag.is_some() {
                    window.set_window_cursor_style(DRAG_HELD_CURSOR);
                }
                // The rail drag's bounds context (rail-resize spec):
                // snapshotted per paint, the listeners move it into
                // the shell, and a window resize repaints before the
                // next move reads it stale.
                let window_width = window.viewport_size().width.as_f32();
                window.on_mouse_event(
                    move |event: &gpui::MouseMoveEvent,
                          phase: gpui::DispatchPhase,
                          _window: &mut Window,
                          cx: &mut App| {
                        // Capture only: raw listeners fire on both
                        // phases, and one move must drive one decide.
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        // Gate before any update: no drag armed must
                        // not so much as notify (a redraw per mouse
                        // move would burn the frame budget).
                        let (machine_armed, rail_armed, ms) = {
                            let shell = move_shell.read(cx);
                            (
                                shell.machine.drag.is_some(),
                                shell.rail_drag.is_some(),
                                shell.boot.elapsed().as_millis(),
                            )
                        };
                        if !machine_armed && !rail_armed {
                            return;
                        }
                        // The rail drag routes first: one armed slot,
                        // and the shell's handlers ignore the other
                        // drag's kind (rail-resize spec).
                        if rail_armed {
                            queue_shell_actions(&move_shell, cx, |shell, _| {
                                shell.rail_drag_move_handler(
                                    event.position.x.as_f32(),
                                    event.pressed_button.is_some(),
                                    window_width,
                                );
                            });
                            return;
                        }
                        // Every move the window receives during an
                        // armed drag, with the client's own button
                        // state: the drag walks showed zero applies on
                        // grow-drags, and this line is the ground
                        // truth — present with y past the edge means
                        // the grab delivers and the decide is wrong;
                        // absent means the events never reach the app
                        // at all.
                        println!(
                            "dropterm: drag move event y={:.0} btn={:?} at +{ms}ms",
                            event.position.y.as_f32(),
                            event.pressed_button
                        );
                        queue_shell_actions(&move_shell, cx, |shell, actions| {
                            shell.drag_edge_move(
                                event.position.y.as_f32(),
                                event.pressed_button.is_some(),
                                actions,
                            );
                        });
                    },
                );
                window.on_mouse_event(
                    move |_event: &gpui::MouseUpEvent,
                          phase: gpui::DispatchPhase,
                          _window: &mut Window,
                          cx: &mut App| {
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        let (rail_armed, machine_armed) = {
                            let shell = up_shell.read(cx);
                            (shell.rail_drag.is_some(), shell.machine.drag.is_some())
                        };
                        if rail_armed {
                            queue_shell_actions(&up_shell, cx, |shell, _| {
                                shell.rail_drag_release();
                            });
                        } else if machine_armed {
                            queue_shell_actions(&up_shell, cx, |shell, actions| {
                                shell.drag_edge_release(actions);
                            });
                        }
                    },
                );
            },
        )
        .flex_none()
        .into_any_element()
    }

    /// The pane's slot in the column (gpui-tabs Task 1's content
    /// half): the flex-grown pane, wrapped for the terminal context
    /// menu (gpui-chrome, py-5 the profile folders) — the pane's
    /// default-mode right press bubbles to this wrap and opens
    /// core's rows through the Kit's popover path, the same route
    /// the per-tab menu rides, over the live profile list (the
    /// folders' own ruling: zero profiles keep the flat menu).
    fn pane_area(
        &mut self,
        pane: Entity<TerminalPane>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let shell = cx.entity();
        let pick: crate::context_menu::PickFn =
            std::rc::Rc::new(move |pick, window: &mut Window, cx: &mut App| {
                // The Settings row must not enter a shell update (the
                // drawer's build reads the shell — the gc2 finding):
                // it rides the same App-level toggle the gear uses,
                // before the update borrow begins.
                if pick == crate::context_menu::Pick::Item(crate::context_menu::Item::Settings) {
                    Self::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                    return;
                }
                shell.update(cx, |shell, cx| shell.context_menu_pick(pick, window, cx));
            });
        // The menu composes at the open (context-menu-rows): the Kit
        // asks once per open, in a defer after the press, and the
        // pointer's position is the click for both of its open paths
        // (a right press, a touch long press), so nothing stored can
        // go stale. The shell and the pane are held weakly: the closure
        // outlives the frame it was built in, and a pane already gone
        // gives an empty site.
        let menu_shell = cx.entity();
        let menu_pane = pane.downgrade();
        let menu_profiles = self.config.profiles.clone();
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(pane)
            .context_menu(move |menu, window, cx| {
                let site = menu_pane
                    .upgrade()
                    .map(|pane| pane.read(cx).menu_site(window.mouse_position()))
                    .unwrap_or_default();
                let (entries, more) = menu_shell.read_with(cx, |shell, _| {
                    // The pane shown is the active tab's, so the menu
                    // opens under that tab's scope.
                    let scope = shell.tab_scope(shell.tabs.active_id());
                    let (entries, _) = shell.menu_entries(&site, Some(&scope));
                    (entries, shell.more_state())
                });
                crate::context_menu::build_menu(
                    menu,
                    &entries,
                    &site,
                    &menu_profiles,
                    more,
                    &pick,
                    window,
                    cx,
                )
            })
            .into_any_element()
    }

    /// The slide offset's window-space sign — the draw site's half of
    /// the slide model's edge-space rule: the content exits through
    /// the surface's *anchored* screen edge. A top drawer drops down
    /// in from the top and retracts up into it; a bottom one rises up
    /// in from the bottom and sinks back into it. The bounce walk's
    /// root cause: these arms were crossed — each drawer played the
    /// mirror motion of its edge, rising in and sinking out through
    /// the free edge, which read as bouncing on the mid-screen line.
    fn slide_top_offset(edge: Edge, offset_px: f32) -> f32 {
        match edge {
            Edge::Top => -offset_px,
            Edge::Bottom => offset_px,
        }
    }

    /// What one paint of the rail's sections has in hand (panel-float
    /// spec): built once per paint of the rail and once per paint of
    /// the floating layer, so every section of either shares the
    /// resolves.
    fn section_paint<'a>(
        &'a self,
        engine: &'a dropterm::core::style_engine::StyleSet,
        cx: &'a Context<Self>,
    ) -> SectionPaint<'a> {
        // The rail's rules resolve through the standing palette (SE4):
        // the scheme words the declarations carry, one color source
        // with the band's. Unset values leave today's look.
        fn node(element: &str) -> dropterm::core::style_engine::StyleNode<'_> {
            dropterm::core::style_engine::StyleNode {
                element,
                classes: &[],
                id: None,
                inline: &[],
            }
        }
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        SectionPaint {
            engine,
            palette: crate::band::ScriptPalette::from_scheme(&colors),
            theme: cx.theme(),
            // Every field is the same `panel-input` node
            // (panel-controls), and every channel line the same
            // `output-line` node: each resolved once for them all.
            input_style: engine.resolve(&node("panel-input")),
            line_style: engine.resolve(&node("output-line")),
            flashing: self.flash_addresses(),
            shell: cx.entity(),
        }
    }

    /// Whether `seat`'s rail stands: each rail reads its own config
    /// gate (left-rail spec).
    fn rail_gate(&self, seat: PanelSeat) -> bool {
        match seat {
            PanelSeat::RightRail => self.config.panel_rail_enabled,
            PanelSeat::LeftRail => self.config.left_rail_enabled,
        }
    }

    /// One rail's order (left-rail spec): [`order_rail_sections`] over
    /// `views` and that rail's key, with the channels on the right
    /// rail alone: the left rail lays views and nothing else. The
    /// answer borrows `views` and `channels` and nothing else of the
    /// shell, so a caller may go on to mutate the shell while it lives.
    fn rail_order<'a>(
        &self,
        views: &'a [dropterm::core::lua_host::PanelViewRow],
        channels: &'a OutputChannels,
        seat: PanelSeat,
    ) -> RailOrder<'a> {
        let key = match seat {
            PanelSeat::RightRail => &self.config.panel_rail_sections,
            PanelSeat::LeftRail => &self.config.left_rail_sections,
        };
        match seat {
            PanelSeat::RightRail => order_rail_sections(views, channels.sections(), key.as_deref()),
            PanelSeat::LeftRail => order_rail_sections(views, std::iter::empty(), key.as_deref()),
        }
    }

    /// The rails' mount (panel-containers PC3, left-rail spec): both
    /// gates off passes the column through byte-identically (the
    /// composition pin's law); a gate on lays the column beside that
    /// rail at its remembered width, the left rail before the column
    /// and the right after it. The rails are shell chrome — the
    /// hairline the column already carries stays on the column. Each
    /// rail's sections lay in the order [`order_rail_sections`]
    /// resolves for it (rail-sections spec): this paints what it
    /// returns and builds no order of its own.
    fn rail_column(&self, column: impl gpui::IntoElement, cx: &Context<Self>) -> gpui::AnyElement {
        let left = self.config.left_rail_enabled;
        let right = self.config.panel_rail_enabled;
        if !left && !right {
            return column.into_any_element();
        }
        let mount = div().size_full().flex().flex_row();
        let mount = if left {
            match self.rail_element(PanelSeat::LeftRail, cx) {
                Some(rail) => mount.child(rail),
                None => mount,
            }
        } else {
            mount
        };
        let mount = mount.child(column.into_any_element());
        if !right {
            return mount.into_any_element();
        }
        match self.rail_element(PanelSeat::RightRail, cx) {
            Some(rail) => mount.child(rail).into_any_element(),
            None => mount.into_any_element(),
        }
    }

    /// One edge rail's scroll container (left-rail spec): the seat
    /// gives the edge (so the border side and the element id), the
    /// sections, and the scroll handle; the seat's own container gives
    /// the width. The border faces the column. `None` when the
    /// container is no edge rail, which no shell constructs.
    fn rail_element(&self, seat: PanelSeat, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let container = match seat {
            PanelSeat::RightRail => &self.rail,
            PanelSeat::LeftRail => &self.left_rail,
        };
        // The seat decides the edge; the container says it is a rail,
        // and how wide.
        let (_, width) = container.rail()?;
        let edge = RailEdge::of(seat);
        let engine = self.style_engine.borrow();
        let shared = self.section_paint(&engine, cx);
        let panel = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "panel",
            classes: &[],
            id: None,
            inline: &[],
        });
        let sections = self.panel_rail.sections_laid(&engine);
        let views = self.panel_rail.views_on(seat);
        let order = self.rail_order(&views, &self.output_channels, seat);
        let scroll = match seat {
            PanelSeat::RightRail => &self.reveal_scroll,
            PanelSeat::LeftRail => &self.left_reveal_scroll,
        };
        // One painter per tenant. The list decides which sections lay
        // and in what order (rail-sections spec); neither painter
        // sorts, and a section the list leaves out is never painted,
        // though its seat and its content stand. A member of a
        // floating Panel paints in its window and not here
        // ([`Shell::rail_sections`]).
        //
        // `flex_none()`: a rail lays at exactly its container's width
        // and the column takes the rest. Both shrink by default, which
        // laid a standing rail narrower than the width the docs
        // promise.
        let mut scroll = div()
            .id(edge.element_id())
            .track_scroll(scroll)
            .h_full()
            .overflow_y_scroll()
            .flex_1()
            // The flex item's automatic minimum is the content's
            // natural width (overflow-x is still visible here), which
            // let a long line stretch the scroller past the seat box -
            // the wrap test caught it. The width cap is the seat's.
            .min_w_0();
        scroll = if edge.is_left() {
            scroll.border_r_1()
        } else {
            scroll.border_l_1()
        };
        let scroll = scroll
            .border_color(shared.theme.border)
            .bg(shared
                .color(panel.background.as_ref())
                .unwrap_or(shared.theme.background))
            .text_color(
                shared
                    .color(panel.color.as_ref())
                    .unwrap_or(shared.theme.foreground),
            )
            .text_size(gpui::px(13.))
            .p(gpui::px(8.))
            .flex()
            .flex_col()
            .gap(gpui::px(8.))
            .children(
                self.rail_sections(&order)
                    .filter_map(|section| match section {
                        // A listed view that stands without content this round
                        // has no laid section, so it paints nothing.
                        RailSectionRef::View(id) => {
                            let section = sections.iter().find(|laid| laid.id == id)?;
                            Some(self.paint_panel_view(&shared, section).into_any_element())
                        }
                        RailSectionRef::Channel { plugin, name } => {
                            let section = self
                                .output_channels
                                .sections()
                                .find(|channel| channel.plugin == plugin && channel.name == name)?;
                            Some(Self::paint_output_section(&shared, section).into_any_element())
                        }
                    }),
            );
        // Both rails' selectors let a pin read their bounds, off the
        // same ids the scroll containers wear (rail-resize spec: the
        // right rail gained its own when the width became draggable).
        let scroll = scroll.debug_selector(|| edge.element_id().to_string());
        // The width strip (rail-resize spec): an 8 px hit zone on the
        // rail's inner edge, laid out of flow over the scroll
        // container — a child of the scroller would travel with the
        // content, and a vertical scroll would take the strip away.
        // At rest it wears `RAIL_DRAG_CURSOR`, announcing what it
        // resizes before it is pressed; the press arms the drag
        // anchored at the rail's standing width.
        let strip_shell = cx.entity();
        let strip = gpui::div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(gpui::px(DRAG_EDGE_PX))
            .cursor(RAIL_DRAG_CURSOR)
            .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                let window_width = window.viewport_size().width.as_f32();
                let pointer_x = event.position.x.as_f32();
                queue_shell_actions(&strip_shell, cx, |shell, _| {
                    shell.rail_drag_press(edge, pointer_x, window_width);
                });
            });
        let strip = if edge.is_left() {
            strip.right_0()
        } else {
            strip.left_0()
        };
        // The seat's box: the width and the strip ride it, the scroll
        // container fills it.
        drop(engine);
        Some(
            div()
                .h_full()
                .w(gpui::px(width))
                .flex_none()
                .relative()
                .flex()
                .flex_row()
                .child(scroll)
                .child(strip)
                .into_any_element(),
        )
    }

    /// One rail view's section (panel-float spec): the `rail_column`
    /// painter as a `Shell` method, so a floating Panel builds the
    /// same section. `shared` carries what the rail's paint had in
    /// hand: the engine, the standing palette, the color resolve, the
    /// theme, and the shell entity.
    #[expect(
        clippy::too_many_lines,
        reason = "one view's whole section: its node's resolve, the rows, the fields, the chips, each with its own painter"
    )]
    fn paint_panel_view(
        &self,
        shared: &SectionPaint<'_>,
        section: &PanelSectionVm,
    ) -> gpui::Stateful<gpui::Div> {
        let engine = shared.engine;
        let palette = &shared.palette;
        let paint = |value: Option<&dropterm::core::slots::SlotColor>| shared.color(value);
        let theme = shared.theme;
        let input_style = &shared.input_style;
        let shell = &shared.shell;
        // The section is one `panel-view` node: its id the
        // view's registration id, its resolved values on the
        // section container.
        let view = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "panel-view",
            classes: &[],
            id: Some(&section.id),
            inline: &[],
        });
        let title = self.panel_section_title(section, theme, shell);
        let view_id = section.id.clone();
        let paint_row = |row: &LaidRow| {
            // The row resolves its own `row` node (SE4):
            // the class hooks, the numeric id's string
            // form, the inline declarations — the runs
            // paint through the band's composer.
            let classes: Vec<&str> = row
                .class
                .as_deref()
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            let id_string = row.id.map(|id| id.to_string());
            let style = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "row",
                classes: &classes,
                id: id_string.as_deref(),
                inline: &row.style,
            });
            let runs = crate::band::paint_script_segment(&row.runs, palette);
            // The row is the press target (panel-slot
            // PS3): the hand gets the pointer and the
            // hover, the press routes the slot-event
            // through the shell's one emit.
            let shell = shell.clone();
            let view_id = view_id.clone();
            let press_id = row.press_id.clone();
            let mut div = gpui::div()
                .id(gpui::ElementId::Name(
                    format!("panel-row-{view_id}-{press_id}").into(),
                ))
                .cursor_pointer()
                .hover(|style| style.bg(theme.secondary))
                .on_click(move |_: &gpui::ClickEvent, _window, cx| {
                    shell.update(cx, |shell, _cx| {
                        shell.panel_row_pressed(&view_id, &press_id);
                    });
                });
            if let Some(background) = paint(style.background.as_ref()) {
                div = div.bg(background);
            }
            if let Some(color) = paint(style.color.as_ref()) {
                div = div.text_color(color);
            }
            div.children(runs.iter().map(|run| {
                let mut child = gpui::div().child(run.text.clone()).text_color(run.color);
                if let Some(background) = run.background {
                    child = child.bg(background);
                }
                if let Some(weight) = run.weight {
                    child = child.font_weight(match weight {
                        dropterm::core::style_engine::FontWeight::Bold => gpui::FontWeight::BOLD,
                        dropterm::core::style_engine::FontWeight::Normal => {
                            gpui::FontWeight::NORMAL
                        }
                    });
                }
                if run.slant == Some(dropterm::core::style_engine::FontSlant::Italic) {
                    child = child.italic();
                }
                match run.decoration {
                    Some(dropterm::core::style_engine::TextDecoration::Underline) => {
                        child = child.underline();
                    }
                    Some(dropterm::core::style_engine::TextDecoration::LineThrough) => {
                        child = child.line_through();
                    }
                    Some(dropterm::core::style_engine::TextDecoration::None) => {
                        child = child.text_decoration_none();
                    }
                    None => {}
                }
                child
            }))
        };
        // In a rail view a chip is a text row with no press target
        // and no tip: the chip's own painting, its press and its
        // tip belong to a band.
        let paint_chip = |chip: &dropterm::core::slots::PanelChip| {
            let name = format!("panel-chip-{view_id}-{}", chip.chip);
            let text = match (&chip.text, &chip.spans) {
                (Some(text), _) => text.clone(),
                (None, spans) => spans
                    .iter()
                    .flatten()
                    .map(|span| span.text.as_str())
                    .collect(),
            };
            gpui::div().debug_selector(move || name).child(text)
        };
        // A field is one `panel-input` node (panel-controls):
        // the Kit's input in a frame of its own, under the
        // field's selector, with no press target since a field
        // is no button. A resolved `color` rides the frame the
        // `dialog-input` way: the typed text inherits it, and
        // the background stays the Kit field's own.
        let paint_field = |field: &dropterm::core::slots::PanelField| {
            let name = format!("panel-input-{view_id}-{}", field.field);
            let mut frame = gpui::div().debug_selector(move || name).w_full();
            if let Some(color) = paint(input_style.color.as_ref()) {
                frame = frame.text_color(color);
            }
            let key = FieldKey {
                view: view_id.clone(),
                field: field.field.clone(),
            };
            // The field's key context (panel-controls spec):
            // its frame claims Tab, Shift-Tab, and Escape deeper
            // than every ancestor, and handles each here
            // without propagating, so the Kit Root's traversal
            // never sees the key (`bind_panel_input_keys`).
            frame = frame
                .key_context("panel-input")
                .on_action({
                    let shell = shell.clone();
                    let key = key.clone();
                    move |_: &PanelFieldTab, window, cx| {
                        shell.update(cx, |shell, cx| {
                            shell.move_panel_field_focus(&key, false, window, cx);
                        });
                    }
                })
                .on_action({
                    let shell = shell.clone();
                    let key = key.clone();
                    move |_: &PanelFieldBackTab, window, cx| {
                        shell.update(cx, |shell, cx| {
                            shell.move_panel_field_focus(&key, true, window, cx);
                        });
                    }
                })
                .on_action({
                    let shell = shell.clone();
                    move |_: &LeavePanelField, window, cx| {
                        shell.update(cx, |shell, cx| shell.release_field_keyboard(window, cx));
                    }
                });
            match self.panel_inputs.get(&key) {
                Some(input) => {
                    let state = input.state.clone();
                    frame
                        // A click anywhere in the frame gives the
                        // field the keyboard. The Kit's frame
                        // tracks a focus handle of its own, so a
                        // press on its padding would focus that
                        // one: the field would look focused and
                        // take no text, since the state registers
                        // text input only under its own handle.
                        // This frame is the field's outermost
                        // element, so its listener runs after the
                        // toolkit's own focus rule.
                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                            state.read(cx).focus_handle(cx).focus(window, cx);
                        })
                        .child(Input::new(&input.state).w_full())
                        .into_any_element()
                }
                // The pass at the render's head builds every
                // input before the paint; a caller that paints
                // without it still gets the bare frame.
                None => frame.into_any_element(),
            }
        };
        let rows =
            gpui::div()
                .flex()
                .flex_col()
                .gap(gpui::px(2.))
                .children(section.rows.iter().map(|item| match item {
                    LaidItem::Row(row) => paint_row(row).into_any_element(),
                    LaidItem::Field(field) => paint_field(field),
                    LaidItem::Chip(chip) => paint_chip(chip).into_any_element(),
                }));
        let section_id = section.id.clone();
        let hover_shell = shell.clone();
        let hover_view = section.id.clone();
        let mut section_div = gpui::div()
            .id(gpui::ElementId::Name(
                format!("panel-section-{section_id}").into(),
            ))
            .debug_selector(move || format!("panel-view-{section_id}"))
            .flex()
            .flex_col()
            .gap(gpui::px(4.))
            .on_hover(move |hovered: &bool, _window, cx| {
                hover_shell.update(cx, |shell, cx| {
                    shell.note_section_hover(hovered.then_some(hover_view.clone()), cx);
                });
            })
            .child(title)
            .child(rows);
        if let Some(background) = paint(view.background.as_ref()) {
            section_div = section_div.bg(background);
        }
        if let Some(color) = paint(view.color.as_ref()) {
            section_div = section_div.text_color(color);
        }
        if shared.flashing.iter().any(|address| address == &section.id) {
            section_div = section_div.shadow(vec![reveal_ring(theme)]);
        }
        section_div
    }

    /// One output channel's section (panel-float spec): the
    /// `rail_column` painter as a `Shell` function, the view painter's
    /// sibling, so a floating Panel builds the same section. An
    /// associated function: nothing of the shell's is read here.
    fn paint_output_section(shared: &SectionPaint<'_>, section: OutputSection<'_>) -> gpui::Div {
        let engine = shared.engine;
        let paint = |value: Option<&dropterm::core::slots::SlotColor>| shared.color(value);
        let theme = shared.theme;
        let line_style = &shared.line_style;
        // The section is one `output-channel` node: its id the
        // channel's name, its resolved values on the container.
        let node = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "output-channel",
            classes: &[],
            id: Some(section.name),
            inline: &[],
        });
        let title = gpui::div()
            .text_size(gpui::px(11.))
            .text_color(theme.muted_foreground)
            .child(section.name.to_owned());
        let rows = gpui::div().flex().flex_col().gap(gpui::px(2.)).children(
            section.lines.iter().enumerate().map(|(index, line)| {
                // Each line is one `output-line` row of plain
                // wrapping text.
                let name = section.name;
                let mut row = gpui::div()
                    .debug_selector(move || format!("output-line-{name}-{index}"))
                    .child(line.clone());
                if let Some(background) = paint(line_style.background.as_ref()) {
                    row = row.bg(background);
                }
                if let Some(color) = paint(line_style.color.as_ref()) {
                    row = row.text_color(color);
                }
                row
            }),
        );
        let section_name = section.name;
        let mut section_div = gpui::div()
            .debug_selector(move || format!("output-channel-{section_name}"))
            .flex()
            .flex_col()
            .gap(gpui::px(4.))
            .child(title)
            .child(rows);
        if let Some(background) = paint(node.background.as_ref()) {
            section_div = section_div.bg(background);
        }
        if let Some(color) = paint(node.color.as_ref()) {
            section_div = section_div.text_color(color);
        }
        let address = RailSectionRef::Channel {
            plugin: section.plugin,
            name: section.name,
        }
        .address();
        if shared.flashing.iter().any(|flashing| flashing == &address) {
            section_div = section_div.shadow(vec![reveal_ring(theme)]);
        }
        section_div
    }

    /// The column's children, top to bottom (panel-bands decision 4):
    /// the top rows above the pane and the bottom rows under it, each
    /// row taking its own band's element and the strip row the
    /// strip's. Every row's band stands among `bands`: both read one
    /// stand rule.
    fn column_children(
        rows: &crate::panels::ColumnRows,
        pane: gpui::AnyElement,
        mut bands: Vec<(String, gpui::AnyElement)>,
    ) -> Vec<gpui::AnyElement> {
        let mut children = Vec::with_capacity(rows.top.len() + rows.bottom.len() + 1);
        for row in &rows.top {
            children.push(Self::take_band(&mut bands, row));
        }
        children.push(pane);
        for row in &rows.bottom {
            children.push(Self::take_band(&mut bands, row));
        }
        children
    }

    /// The element of the band one column `row` names, taken out of
    /// the standing `bands`: a row's element is laid once.
    fn take_band(
        bands: &mut Vec<(String, gpui::AnyElement)>,
        row: &crate::panels::ColumnRow,
    ) -> gpui::AnyElement {
        let id = match row {
            crate::panels::ColumnRow::Strip => dropterm::core::plugins_manifest::SHELL_BAND_ID,
            crate::panels::ColumnRow::Band(id) => id.as_str(),
        };
        let at = bands
            .iter()
            .position(|(band, _)| band == id)
            .unwrap_or_else(|| {
                panic!("the band `{id}` stands in the column but no element was built for it")
            });
        bands.swap_remove(at).1
    }

    fn band_column(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        // The drawer's content is the column: the active pane, the
        // strip band beside it, and the other bands beyond (panel-
        // bands decision 4) — and the same slide translation carries
        // the whole column.
        let pane_background = resolve_theme(&self.config, &self.user_schemes).colors
            [alacritty_terminal::vte::ansi::NamedColor::Background];
        let (strip, _) = tab_bar::strip_pair(pane_background);
        let Some(pane) = self.active_pane() else {
            return div().size_full().into_any_element();
        };
        let pane_area = self.pane_area(pane, cx);
        // The column's rows are read from the band state before the
        // bands' elements are built: a row names what stands, and
        // takes the element built for it. This drawer has no grab bar
        // element (the layer surface's edges are its own), so the
        // bands take the slot beside the pane directly.
        let rows = crate::panels::column_rows(&self.standing(self.inputs.geometry.edge));
        let bands = self.standing_bands(pane_background, cx);
        let mut children = Self::column_children(&rows, pane_area, bands);
        // The drag edge (the grab bar's port, sr-2's funnel fed real
        // input): a thin grab strip at the drawer's free edge, the
        // press arming the machine's drag; the live move and release
        // ride the column itself so the drag tracks the pointer
        // wherever it roams — the reference bar's own capture shape.
        // Windows's arm is windows-surface's (W19, landed): the
        // drop-down carries the drag edge, Phase A's applies riding
        // the Mac rule (one swap per drag) until task 8's in-place
        // rule.
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            let drag_edge = Self::drag_edge_strip(cx, strip);
            if self.inputs.geometry.edge == Edge::Bottom {
                children.insert(0, drag_edge);
            } else {
                children.push(drag_edge);
            }
            // The drag capture (the 2026-11-16 grow-drag lesson): div
            // move/up listeners are hover-gated inside their hitbox
            children.push(Self::drag_capture(cx));
        }
        // The drawer's own frame (the slide's canvas rule, fifth
        // walk): the Kit's WindowBorder painted a 1 px frame at the
        // window bounds — static while the band slides — so the
        // drawer carries its frame itself, as an overlay pinned to
        // the column. Absolute and zero-layout on purpose: the pane's
        // cell metrics stay byte-identical to the frameless column,
        // and the same border color the Kit's frame rode
        // (`window_border` fell back to `border`). The column is what
        // translates, so the frame rides the slide in both paths.
        let column = div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .children(children)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    .border_color(cx.theme().border),
            );
        // The rails' mount (panel-containers PC3, left-rail spec): both
        // gates off is this exact element; a gate on wraps the column
        // beside that rail at the rail's remembered width.
        let column = self.rail_column(column, cx);
        column.into_any_element()
    }

    /// The slide over whatever the column became (settings-popup spec,
    /// R7): applied after the popup layer, so the translation carries
    /// the terminal and its popup as one, the same slide moving both.
    fn slide(&self, element: impl IntoElement) -> gpui::AnyElement {
        let Some(playing) = self.machine.slide else {
            return element.into_any_element();
        };
        let (active, started) = (playing.active, playing.started);
        // The animation id keys on the slide's epoch: GPUI's animation
        // element is oneshot — its element state flips `done` at mount
        // + duration and stops scheduling frames — so a re-targeted
        // slide riding the constant id would step at the pump tick once
        // the window-recreate mask is gone. The epoch-keyed id remounts
        // the driver fresh on every start and reversal
        // (slide-animation-smoothness, finding 5).
        let slide_id = gpui::ElementId::NamedInteger("slide".into(), playing.epoch);
        let edge = self.inputs.geometry.edge;
        // The slide walk's frame log (DROPTERM_SLIDE_DEBUG): one line
        // per animator invocation — the boot clock stamps the frame
        // interval, GPUI's element progress and the machine's elapsed
        // ride side by side so a clock divergence shows, and the offset
        // exposes any non-monotone pose. The bounce walk reads this.
        let (epoch, direction, boot) = (playing.epoch, playing.active.direction, self.boot);
        div()
            .size_full()
            .child(
                div()
                    .absolute()
                    .size_full()
                    .with_animation(
                        slide_id,
                        Animation::new(std::time::Duration::from_millis(SLIDE_DURATION_MS)),
                        move |band, progress| {
                            #[expect(
                                clippy::cast_possible_truncation,
                                reason = "elapsed ms of one slide; u64 range is exhausted after 58M years"
                            )]
                            let ms = started.elapsed().as_millis() as u64;
                            let offset = slide::offset(&active, ms);
                            if std::env::var_os("DROPTERM_SLIDE_DEBUG").is_some() {
                                println!(
                                    "dropterm: slide e{epoch} {} +{}ms el={progress:.2} m={ms}ms off={offset:.1}",
                                    match direction {
                                        slide::Direction::In => "show",
                                        slide::Direction::Out => "hide",
                                    },
                                    boot.elapsed().as_millis(),
                                );
                            }
                            band.top(px(Self::slide_top_offset(edge, offset)))
                        },
                    )
                    .child(element.into_any_element()),
            )
            .into_any_element()
    }
}

impl gpui::Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A preview whose drag ended without a drop — a release off the
        // strip, a surface that lost the gesture — retires before this
        // frame's tree is built, so the rows paint back where they
        // stood (tab-drag-preview).
        self.settle_tab_drag(cx);
        self.ensure_settings_view(window, cx);
        self.read_the_width_into_settings_nav(window, cx);
        self.mount_pending_dialog(window, cx);
        // The rail's fields follow the content before any paint reads
        // them: a field this frame's answer gained is built here.
        self.mount_panel_fields(window, cx);
        self.frames += 1;
        let b = window.bounds();
        if self.last_bounds.as_ref() != Some(&b) {
            println!(
                "dropterm: frame {} mapped origin=({},{}) size={:.0}x{:.0} at +{}ms",
                self.frames,
                b.origin.x.as_f32(),
                b.origin.y.as_f32(),
                b.size.width.as_f32(),
                b.size.height.as_f32(),
                self.boot.elapsed().as_millis()
            );
            self.last_bounds = Some(b);
        }
        if self.frames == 1 {
            println!(
                "dropterm: OPEN->FIRST_FRAME {}ms (slide budget 150ms)",
                self.show_open.elapsed().as_millis()
            );
            // The slide clock re-bases at the show window's first
            // render: the arm instant (the measured path's probe
            // configure) precedes this window's first frame, and a
            // pose evaluated from arm time skips the animation's head
            // — the first presented frame lands mid-slide, reading as
            // a jump. One re-base per show: `frames` resets at every
            // open, and a slide rides only the window it was armed
            // for.
            if let Some(playing) = self.machine.slide.as_mut() {
                playing.started = Instant::now();
            }
        }
        let active = window.is_window_active();
        self.note_activation(active);
        // The modal's focus repair: a resolved or vanished
        // confirmation leaves its handle dangling (an armed modal
        // dismissed without a keyboard-carrying path — its tab exited
        // underneath it), and the keyboard must return to the active
        // pane. The pane's own render-time claim defers to any holder
        // (the cooperative rule), so the repair runs here — the same
        // class of render-time focus work the pane itself does.
        if self.pending_close.is_none()
            && self.modal_focus.is_focused(window)
            && let Some(pane) = self.active_pane()
        {
            pane.read(cx).focus_handle().focus(window, cx);
        }
        // The tab swap's repair: the outgoing pane's handle outlives
        // its rendered element (the window's focus id stays on an
        // unmounted element — nothing blurs it), and every pane's
        // claim defers to the holder (the cooperative rule above), so
        // the incoming pane never grabs — the new tab's caret paints
        // while the keys go nowhere (the Ctrl+Shift+T walk's focus
        // loss; the same dangle rides every render swap: a tab
        // switch, a move). A pane holder that isn't the active pane
        // is exactly that leftover — every shell-owned claimant (the
        // modal, the drawer, the rename input, the band menu) holds
        // its own handle, never a pane's — so the active pane takes
        // the keyboard back, the modal repair's own shape.
        if let Some(focused) = window.focused(cx)
            && let Some(pane) = self.active_pane()
            && pane.read(cx).focus_handle() != focused
            && self
                .panes
                .values()
                .any(|holder| holder.read(cx).focus_handle() == focused)
        {
            pane.read(cx).focus_handle().focus(window, cx);
        }
        // Keyboard rule 2 (settings-popup spec): a showing popup keeps
        // the keyboard, claimed in the shell's own render.
        self.keep_the_keyboard_on_the_top_popup(window, cx);
        // The windowless arm's completion (py-5): a remote close
        // armed the modal with no window on the stack to focus it on;
        // the first paint that carries it takes the keyboard, exactly
        // the front door's arm.
        if self.pending_close.is_some() && !self.modal_focus.is_focused(window) {
            self.modal_focus.focus(window, cx);
        }
        // The departed handles' repairs, the render's remaining focus
        // work: one rule for where their keyboard goes.
        self.repair_departed_handles(window, cx);
        let pending = self.pending_close;
        // The column, the popup layer over it, the wizard's layer over
        // that, then the slide (settings-popup spec, R7;
        // onboarding-popup spec, R7): each layer wraps the one before
        // the slide applies, so show and hide carry the terminal,
        // its Settings, and its wizard as one.
        let column = self.band_column(cx);
        let mut band = self.popup_layer(column);
        #[cfg(target_os = "linux")]
        {
            band = self.wizard_layer(band);
        }
        band = self.about_layer(band);
        band = self.slide(band);
        if !self.floating.is_empty() {
            band = self.floating_overlay(band, cx);
        }
        if self.dialog.is_some() {
            band = self.dialog_overlay(band);
        }
        if self.palette.is_some() {
            band = self.palette_overlay(band);
        } else if self.images_panel.is_open() {
            band = self.images_overlay(band, cx);
        }
        let Some(pending) = pending else {
            return band;
        };
        self.close_confirm_modal(pending, band, cx)
            .into_any_element()
    }
}

impl Shell {
    /// Composes the open Settings over the band (settings-popup spec,
    /// R1, R7): the band beneath, the popup above it whole, a sibling
    /// of the terminal's column and never inside the pane's div, so no
    /// key bubbles into the pane. The render applies it before the
    /// slide, and the terminal's own overlays mount over the slid
    /// result, as they always did.
    fn popup_layer(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(view) = self.settings_view.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(view.clone())
            .into_any_element()
    }

    /// Composes the standing wizard over the band and the Settings
    /// layer (onboarding-popup spec, R1, R5): the band beneath,
    /// Settings over it, the wizard above both whole, a sibling of
    /// the terminal's column and never inside the pane's div, so no
    /// key bubbles into the pane or into Settings. The render applies
    /// it before the slide, like the Settings layer.
    #[cfg(target_os = "linux")]
    fn wizard_layer(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(wizard) = self.wizard.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(wizard.view.clone())
            .into_any_element()
    }

    /// Composes the About card over the band and every popup beneath
    /// it (about-popup spec, R1, R5): the seat's second card — the
    /// band beneath, Settings and the wizard above that, the card
    /// above them whole, a sibling of the terminal's column and never
    /// inside the pane's div. The render applies it before the slide,
    /// like the layers beneath it.
    fn about_layer(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(about) = self.about.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(about.clone())
            .into_any_element()
    }

    /// Composes the open palette over the band — the close-confirm's
    /// own shape: the band beneath, the palette entity above it
    /// whole (its render is the full-surface scrim, the press-away,
    /// and the top-centered panel; its occlusion keeps the panel's
    /// presses off the scrim). The palette is in-window chrome, so
    /// this composes identically in layer-shell and plain-window
    /// modes.
    fn palette_overlay(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(palette) = self.palette.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(palette.clone())
            .into_any_element()
    }

    /// Composes the open dialog over the band (dialog-slot): the
    /// palette's own shape — the band beneath, the dialog entity
    /// above it whole (its render is the full-surface scrim and the
    /// top-centered panel; its occlusion keeps the panel's presses
    /// off the scrim). In-window chrome, identical in layer-shell
    /// and plain-window modes.
    /// Float the Panel `id` (panel-float): the one transition every
    /// door rides, the pop-out icon here and the palette row to come.
    /// A floating Panel comes to the front. Nothing else moves: the
    /// rail's state keeps every member's content and its ask.
    fn pop_out(&mut self, id: &str, cx: &mut Context<Self>) {
        self.floating.float(id);
        cx.notify();
    }

    /// Float the Panel `id` with a plugin's suggestion for its first
    /// open (panel-verbs decision 8): a Panel that does not float
    /// takes the suggestion first, and an applied one goes to the
    /// state file through the one write path; a floating Panel skips
    /// it and comes to the front, as [`Self::pop_out`] brings it. A
    /// window the user is looking at never moves under a call.
    fn pop_out_at(
        &mut self,
        id: &str,
        bounds: Option<dropterm::core::lua_host::PanelSuggestion>,
        cx: &mut Context<Self>,
    ) {
        let opened = bounds
            .filter(|_| !self.floating.floats(id))
            .and_then(|bounds| self.floating.suggest(id, bounds.into()).then_some(bounds));
        if let Some(bounds) = opened {
            println!(
                "dropterm: panels: panel '{id}' placed by a suggestion at +{}ms ({}, {}, {} by {})",
                self.boot.elapsed().as_millis(),
                bounds.x,
                bounds.y,
                bounds.w,
                bounds.h
            );
            self.bands_changed(Duration::ZERO);
        }
        self.pop_out(id, cx);
    }

    /// Dock the Panel `id` (ruling 16): it leaves the floating list
    /// and keeps its session's bounds. The rail lays its members again
    /// where the list puts them.
    fn dock_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.floating.dock(id);
        cx.notify();
    }

    /// The drop-down's size the floating windows are placed, dragged,
    /// and resized against: what `Shell::render` stamps before its
    /// tail composes, with the images panel's standing fallback.
    fn float_window(&self) -> PanelSize {
        self.last_bounds
            .map_or(PanelSize { w: 1280., h: 720. }, |bounds| PanelSize {
                w: bounds.size.width.as_f32(),
                h: bounds.size.height.as_f32(),
            })
    }

    /// Perform one floating-window verb (panel-float): the shell owns
    /// every transition. A pointer move gates on a drag being armed
    /// before any update, so a move over the drop-down with no drag
    /// costs nothing.
    fn float_verb_fired(&mut self, verb: crate::panel_float::FloatVerb, cx: &mut Context<Self>) {
        use crate::panel_float::FloatVerb;
        let at = |point: gpui::Point<gpui::Pixels>| (point.x.as_f32(), point.y.as_f32());
        match verb {
            FloatVerb::PopOut(id) => self.pop_out(&id, cx),
            FloatVerb::Dock(id) => self.dock_panel(&id, cx),
            FloatVerb::HeaderPress { id, pointer } => {
                self.floating.press(&id, at(pointer));
            }
            FloatVerb::Resize { id, start, pointer } => {
                if self
                    .floating
                    .resize(&id, start, at(pointer), self.float_window())
                {
                    self.resizing = Some(id);
                    cx.notify();
                }
            }
            FloatVerb::PointerMove(pointer) => {
                if self.floating.drag().is_none() {
                    return;
                }
                if self.floating.move_to(at(pointer), self.float_window()) {
                    cx.notify();
                }
            }
            FloatVerb::PointerRelease => self.float_release(cx),
            FloatVerb::PointerPress(pointer) => self.float_raise(at(pointer), cx),
        }
    }

    /// A release ends the drag under way, a header's or a handle's,
    /// and stores what moved: the entry goes to the state file through
    /// the one write path, due at once (decision 13). The file is
    /// written when a drag or a resize is released, never on a tick.
    fn float_release(&mut self, cx: &mut Context<Self>) {
        let stored = self.floating.release().or_else(|| {
            self.resizing
                .take()
                .and_then(|id| self.floating.settle(&id))
        });
        let Some((id, _)) = stored else {
            return;
        };
        println!(
            "dropterm: panels: panel '{id}' moved at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.bands_changed(Duration::ZERO);
        cx.notify();
    }

    /// A press brings the front-most window whose bounds hold the
    /// pointer to the front (the hand-rolled raise, with its reason on
    /// [`crate::panel_float::capture`]); the press still reaches what
    /// lies under the pointer.
    fn float_raise(&mut self, pointer: (f32, f32), cx: &mut Context<Self>) {
        if self.floating.floating().len() < 2 {
            return;
        }
        let window = self.float_window();
        let holds = |bounds: PanelBounds| {
            pointer.0 >= bounds.x
                && pointer.0 < bounds.x + bounds.w
                && pointer.1 >= bounds.y
                && pointer.1 < bounds.y + bounds.h
        };
        let hit = self
            .floating
            .floating()
            .iter()
            .rev()
            .find(|id| self.floating.live(id, window).is_some_and(holds))
            .cloned();
        if let Some(id) = hit
            && self.floating.raise(&id)
        {
            cx.notify();
        }
    }

    /// The floating windows' one verb callback (panel-float), the
    /// images panel's shape: every door rides it.
    fn float_verb(shell: &Entity<Shell>) -> crate::panel_float::FloatVerbFn {
        let shell = shell.clone();
        Rc::new(move |verb, _window, cx| {
            shell.update(cx, |shell, cx| shell.float_verb_fired(verb, cx));
        })
    }

    /// The pointer entered or left the rail section `hovered`
    /// (panel-float): the pop-out icon's rule. One notify, on a change,
    /// so a hover never asks for frames without end.
    fn note_section_hover(&mut self, hovered: Option<String>, cx: &mut Context<Self>) {
        if self.section_hovered != hovered {
            self.section_hovered = hovered;
            cx.notify();
        }
    }

    /// A view section's title row (panel-float): the title, and, in
    /// the rail alone, the pop-out icon while the pointer is over the
    /// section. The icon is absolute at the row's right end, so it
    /// takes no space and no section's bounds move (the spec's open
    /// question 10). A view that belongs to no Panel carries no icon,
    /// and a floating member's section has the window's dock button
    /// instead (decision 9).
    fn panel_section_title(
        &self,
        section: &PanelSectionVm,
        theme: &gpui_component::Theme,
        shell: &Entity<Shell>,
    ) -> gpui::AnyElement {
        let title = gpui::div()
            .text_size(gpui::px(11.))
            .text_color(theme.muted_foreground)
            .child(section.title.clone());
        let Some(panel) = self
            .panel_of_view(&section.id)
            .filter(|panel| !self.floating.floats(panel))
        else {
            return title.into_any_element();
        };
        if self.section_hovered.as_deref() != Some(section.id.as_str()) {
            return title.into_any_element();
        }
        let verb = Self::float_verb(shell);
        gpui::div()
            .relative()
            .child(title)
            .child(
                gpui::div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .child(crate::panel_float::pop_out_icon(&section.id, panel, &verb)),
            )
            .into_any_element()
    }

    /// The Panel the view `view` is a member of, when it is one.
    fn panel_of_view(&self, view: &str) -> Option<&str> {
        self.panels
            .rows()
            .iter()
            .find(|row| row.has_view(view))
            .map(|row| row.id.as_str())
    }

    /// Whether `section` is a member of a floating Panel (decision 8):
    /// such a section paints in its window and nowhere in the rail.
    fn section_floats(&self, section: &RailSectionRef<'_>) -> bool {
        self.floating
            .floating()
            .iter()
            .filter_map(|id| self.panels.row(id))
            .any(|panel| panel.members.iter().any(|member| member.names(section)))
    }

    /// The sections the rail lays: the resolver's order minus every
    /// member of a floating Panel. The list, the hidden set, and the
    /// two gap lines are computed before this step, so nothing in
    /// `rail-sections` changes when a Panel floats or docks (default
    /// 11).
    fn rail_sections<'a>(
        &'a self,
        order: &'a RailOrder<'a>,
    ) -> impl Iterator<Item = RailSectionRef<'a>> + 'a {
        order
            .sections
            .iter()
            .copied()
            .filter(move |section| !self.section_floats(section))
    }

    /// Summon the Panel `id`, from its row or from its chord
    /// (panel-float): [`resolve_summon`] decides before anything
    /// moves, and nothing is written to the user's config. A Panel
    /// that does not stand costs one line and moves nothing; the
    /// answer is that line.
    fn summon_panel(&mut self, id: &str, cx: &mut Context<Self>) -> Option<String> {
        let Some(panel) = self.panels.row(id) else {
            return Some(format!("dropterm: panels: no panel '{id}' stands"));
        };
        // A declared Panel with no member wakes its declarers first
        // (decision 7): the summon parks, and the views report that
        // follows the wake performs it. A Panel with members summons
        // at once and sends nothing.
        let declared_memberless = panel.declared && panel.members.is_empty();
        let decision = self.summon_decision(panel);
        if self.wake_declarers(id, declared_memberless, Parked::Declared(None)) {
            return None;
        }
        self.perform_summon(id, decision, None, cx);
        None
    }

    /// The wake gate of a summon and of a `dropterm.panels` call on a
    /// declared, memberless Panel (panel-float decision 7): its
    /// declarers wake, the summon parks with its kind, and the views
    /// report that follows the wake performs it. `declared_memberless`
    /// is the row's fact, taken by value because the gate borrows the
    /// shell mutably. Answers whether the summon parked; a Panel with
    /// members, or one no manifest declares, parks nothing here.
    fn wake_declarers(&mut self, id: &str, declared_memberless: bool, parked: Parked) -> bool {
        if !declared_memberless {
            return false;
        }
        println!(
            "dropterm: panels: summoning panel '{id}' at +{}ms: waking its declarers",
            self.boot.elapsed().as_millis()
        );
        self.lua_host
            .send(dropterm::core::lua_host::HostCommand::WakePanel { id: id.to_owned() });
        self.pending_summons.insert(id.to_owned(), parked);
        true
    }

    /// One `dropterm.panels` call (panel-verbs spec), applied through
    /// the path the user's own controls take: `open` is the row's
    /// summon on a docked Panel and a raise on a floating one, since a
    /// call named open never hides (decision 2); `float` is the
    /// pop-out icon's move, whatever the declared act; `dock` is the
    /// dock button's. The call's suggestion rides the two roads that
    /// may open a window ([`Self::pop_out_at`]); the flash and the
    /// raise drop it. A Panel gone since the mirror's last push costs
    /// one line and moves nothing.
    fn apply_panel_verb(
        &mut self,
        call: dropterm::core::lua_host::PanelCall,
        id: &str,
        bounds: Option<dropterm::core::lua_host::PanelSuggestion>,
        cx: &mut Context<Self>,
    ) {
        use dropterm::core::lua_host::PanelCall;
        let Some(panel) = self.panels.row(id) else {
            println!(
                "dropterm: panels: {} dropped: no panel '{id}' stands",
                call.name()
            );
            return;
        };
        let declared_memberless = panel.declared && panel.members.is_empty();
        match call {
            PanelCall::Open => {
                let decision = self.summon_decision(panel);
                if self.wake_declarers(id, declared_memberless, Parked::Declared(bounds)) {
                    return;
                }
                match decision {
                    Summon::Dock(_) => self.raise_panel(id, cx),
                    Summon::Float(_) => self.pop_out_at(id, bounds, cx),
                    Summon::Flash(_) => self.reveal_panel(id, cx),
                }
            }
            PanelCall::Float => {
                if !self.wake_declarers(id, declared_memberless, Parked::Float(bounds)) {
                    self.pop_out_at(id, bounds, cx);
                }
            }
            PanelCall::Dock => self.dock_panel(id, cx),
        }
    }

    /// Bring the floating Panel `id` to the front (panel-verbs decision
    /// 2): what `open` does on a floating Panel, where the row's
    /// summon docks it. One notify, on a change.
    fn raise_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.floating.raise(id) {
            cx.notify();
        }
    }

    /// What one summon of `panel` does, decided before anything moves
    /// (panel-float decision 6): what would paint in the rails as
    /// things stand, nothing from a rail whose gate is off (ruling 24),
    /// handed to [`resolve_summon`]. Each rail reads behind its own
    /// gate (left-rail spec), the left rail's members first, as it
    /// stands first.
    fn summon_decision(&self, panel: &crate::panels::PanelRow) -> Summon {
        let mut paintable: Vec<String> = Vec::new();
        for seat in [PanelSeat::LeftRail, PanelSeat::RightRail] {
            if !self.rail_gate(seat) {
                continue;
            }
            let views = self.panel_rail.views_on(seat);
            let order = self.rail_order(&views, &self.output_channels, seat);
            paintable.extend(
                self.rail_paintable(&order)
                    .iter()
                    .map(RailSectionRef::address),
            );
        }
        resolve_summon(panel, self.floating.floats(&panel.id), &paintable)
    }

    /// Perform the summon of the Panel `id` that `decision` named:
    /// the one transition it asks, the call's `bounds` riding the one
    /// that may open a window.
    fn perform_summon(
        &mut self,
        id: &str,
        decision: Summon,
        bounds: Option<dropterm::core::lua_host::PanelSuggestion>,
        cx: &mut Context<Self>,
    ) {
        match decision {
            Summon::Dock(id) => self.dock_panel(&id, cx),
            Summon::Float(id) => self.pop_out_at(&id, bounds, cx),
            Summon::Flash(_) => self.reveal_panel(id, cx),
        }
    }

    /// The reveal (panel-float, the spec's open question 11): the
    /// seat names the Panel for [`REVEAL_FLASH`], so its members wear
    /// the ring where they stand in the rail, and the rail scrolls the
    /// first of them into view.
    fn reveal_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.reveal_flash = Some((id.to_owned(), Instant::now() + REVEAL_FLASH));
        if let Some((seat, ix)) = self.reveal_scroll_index(id) {
            // Each rail scrolls through its own handle (left-rail spec).
            let scroll = match seat {
                PanelSeat::RightRail => &self.reveal_scroll,
                PanelSeat::LeftRail => &self.left_reveal_scroll,
            };
            scroll.scroll_to_item(ix);
        }
        println!(
            "dropterm: panels: revealing panel '{id}' at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The reveal's expiry (panel-float): the tick clears the seat
    /// once its instant passes, with one notify, as the status band
    /// clears its own two flashes.
    fn refresh_reveal_flash(&mut self, cx: &mut Context<Self>) {
        if let Some((_, until)) = self.reveal_flash
            && Instant::now() >= until
        {
            self.reveal_flash = None;
            cx.notify();
        }
    }

    /// The rail's painted children, in the order it paints them
    /// (panel-float): the resolver's order minus every member of a
    /// floating Panel, and minus a view that stands without content
    /// this round, which paints nothing.
    fn rail_paintable<'a>(&'a self, order: &'a RailOrder<'a>) -> Vec<RailSectionRef<'a>> {
        self.rail_sections(order)
            .filter(|section| match section {
                RailSectionRef::View(id) => self.panel_rail.has_content(id),
                RailSectionRef::Channel { .. } => true,
            })
            .collect()
    }

    /// The first member of the Panel `panel` among the rails' painted
    /// children, as the rail it is in and its index there: the rail the
    /// reveal scrolls, and the child it scrolls into view through that
    /// rail's own handle. The left rail is read first, as it stands
    /// first, and a rail whose gate is off paints nothing.
    fn reveal_scroll_index(&self, panel: &str) -> Option<(PanelSeat, usize)> {
        let row = self.panels.row(panel)?;
        [PanelSeat::LeftRail, PanelSeat::RightRail]
            .into_iter()
            .find_map(|seat| {
                if !self.rail_gate(seat) {
                    return None;
                }
                let views = self.panel_rail.views_on(seat);
                let order = self.rail_order(&views, &self.output_channels, seat);
                self.rail_paintable(&order)
                    .iter()
                    .position(|section| row.members.iter().any(|member| member.names(section)))
                    .map(|ix| (seat, ix))
            })
    }

    /// The members wearing the reveal ring this frame (panel-float,
    /// default 5): the seat's Panel's, by address, while its instant
    /// has not passed. The painters and the pins read one decision.
    fn flash_addresses(&self) -> Vec<String> {
        self.reveal_flash
            .as_ref()
            .filter(|(_, until)| Instant::now() < *until)
            .and_then(|(panel, _)| self.panels.row(panel))
            .map(|row| row.members.iter().map(PanelMember::address).collect())
            .unwrap_or_default()
    }

    /// Whether the view `view`'s section wears the reveal ring this
    /// frame. The pins' read of the painters' decision, and nothing
    /// else's.
    #[cfg(test)]
    fn section_flashes(&self, view: &str) -> bool {
        self.flash_addresses().iter().any(|address| address == view)
    }

    /// Derive the standing Panels (decision 1) and drop every floating
    /// Panel whose Panel left (ruling 9). Answers whether one left,
    /// since its window goes with it.
    fn derive_panels(&mut self) -> bool {
        self.panels.derive(
            &self.plugin_manifests,
            &self.panel_views,
            self.output_channels.sections(),
        );
        !self.floating.retain_stand(self.panels.rows()).is_empty()
    }

    /// The floating Panels over the band (panel-float decision 11):
    /// the dialog overlay's shape with no scrim, so the terminal stays
    /// usable around the windows; the palette and every dialog are
    /// composed over it. Each window paints its Panel's members
    /// through the rail's own two painters, in the resolver's order
    /// (ruling 17), or the empty state when nothing paints. Every
    /// bounds is clamped to the surface at every paint (decision 13).
    fn floating_overlay(&mut self, band: impl IntoElement, cx: &Context<Self>) -> gpui::AnyElement {
        if self.floating.is_empty() {
            return band.into_any_element();
        }
        // The surface `Shell::render` stamps before its tail composes.
        // Before a first frame its width falls back as the images
        // panel's does.
        let window = self
            .last_bounds
            .map_or(PanelSize { w: 1280., h: 720. }, |bounds| PanelSize {
                w: bounds.size.width.as_f32(),
                h: bounds.size.height.as_f32(),
            });
        let ids: Vec<String> = self.floating.floating().to_vec();
        let placed: Vec<(String, PanelBounds)> = ids
            .iter()
            .map(|id| {
                let bounds = self.floating.bounds(id, window);
                (id.clone(), bounds)
            })
            .collect();
        let engine = self.style_engine.borrow();
        let shared = self.section_paint(&engine, cx);
        let sections = self.panel_rail.sections_laid(&engine);
        let left_views = self.panel_rail.views_on(PanelSeat::LeftRail);
        let right_views = self.panel_rail.views_on(PanelSeat::RightRail);
        let left = self.rail_order(&left_views, &self.output_channels, PanelSeat::LeftRail);
        let right = self.rail_order(&right_views, &self.output_channels, PanelSeat::RightRail);
        let verb = Self::float_verb(&shared.shell);
        let windows: Vec<gpui::AnyElement> = placed
            .into_iter()
            .filter_map(|(id, bounds)| {
                let panel = self.panels.row(&id)?;
                // A window gathers every member, from both rails
                // (left-rail spec): the left rail's first, as it stands
                // first, each rail in the resolver's order.
                let content: Vec<gpui::AnyElement> = floating_members(&left, panel)
                    .into_iter()
                    .chain(floating_members(&right, panel))
                    .filter_map(|member| match member {
                        PanelMember::View(view) => {
                            let section = sections.iter().find(|laid| laid.id == view)?;
                            Some(self.paint_panel_view(&shared, section).into_any_element())
                        }
                        PanelMember::Channel { plugin, name } => {
                            let section = self
                                .output_channels
                                .sections()
                                .find(|channel| channel.plugin == plugin && channel.name == name)?;
                            Some(Self::paint_output_section(&shared, section).into_any_element())
                        }
                    })
                    .collect();
                Some(crate::panel_float::window(
                    &id,
                    &panel.title,
                    bounds,
                    content,
                    &verb,
                    cx,
                ))
            })
            .collect();
        let verb = Self::float_verb(&shared.shell);
        crate::panel_float::overlay(band.into_any_element(), windows, &verb)
    }

    fn dialog_overlay(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(dialog) = self.dialog.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(dialog.clone())
            .into_any_element()
    }

    /// Composes the pending close-confirmation over the band —
    /// armed-only (no pending close passes the band through
    /// untouched): a full-surface scrim whose press cancels, carrying
    /// a centered card naming the tab by its title only — never the
    /// process name — with the modal holding the keyboard (Escape
    /// rides its dismissal action; Tab and Shift-Tab cycle and
    /// Enter/Space press the verbs through the context's own
    /// bindings, ahead of the Kit Root's traversal; every other key
    /// matches no binding on the path). The layer itself is
    /// [`close_confirm_layer`]'s.
    fn close_confirm_modal(
        &self,
        pending: TabId,
        band: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let title = self
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == pending)
            .map(|tab| tab.title.clone())
            .unwrap_or_default();
        let shell = cx.entity();
        let cancel: ModalFn = std::rc::Rc::new({
            let shell = shell.clone();
            move |window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, _| shell.cancel_pending_close());
                let _ = window;
            }
        });
        let proceed: ModalFn = std::rc::Rc::new({
            let shell = shell.clone();
            move |_window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.close_now(pending, cx));
            }
        });
        let pane_background = resolve_theme(&self.config, &self.user_schemes).colors
            [alacritty_terminal::vte::ansi::NamedColor::Background];
        let colors = tab_bar::strip_pair(pane_background);
        // The modal's keyboard: the verbs' keys ride the `close-confirm`
        // context's own bindings (beside the boot's other binds), so they
        // land here as actions — ahead of the Kit Root's traversal, whose
        // `Root`-context tab binding would otherwise take the press
        // before any listener (bindings dispatch first). The armed index
        // is the shell's own slot, reset at every arm and resolution; the
        // press swallows itself while nothing is armed — never a silent
        // proceed on a modal the keyboard never walked.
        let cycle = |first: usize, step: usize| -> ModalFn {
            let shell = shell.clone();
            std::rc::Rc::new(move |_window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| {
                    shell.close_confirm_focused = match shell.close_confirm_focused {
                        None => Some(first),
                        Some(index) => Some((index + step) % CLOSE_CONFIRM_VERBS),
                    };
                    cx.notify();
                });
            })
        };
        let next = cycle(0, 1);
        let prev = cycle(CLOSE_CONFIRM_VERBS - 1, CLOSE_CONFIRM_VERBS - 1);
        let press: ModalFn = std::rc::Rc::new({
            let shell = shell.clone();
            move |_window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| match shell.close_confirm_focused {
                    None => {}
                    Some(0) => shell.cancel_pending_close(),
                    Some(_) => shell.close_now(pending, cx),
                });
            }
        });
        close_confirm_layer(
            &title,
            colors,
            &self.modal_focus,
            band.into_any_element(),
            &cancel,
            &proceed,
            &next,
            &prev,
            &press,
            self.close_confirm_focused,
        )
    }
}

/// One close-confirm verb — the Kit's Button so hover and pressed
/// feedback come from the component instead of a hand-rolled div
/// (the press-reaction ruling the images panel's and the drawer's
/// own verb helpers already carry: bare divs give the hand nothing).
/// Cancel rides the quiet secondary style; the destructive Close Tab
/// the danger one.
fn confirm_verb(id: &'static str, label: &'static str, danger: bool, on_press: ModalFn) -> Button {
    let button = Button::new(id).label(label).small();
    let button = if danger {
        button.danger()
    } else {
        button.secondary()
    };
    button.on_click(move |_: &gpui::ClickEvent, window, cx| on_press(window, cx))
}

/// The armed verb's keyboard hand (the dialog slot's own wrapper):
/// the focused one hairlined in the card's foreground — the Kit
/// Button's own ring can't serve, it lights on real window focus and
/// the modal's keyboard hold never leaves its container — and both
/// arms wrapped, so the row's layout never shifts between them.
fn armed_verb(verb: Button, armed: bool, fg: gpui::Hsla) -> gpui::AnyElement {
    if armed {
        gpui::div()
            .border_1()
            .border_color(fg)
            .rounded_md()
            .child(verb)
            .into_any_element()
    } else {
        gpui::div().child(verb).into_any_element()
    }
}

/// The pending close-confirmation's overlay: the band beneath, a
/// full-surface scrim over it whose press cancels, and the centered
/// card above both. The card occludes (this gpui's dispatch rule,
/// the images panel's own pin: a bubble mouse listener fires for
/// every hitbox containing the point, down to the first `BlockMouse`
/// one — without the occlusion every card press is also the scrim's
/// cancel), and its verbs are Kit Buttons so the hand gets hover and
/// pressed feedback. The passed focus handle is the modal's keyboard
/// hold: the `close-confirm` key context routes Escape to the
/// dismissal action and the verbs' keys to the passed cycle/press
/// actions (the context's own bindings, ahead of the Kit Root's
/// traversal), while every other key matches no binding on the path.
/// The armed index wraps its verb in the hairline ring (the dialog
/// slot's own hand for the keyboard). The colors are the strip's own
/// `(card, fg)` pair; the hairline is that fg at the border alpha.
#[expect(
    clippy::too_many_arguments,
    reason = "the layer's whole contract rides one call: the card's copy, the two verbs, the three keyboard actions, the keyboard hold"
)]
fn close_confirm_layer(
    title: &str,
    colors: (gpui::Hsla, gpui::Hsla),
    focus: &gpui::FocusHandle,
    band: gpui::AnyElement,
    cancel: &ModalFn,
    proceed: &ModalFn,
    next: &ModalFn,
    prev: &ModalFn,
    press: &ModalFn,
    armed: Option<usize>,
) -> gpui::AnyElement {
    let (card_color, fg) = colors;
    let hairline = gpui::Hsla {
        a: tab_bar::BORDER_ALPHA,
        ..fg
    };
    let card = gpui::div()
        .id("close-confirm-card")
        .debug_selector(|| "close-confirm-card".to_owned())
        .occlude()
        .w(gpui::px(320.))
        .rounded_md()
        .border_1()
        .border_color(hairline)
        .bg(card_color)
        .text_color(fg)
        .text_size(gpui::px(14.))
        .p(gpui::px(16.))
        .flex()
        .flex_col()
        .gap(gpui::px(10.))
        .child(gpui::div().text_size(gpui::px(15.)).child("Close tab?"))
        .child(gpui::div().child(format!(
            "\u{201c}{title}\u{201d} is running a process. Close it anyway?"
        )))
        .child(
            gpui::div()
                .flex()
                .flex_row()
                .gap(gpui::px(8.))
                .justify_end()
                .child(armed_verb(
                    confirm_verb(
                        "close-confirm-cancel",
                        "Cancel",
                        false,
                        std::rc::Rc::clone(cancel),
                    ),
                    armed == Some(0),
                    fg,
                ))
                .child(armed_verb(
                    confirm_verb(
                        "close-confirm-proceed",
                        "Close Tab",
                        true,
                        std::rc::Rc::clone(proceed),
                    ),
                    armed == Some(1),
                    fg,
                )),
        );
    div()
        .size_full()
        .relative()
        .child(band)
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(gpui::rgba(0x0000_0080))
                .flex()
                .items_center()
                .justify_center()
                // The modal's keyboard: it holds focus while
                // pending (the pane's claim defers), its context
                // binds Escape to the dismissal and the verbs' keys
                // to the cycle/press actions — the context's own
                // bindings, ahead of the Kit Root's traversal — and
                // every other key matches no binding on the path.
                .key_context("close-confirm")
                .track_focus(focus)
                .on_action({
                    let next = std::rc::Rc::clone(next);
                    move |_: &CloseConfirmNextVerb, window: &mut Window, cx: &mut App| {
                        next(window, cx);
                    }
                })
                .on_action({
                    let prev = std::rc::Rc::clone(prev);
                    move |_: &CloseConfirmPrevVerb, window: &mut Window, cx: &mut App| {
                        prev(window, cx);
                    }
                })
                .on_action({
                    let press = std::rc::Rc::clone(press);
                    move |_: &CloseConfirmPressVerb, window: &mut Window, cx: &mut App| {
                        press(window, cx);
                    }
                })
                .on_action({
                    let cancel = std::rc::Rc::clone(cancel);
                    move |_: &DismissCloseConfirm, window: &mut Window, cx: &mut App| {
                        cancel(window, cx);
                    }
                })
                // The scrim's press cancels (the card's occlusion
                // keeps its own presses — the buttons' included —
                // off this listener).
                .on_mouse_down(gpui::MouseButton::Left, {
                    let cancel = std::rc::Rc::clone(cancel);
                    move |_, window: &mut Window, cx: &mut App| cancel(window, cx)
                })
                .child(card),
        )
        .into_any_element()
}

/// The measuring probe: the two-surface show's first pass. A
/// transparent full-output stretch whose granted bounds carry the
/// output's real size, reported through a slot the shell's tick
/// polls. Two timing facts shape the report: `open_window` draws once
/// before the compositor's configure arrives (the first render sees
/// the degenerate pre-configure bounds, so the probe waits for bounds
/// that grew past it), and the probe must never touch the shell from
/// inside its render — queued entity updates flush inside the
/// caller's borrow, so the report rides plain shared state instead.
impl Shell {
    /// The pasted-images panel's overlay mount (py-6): the live band
    /// beneath the module's own composition — the rows over the
    /// active tab's ledger with the armed cluster per row, the verb
    /// routed through the shell handler — at the drawer's width rule.
    fn images_overlay(
        &mut self,
        band: gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let shell = cx.entity();
        let verb: crate::images_panel::VerbFn =
            std::rc::Rc::new(move |verb, window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.images_verb(verb, window, cx));
            });
        let armed = self.images_panel.armed().map(std::path::Path::to_path_buf);
        let rows: Vec<crate::images_panel::PanelRow<'_>> = self
            .tabs
            .active_id()
            .and_then(|id| self.tabs.pasted_images(id))
            .map(|ledger| {
                crate::images_panel::panel_rows(ledger)
                    .into_iter()
                    .map(|row| crate::images_panel::PanelRow {
                        cluster: crate::images_panel::delete_cluster(armed.as_deref(), &row.path),
                        row,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let surface = self
            .last_bounds
            .map_or(1280.0, |bounds| bounds.size.width.as_f32());
        crate::images_panel::overlay(band, rows, &self.images_thumbs, &verb, surface, cx)
    }
}

// The layer-shell show's: Linux's (windows-build, W8).
#[cfg(target_os = "linux")]
struct MeasureProbe {
    slot: Arc<Mutex<Option<(u32, u32)>>>,
    opened: Instant,
    fired: bool,
}

#[cfg(target_os = "linux")]
impl gpui::Render for MeasureProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let b = window.bounds().size;
        let granted = b.width.as_f32() > 1. && b.height.as_f32() > 1.;
        if !self.fired && granted {
            self.fired = true;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "granted logical px of an output: round keeps the compositor's size; positive by the guard above"
            )]
            let output = (
                b.width.as_f32().round().max(1.) as u32,
                b.height.as_f32().round().max(1.) as u32,
            );
            println!(
                "dropterm: measure pass granted {}x{} at +{}ms",
                output.0,
                output.1,
                self.opened.elapsed().as_millis()
            );
            if let Ok(mut slot) = self.slot.lock() {
                *slot = Some(output);
            }
        } else if !self.fired {
            // Keep frames coming until the configure lands (the
            // pre-configure draw alone never re-renders on its own).
            cx.notify();
        }
        div()
    }
}

/// `DROPTERM_DRAG_WALK`'s parse: a strictly-parsed comma-separated
/// list of absolute window-y pointer positions the walk feeds through
/// the machine's live-drag funnel once the surface is shown — one
/// position per tick, the machine's own cadence gate deciding which
/// apply (the drag-class evidence rows; a real pointer drives the same
/// funnel through the grab bar once the chrome slices land it).
pub(crate) fn drag_walk_positions(raw: Option<&str>) -> Option<Vec<f32>> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let positions = raw.split(',').map(str::trim).collect::<Vec<_>>();
    let parsed = positions
        .iter()
        .map(|p| p.parse::<f32>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    Some(parsed)
}

/// `DROPTERM_TABS`' parse (gpui-tabs Task 1's walk arm): how many
/// tabs the drawer boots with. Unset, empty, non-numeric, or
/// non-positive means the real app's single tab; a runaway count
/// clamps at sixteen (enough rows for a render walk, never a
/// PTY-storm).
pub(crate) fn tab_walk_count(raw: Option<&str>) -> usize {
    raw.and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 16)
}

/// The booted tab fleet ([`boot_tab_fleet`]'s product): the list, the
/// panes by id, and the shared hide channel's halves.
struct TabFleet {
    tabs: tab_bar::TabList,
    panes: HashMap<TabId, Entity<TerminalPane>>,
    signals_tx: std::sync::mpsc::Sender<view::PaneSignal>,
    pane_signals: Receiver<view::PaneSignal>,
}

/// The restore arm of [`boot_tab_fleet`] (gpui-parity Task 3; py-5
/// added the profile re-resolution): one pane per saved tab in plan
/// order, each in its re-validated cwd with its chrome replayed (the
/// resolved title, the rename pin, the pin) — a saved profile id
/// that still resolves spawns the current definition's preset (the
/// command-then-shell wrap, env, and per-tab appearance through the
/// one request resolution), a plain spec its recorded shell — the
/// saved active seat activated when any tab survived. A failed PTY
/// closes its record (the rollback); the count returns for the
/// fallback decision.
#[expect(
    clippy::too_many_arguments,
    reason = "one param over; the fleet replay's inputs (config, schemes, table, plan, channels, targets) have no natural bucket"
)]
fn restore_fleet(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
    specs_table: Option<&SpecsTable>,
    plan: Option<&dropterm::core::session::RestorePlan>,
    signals_tx: &std::sync::mpsc::Sender<view::PaneSignal>,
    tabs: &mut tab_bar::TabList,
    panes: &mut HashMap<TabId, Entity<TerminalPane>>,
) -> usize {
    let Some(plan) = plan else {
        return 0;
    };
    let mut restored = 0usize;
    for spec in &plan.tabs {
        let id = tabs.spawn_restored(
            spec.title.clone(),
            spec.title_override.clone(),
            spec.pinned,
            spec.cwd.clone(),
            spec.profile.as_ref().map(|profile| profile.name.clone()),
            spec.label.clone(),
        );
        // The libcosmic `spawn_tab(Some(spec))` shape: the plan's
        // re-resolved profile runs the current definition with
        // `spec.cwd` (already the ruled chain result), a plain spec
        // its recorded shell — the degradations core's own.
        let command = if let Some(profile) = &spec.profile {
            dropterm::core::spawn::SpawnCommand::Profile {
                name: profile.name.clone(),
                command: profile.command.clone(),
                cwd: spec.cwd.clone(),
                env: profile.env.clone(),
            }
        } else {
            dropterm::core::spawn::SpawnCommand::Shell(spec.shell.clone())
        };
        let request =
            view::PaneRequest::for_command(&command, spec.cwd.clone(), config, user_schemes);
        let Some((_terminal, pane)) = view::boot_pane(
            cx,
            config,
            request,
            specs_table,
            id,
            Some(signals_tx.clone()),
        ) else {
            eprintln!("dropterm: restored tab's terminal failed to spawn; closing its record");
            tabs.close(id);
            continue;
        };
        panes.insert(id, pane);
        restored += 1;
    }
    if let dropterm::core::session::RestoreOutcome::Restored { active } =
        dropterm::core::session::restore_outcome(plan.active, restored)
    {
        tabs.activate_index(active);
        println!(
            "dropterm: session restored — {restored} tab(s) live, active {active} ({} saved)",
            plan.tabs.len()
        );
    }
    restored
}

fn boot_tab_fleet(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
    specs_table: Option<&SpecsTable>,
    restore: &mut dropterm::core::session::RestoreStash,
    edge: Edge,
) -> Option<TabFleet> {
    // The session restore (gpui-parity Task 3): the plan wins unless
    // a walk owns the fleet through `DROPTERM_TABS` — one pane per
    // saved tab, in order, each in its re-validated cwd, the saved
    // chrome replayed onto the record (the resolved title, the rename
    // pin, the pin) and the saved active seat activated. A saved
    // shell the system no longer carries degrades onto the configured
    // resolution (the libcosmic row); a saved profile spawns the
    // plain shell — the GPUI build has no profile spawn path (the
    // gpui-tabs scope note), the cwd still honored.
    let plan = if std::env::var_os("DROPTERM_TABS").is_none() {
        restore.take_for_run(true)
    } else {
        None
    };
    let tab_count = tab_walk_count(std::env::var("DROPTERM_TABS").ok().as_deref());
    // The walk's seeding arm keeps its exact pty shape (`sh -c
    // <line>`); the real app's fresh tabs ride the configured default
    // through the one request resolution (a `default_profile` preset
    // included, py-5).
    let walk_request = std::env::var("DROPTERM_TERM_CMD").ok().map(|raw| {
        let raw = raw.trim().to_string();
        let mut request = view::PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            config,
            user_schemes,
        );
        if !raw.is_empty() {
            request.args = vec!["-c".to_string(), raw];
        }
        request
    });
    let (signals_tx, pane_signals) = std::sync::mpsc::channel::<view::PaneSignal>();
    let mut tabs = tab_bar::TabList::default();
    let mut panes = HashMap::new();
    let restored = restore_fleet(
        cx,
        config,
        user_schemes,
        specs_table,
        plan.as_ref(),
        &signals_tx,
        &mut tabs,
        &mut panes,
    );
    if restored == 0 {
        for _ in 0..tab_count {
            let id = tabs.spawn(false);
            let command = spawn::default_spawn_command(config);
            let request = walk_request.clone().unwrap_or_else(|| {
                view::PaneRequest::for_command(&command, None, config, user_schemes)
            });
            let profile_id = request.profile_id.clone();
            let ephemeral = matches!(command, spawn::SpawnCommand::CommandLine(_));
            let Some((_terminal, pane)) = view::boot_pane(
                cx,
                config,
                request,
                specs_table,
                id,
                Some(signals_tx.clone()),
            ) else {
                eprintln!("dropterm: the drawer's terminal failed to spawn; exiting");
                return None;
            };
            tabs.note_spawn_facts(id, profile_id, ephemeral);
            panes.insert(id, pane);
        }
    }
    // The strip band's edge is the band set's own state, read at the
    // lay, so the boot line says none: it names the tabs, and the
    // hide button's switch.
    println!(
        "dropterm: tab bar: {} tab(s) ([{}]), edge {:?}, hide button {}",
        tabs.records().len(),
        tabs.records()
            .iter()
            .map(|tab| tab.title.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        edge,
        if config.hide_button_enabled {
            "on"
        } else {
            "off"
        },
    );
    Some(TabFleet {
        tabs,
        panes,
        signals_tx,
        pane_signals,
    })
}

/// Boot the shell: load the config, create the shell entity, and run
/// the tick that drains verbs and keeps frames flowing. The surface
/// itself starts hidden — the machine's resting state — exactly like
/// the libcosmic app; the first show verb runs the two-surface show.
// One line over the lint's bar and one argument over clippy's (the
// settings focus handle joined the constructor's inputs — the
// modal-focus pattern — and the tray receiver joined with T3); the
// pass to re-bucket boot's inputs is its own refactor, not this
// fix's.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one line and two params over; re-bucketing is its own refactor"
)]
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) fn boot(
    cx: &mut App,
    exit_after: Option<Duration>,
    phase: &Arc<Mutex<SurfacePhase>>,
    tab_count: &Arc<Mutex<u32>>,
    placement: &Arc<Mutex<Placement>>,
    verbs: Receiver<cli::Action>,
    startup: cli::Action,
    surface_mode: Verdict,
    tray_actions: Receiver<crate::tray::TrayAction>,
) {
    let boot = Instant::now();
    // The toast's identity (windows-desktop, P65): the toolkit
    // registers the app id before any window opens — the order the
    // bell's toasts need to say DropTerm.
    #[cfg(target_os = "windows")]
    {
        let (id, name) = crate::notify::toast_identity();
        cx.set_app_identity(id, name);
    }
    let config_dir = dropterm::core::config::store::store_dir();
    let config = DropTermConfig::load_from(&config_dir);
    let inputs = SurfaceInputs::from_config(&config);
    println!(
        "dropterm: surface shell booted hidden (edge {:?}, {}% height, {}% width, align \
         {:?}, layer {:?}, kb {:?})",
        inputs.geometry.edge,
        inputs.geometry.height_percent,
        inputs.geometry.width_percent,
        inputs.geometry.h_align,
        inputs.layer,
        inputs.keyboard_mode,
    );
    let drag_walk = drag_walk_positions(std::env::var("DROPTERM_DRAG_WALK").ok().as_deref());
    if drag_walk.is_some() {
        println!("dropterm: drag walk armed (positions fed once shown and at rest)");
    }
    // gpui-theme Task 2: the Kit initialized and the resolved scheme
    // applied before any window exists — every Kit surface and token
    // reads the DropTerm scheme from its first frame (C4's route).
    gpui_component::init(cx);
    // The close-confirm modal's Escape (gpui-tabs Task 2): bound in
    // the modal's own key context, so the key reaches the dismissal
    // while the modal holds the keyboard and dies there otherwise.
    // The verbs' Tab and Enter ride the layer's own key-down sink,
    // never this map.
    cx.bind_keys([
        gpui::KeyBinding::new("escape", DismissCloseConfirm, Some("close-confirm")),
        // The verbs' keys (2026-11-30's re-claim): bound in the
        // modal's own context so they outrank the Kit Root's
        // `Root`-context tab traversal — a key-down sink there can
        // never see Tab, bindings dispatch first.
        gpui::KeyBinding::new("tab", CloseConfirmNextVerb, Some("close-confirm")),
        gpui::KeyBinding::new("shift-tab", CloseConfirmPrevVerb, Some("close-confirm")),
        gpui::KeyBinding::new("enter", CloseConfirmPressVerb, Some("close-confirm")),
        gpui::KeyBinding::new("space", CloseConfirmPressVerb, Some("close-confirm")),
        gpui::KeyBinding::new("escape", DismissPalette, Some("palette")),
        gpui::KeyBinding::new("escape", DismissDialog, Some("dialog")),
        gpui::KeyBinding::new("escape", DismissSettings, Some("settings-window")),
        gpui::KeyBinding::new("escape", tab_bar::CancelTabRename, Some("tab-rename")),
    ]);
    // The terminal pane's Tab claim (key-delivery B3): the pane's own
    // context bindings, registered once beside the Kit init — the Kit
    // Root's traversal binding eats an unclaimed bare Tab otherwise.
    view::bind_pane_keys(cx);
    // The dialog slot claims Tab the same way (input-slot): the Root's
    // traversal would otherwise take the key off a dialog's field or list.
    crate::dialog_slot::bind_dialog_keys(cx);
    // The About card claims Tab and Escape the same way (about-popup
    // R2): the Root's traversal would walk off the card, and Escape is
    // the card's own dismissal.
    crate::tray::bind_about_keys(cx);
    // A rail field claims Tab, Shift-Tab, and Escape the same way
    // (panel-controls): Tab cycles the view's fields and never leaves
    // the rail, Escape hands the keyboard back.
    bind_panel_input_keys(cx);
    // The system-mode feeder (theme-defaults td-2, macos-parity
    // mpar-3) arms before the boot theme apply: fallback-then-correct
    // — the apply below reads the cell (dark until an answer lands)
    // and never blocks, and the app boots hidden, so a correction
    // lands through the tick before any human sees a frame. Linux
    // spawns the portal watch here; macOS arms against the window at
    // its open (`open_shaped_window`), reading the appearance once
    // and following the snapshot's subscription.
    #[cfg(target_os = "linux")]
    dropterm::core::system_mode::spawn_watch();
    // The user schemes load before the boot theme apply (theme-files
    // F2): a stored user-scheme name resolves from the first frame.
    // A missing or empty dir loads zero schemes silently (first-run
    // quiet, the loader's own rule).
    let user_schemes = dropterm::core::theme_files::load_dir(&config_dir.join("themes"));
    let boot_theme = resolve_theme(&config, &user_schemes);
    let boot_theme_identity = theme_identity(&boot_theme);
    apply_resolved_theme(cx, &boot_theme);
    // The drawer's tab fleet (gpui-tabs Task 1). The completions
    // load starts before it (gpui-parity Task 1): the first panes
    // carry the loading placeholder, and the tick's drain pushes the
    // landed table the moment the thread finishes.
    let specs = SpecsWatch::spawn_initial(&config);
    // The session's one small synchronous read (gpui-parity Task 3):
    // stashed here — before the fleet spawns — so restore structurally
    // precedes the first tab, exactly as the libcosmic init. A missing
    // or invalid file stashes nothing (already quarantined with a
    // warning inside `load`), keeping first-run startup silent; the
    // toggle gates the whole entry — disabled, the file is not even
    // read, and what is on disk waits untouched for a future launch.
    let mut restore = {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        dropterm::core::session::restore_entry(
            &dropterm::core::session::state_file_path(),
            home.as_deref(),
            config.session_persistence_enabled,
            &config.profiles,
        )
    };
    let Some(fleet) = boot_tab_fleet(
        cx,
        &config,
        &user_schemes,
        specs.table.as_ref(),
        &mut restore,
        inputs.geometry.edge,
    ) else {
        cx.quit();
        return;
    };
    let (config_tx, config_changes) = std::sync::mpsc::channel::<()>();
    let watch_dir = config_dir.clone();
    let themes_dir = config_dir.join("themes");
    std::thread::spawn(move || {
        let mut watcher = match notify::recommended_watcher(move |event| {
            let _ = event; // any event in the config dir: reload and compare
            let _ = config_tx.send(());
        }) {
            Ok(watcher) => watcher,
            Err(err) => return eprintln!("dropterm: config watcher failed: {err:?}"),
        };
        if let Err(err) = watcher.watch(&watch_dir, notify::RecursiveMode::NonRecursive) {
            return eprintln!("dropterm: config watch failed: {err:?}");
        }
        println!("dropterm: config watcher armed on {}", watch_dir.display());
        // The themes dir's own non-recursive watch (theme-files F2):
        // the config watcher above never sees subdirectory events, so
        // a dropped or edited scheme file would be invisible without
        // this second arm on the same channel. A missing dir is the
        // first-run norm, not an error — no watch, no line (the
        // config-dir watcher still sees the `themes/` mkdir itself
        // and the echo rescan arms nothing; the files inside land on
        // the next trigger).
        if themes_dir.is_dir() {
            if let Err(err) = watcher.watch(&themes_dir, notify::RecursiveMode::NonRecursive) {
                eprintln!("dropterm: themes watch failed: {err:?}");
            } else {
                println!("dropterm: themes watcher armed on {}", themes_dir.display());
            }
        }
        std::thread::park();
    });
    // The Lua plugin host (lua-host Task L4): channels only at boot —
    // no thread until the first work item, which the first pump's
    // startup mark sends in every session (panel-bands decision 11).
    // The host carries the binary's embedded plugins beside the dir,
    // the one construction that does. The watcher thread parks
    // holding the guard (the config watcher's shape); a missing
    // plugins dir arms nothing and prints nothing (the theme-files
    // posture).
    let mut lua_host = dropterm::core::lua_host::LuaHost::with_embedded(
        config_dir.join("plugins"),
        dropterm::core::plugins_manifest::core_plugins(),
    );
    // The clipboard watch (clipboard-signal spec) is armed here and
    // nowhere else, over the live compositor's data-control. It stays
    // inert until the shell feeds it a permitted set, so a session
    // where no plugin declares `clipboard-watch` opens no connection.
    lua_host.watch_clipboard(dropterm::core::clipboard::data_control_sessions());
    // The watcher's shell-side wake (plugin-manifest): the same
    // notify callback that queues the host's Reload pings the shell's
    // manifest channel, so the advertising rows re-merge at the same
    // reload the interpreter feels.
    let (manifest_wake_tx, manifest_wake) = std::sync::mpsc::channel::<()>();
    if let Some(plugins_watcher) = lua_host.watch_plugins_dir(manifest_wake_tx) {
        std::thread::spawn(move || {
            let _guard = plugins_watcher;
            std::thread::park();
        });
    }
    // The band's font (gpui-status Task 1): the terminal's own
    // resolved family — the same configured-name resolution every
    // pane's host performs, resolved once here (the band is the
    // terminal speaking about itself, in its own voice).
    let band_configured = config.font_name.trim();
    let band_font = gpui::Font {
        family: crate::terminal::host::resolve_family(
            cx.text_system(),
            (!band_configured.is_empty()).then_some(band_configured),
        )
        .into(),
        ..gpui::Font::default()
    };
    // The executor the shell runs under — the cfg-picked backend
    // (ms-2's seam). Linux threads the session verdict into the
    // layer-shell translation's strategy; mac seeds the PopUp
    // translation with the platform's display list (each display's
    // `visible_bounds`), the same read that seeds the machine's
    // retained output below — the measure-free show, no probe
    // window ever opens.
    #[cfg(target_os = "linux")]
    let executor = ShellExecutor::with_mode(surface_mode);
    #[cfg(target_os = "macos")]
    let mac_displays = crate::executor::popup::display_areas(cx);
    #[cfg(target_os = "macos")]
    let executor = ShellExecutor::new(mac_displays.clone());
    #[cfg(target_os = "windows")]
    let displays = crate::executor::popup::display_areas(cx);
    #[cfg(target_os = "windows")]
    let executor = ShellExecutor::new(displays.clone());
    let shell = cx.new(|cx| {
        Shell::new(
            boot,
            surface_mode,
            inputs,
            Arc::clone(phase),
            Arc::clone(tab_count),
            verbs,
            startup,
            fleet.tabs,
            fleet.panes,
            config,
            fleet.signals_tx,
            fleet.pane_signals,
            boot_theme_identity,
            user_schemes,
            drag_walk,
            config_changes,
            cx.focus_handle(),
            exit_after,
            band_font,
            cx.focus_handle(),
            specs,
            tray_actions,
            lua_host,
            manifest_wake,
            &dropterm::core::session::panels_state_path(),
            executor,
        )
    });
    // The served placement's cell is handed over here and not through
    // `Shell::new`: the constructor's list is at clippy's ceiling, and
    // no test scaffold needs the cell. The hand-over publishes the
    // placement the shell booted with.
    shell.update(cx, |shell, _| shell.serve_placement(placement));
    // The mac backend's retained output: the primary display's usable
    // size, display metadata standing in for the measuring pass the
    // spec's measure-free ruling removed — the machine's
    // retained-output arm makes every show the steady-state direct
    // open, exactly the plain strategy's shape below.
    #[cfg(target_os = "macos")]
    {
        let Some(primary) = mac_displays.first() else {
            eprintln!("dropterm: no display available to size the popup under; exiting");
            cx.quit();
            return;
        };
        println!(
            "dropterm: popup backend: retained output {:?} from display metadata \
             (no measuring pass)",
            primary.usable.size
        );
        let output = primary.usable.size;
        shell.update(cx, |shell, _| shell.machine.output_size = Some(output));
        // The summon key's boot arm (macos-hotkey mh-3): the registrar
        // is created here — the run callback's main thread, where the
        // manager's Carbon handler lands on the application event
        // target GPUI's NSApp loop services — the fired-key handler
        // feeds the pump's queue, and the config's chord registers
        // before the first frame. Refusals surface in the drawer's
        // field; the verbs keep working regardless.
        let (hotkey_wake, hotkey_events) = std::sync::mpsc::channel::<()>();
        crate::hotkey::install_event_handler(hotkey_wake);
        let registrar = crate::hotkey::HotkeyRegistrar::boot();
        shell.update(cx, |shell, _| {
            shell.hotkey_registrar = Some(registrar);
            shell.hotkey_events = Some(hotkey_events);
            let spec = shell.config.hotkey.clone();
            shell.reregister_hotkey(&spec);
        });
    }
    // The drop-down's retained output (windows-surface task 3): the
    // first display's usable size, from the same read the executor
    // was seeded with — the measure-free show, the mac backend's
    // shape. The plain-window seed below stays Linux's.
    #[cfg(target_os = "windows")]
    if seed_popup_output(cx, &shell, &displays).is_err() {
        eprintln!("dropterm: no display available to size the popup under; exiting");
        cx.quit();
        return;
    }
    // The display list's live re-read (windows-surface task 9, fact
    // 9): the subscription stays armed on the shell, its callback
    // re-seeding the executor's list when a display connects,
    // disconnects, or changes — the show-from-hidden aim reads fresh
    // anyway; this keeps a SHOWN surface's later edits honest.
    #[cfg(target_os = "windows")]
    {
        let shell_weak = shell.downgrade();
        #[expect(
            clippy::used_underscore_binding,
            reason = "the underscore is the keep-alive convention: the subscription is held so it stays armed, never read"
        )]
        shell.update(cx, |shell, cx| {
            shell._display_events = Some(cx.observe_displays(move |_event, cx| {
                let Some(shell) = shell_weak.upgrade() else {
                    return;
                };
                let areas = crate::executor::popup::display_areas(cx);
                shell.update(cx, |shell, _| shell.executor.set_displays(areas));
            }));
        });
    }
    // The summon key's boot arm (windows-hotkey task 3): the mac
    // arm's four steps, on the run callback's main thread before the
    // first frame — the manager's RegisterHotKey lands on the
    // message loop GPUI's Windows backend services, the fired-key
    // handler feeds the pump's queue, and the config's chord
    // registers before the first frame. Refusals surface in the
    // drawer's field; the verbs keep working regardless.
    #[cfg(target_os = "windows")]
    {
        let (hotkey_wake, hotkey_events) = std::sync::mpsc::channel::<()>();
        crate::hotkey::install_event_handler(hotkey_wake);
        let registrar = crate::hotkey::HotkeyRegistrar::boot();
        shell.update(cx, |shell, _| {
            shell.hotkey_registrar = Some(registrar);
            shell.hotkey_events = Some(hotkey_events);
            let spec = shell.config.hotkey.clone();
            shell.reregister_hotkey(&spec);
        });
    }
    // Window mode's retained output: display metadata stands in for
    // the measuring pass (spec open question 3's ruling — no
    // measuring surface exists for a toplevel, and the layer path's
    // fractional-safe stretch has no Normal twin). The layer path
    // never reads display metadata (its probe is the fractional-safe
    // read); this is the one mode-gated exception.
    #[cfg(target_os = "linux")]
    if seed_window_mode_output(cx, &shell, surface_mode).is_err() {
        eprintln!("dropterm: no display available to size the plain window under; exiting");
        cx.quit();
        return;
    }
    // The keyboard's shell verbs ride the weak handle (the
    // shell-chords slice): the boot-time fleet (the first tab and
    // every restored pane) predates the shell entity, so the panes
    // adopt their owner here — every later spawn path adopts at its
    // own boot_pane site.
    let boot_panes: Vec<_> = shell.read(cx).panes.values().cloned().collect();
    let weak = shell.downgrade();
    for pane in boot_panes {
        pane.update(cx, |pane, _| pane.adopt_shell(weak.clone()));
        // event-hooks: the boot fleet gets its Lua inlet in the same
        // pass — the gate fact lives on the shell.
        if let Some(bus) = shell.read(cx).lua_bus.clone() {
            pane.update(cx, |pane, _| pane.set_lua_bus(bus));
        }
    }
    // The onboarding (onboarding-wizard spec): the wizard asks each
    // setup question once, consulted here at cold boot only — a warm
    // forward exits at the single-instance seam before GPUI boots, and
    // Shell::new must stay window-free for the test host. The model
    // decides (`core::onboarding::landing`): the first owed page
    // opens, nothing owed opens nothing.
    #[cfg(target_os = "linux")]
    crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
    // The wizard's GNOME Shell extension page (onboarding-extension):
    // the consultation follows the onboarding one, both read the shell
    // at App level, and no gate stands between them — the old ask
    // waited for the summon page to settle, which it never did off
    // COSMIC (R3). Boot does not wait on the Shell's answer; the tick
    // applies it when it comes.
    #[cfg(target_os = "linux")]
    start_shell_extension_look(cx, &shell, LookPurpose::Boot);
    // The tick: 100 ms of verb drain + frame pump, holding the shell
    // entity strongly for the app's lifetime (the surface's windows
    // come and go; the shell owns the machine and must not).
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            cx.update(|cx| {
                let pumped = shell.update(cx, Shell::pump);
                // gpui-theme Task 2: a scheme edit re-themes before
                // the next frame — the App context lives here, not in
                // pump (the same split every window action takes).
                shell.update(cx, Shell::apply_pending_theme);
                // The live-opacity fix: an opacity edit retunes every
                // pane's skin on the same apply point.
                shell.update(cx, Shell::apply_pending_opacity);
                // keybind-clear KC5: a changed key map is handed to
                // every standing pane on the same apply point.
                shell.update(cx, Shell::apply_pending_binds);
                // The live-font fix: a font edit retunes every pane's
                // skin, engine, and the band's font on the same apply
                // point.
                shell.update(cx, Shell::apply_pending_font);
                // pane-background: the backdrop's reconcile on the
                // same apply point — nothing is staged, each pane's
                // hand is a no-op while it already carries its bake.
                shell.update(cx, Shell::reconcile_backdrops);
                // terminal-scrollbar: the strip's reconcile on the
                // same apply point, the same staged-free shape — the
                // fleet's hands are no-ops while the panes carry the
                // config's flag.
                shell.update(cx, Shell::reconcile_scrollbars);
                // gpui-parity Task 1: a landed completions load
                // stores the table and pushes it to the panes.
                shell.update(cx, Shell::drain_completions);
                // gpui-parity Task 3: the debounced session save.
                shell.update(cx, Shell::pump_session_save);
                // panel-bands: the band state file's debounced write,
                // on the same apply point.
                shell.update(cx, |shell, _| shell.pump_panels_save());
                // gpui-tabs Task 1: the tab titles sync on the same
                // apply point — each pane's report and cwd polled,
                // re-resolved through core only on a move.
                shell.update(cx, Shell::sync_tab_titles);
                // panel-bands: the tab mirror's push, on the same
                // apply point. The fleet's ids cross to the host
                // whenever they change.
                shell.update(cx, |shell, _| shell.push_tabs_mirror());
                // tab-labels: the labels mirror's push, beside it. Each
                // labelled tab's pair crosses to the host whenever the
                // set changes, so a command run's ctx carries `label`.
                shell.update(cx, |shell, _| shell.push_tab_labels());
                // panel-verbs: the Panel mirror's push, beside it. The
                // standing Panels cross to the host whenever they change.
                shell.update(cx, |shell, _| shell.push_panels_mirror());
                // gpui-tabs Task 2: each pane's latched attention
                // signals land on the same apply point.
                shell.update(cx, Shell::poll_tab_attention);
                // gpui-status Task 1: the band's snapshot (clock
                // and segments) lands on the same apply point — the
                // render reads the stored state only.
                shell.update(cx, Shell::refresh_status_band);
                // rail-sections: the rail's two gap lines, said when
                // their lists change. Once per tick, so a burst of
                // changes costs one line. The left rail's beside them
                // (left-rail spec), on the same tick.
                shell.update(cx, |shell, _| {
                    for line in shell
                        .note_rail_sections()
                        .into_iter()
                        .chain(shell.note_left_rail_sections())
                    {
                        println!("{line}");
                    }
                });
                // panel-float: the reveal's ring ends once its instant
                // passes.
                shell.update(cx, Shell::refresh_reveal_flash);
                // gn-2: a show transition spends the missed-activity
                // news (the latches clear; the halo goes dark).
                shell.update(cx, Shell::clear_activity_on_show);
                // A shell exit closes its tab ungated — pane teardown
                // and the never-empty respawn apply here, where the
                // App context lives.
                for id in pumped.exited {
                    shell.update(cx, |shell, cx| shell.close_now(id, cx));
                }
                // The forwarded tab verbs (py-5) apply at the same
                // point — pane spawning needs the App context, and the
                // verbs' own show halves ride the window actions the
                // same funnel produces.
                for verb in pumped.tab_verbs {
                    let mut actions = Vec::new();
                    shell.update(cx, |shell, cx| shell.apply_tab_verb(verb, &mut actions, cx));
                    for action in actions {
                        apply_action(cx, &shell, action);
                    }
                }
                for action in pumped.actions {
                    apply_action(cx, &shell, action);
                }
                if pumped.quit {
                    cx.quit();
                }
                // No unconditional notify here: the tick's passes are
                // change-gated and notify on their own flips (the
                // clock and the live elapsed's seconds among them; a
                // slide the pump decided asks inside it for the frame
                // that mounts it), and the scaffold's
                // keep-frames-flowing notify made the shown surface
                // repaint ten times a second busy or idle.
            });
        }
    })
    .detach();
}

// Linux-only (macos-surface ms-2): the suite pins the layer-shell
// strategy's shell behaviors — the measuring show's pre-grant frames,
// the probe windows, the walks' evidence rows. The mac backend's own
// translation tests live beside its executor; the shell suite
// migrates target-by-target as ms-4/ms-5 verify the mac focus and
// drag paths.
#[cfg(all(test, target_os = "linux"))]
mod tests;

// The drag edge's tests, on every target. The shell suite above is
// Linux-gated (macos-surface ms-2), so the mac drag path had no
// headless coverage — and the stuck drag of 2026-11-30 lived exactly
// there: a release-only drag that still applied live, each apply
// recreating the window and losing the release. These need no live
// session: a paneless shell, the show derived through the real
// executor, and the production capture canvas. Windows joins the
// gate with the drop-down's boot seed pin (windows-surface task 3):
// the only Windows-reachable shell behavior before the walk.
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod drag_tests;
