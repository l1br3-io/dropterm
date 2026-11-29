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
use dropterm::core::config::InputMode;
use dropterm::core::config::TabTitleMode;
use dropterm::core::dbus_state::{Placement, SurfacePhase};
use dropterm::core::intent::{ExclusiveZone, KeyboardHold, SurfaceExecutor};
use dropterm::core::shell_extension;
use dropterm::core::slide::{self, SLIDE_DURATION_MS};
use dropterm::core::spawn;
use dropterm::core::status::{self, StatusInputs};
use dropterm::core::surface_lifecycle::{
    SurfaceInputs, SurfaceMachine, SurfaceState, shown_keyboard_mode,
};
use dropterm::core::tabs::{TabId, TabVerb};
use dropterm::core::transport::Verdict;
use gpui::Focusable as _;
use gpui_component::ActiveTheme as _;
use gpui_component::Root as KitRoot;
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::ContextMenuExt as _;
use notify::Watcher as _;

use crate::band::{BandMenuPick, BandView, ChipClick, ChipKey, ChipVm};
use crate::cli;
use crate::executor::{Action, GpuiExecutor};
use crate::panels::{
    BandSet, DEFAULT_RAIL_WIDTH, FieldKey, FieldPlan, LaidItem, LaidRow, OutputChannels,
    OutputSection, OverlayPanel, PanelContainer, PanelFields, PanelRail, PanelSectionVm,
    RailSectionNotices, RailSectionRef, RailSettingRow, order_rail_sections,
    plan_rail_section_move, plan_rail_section_toggle, rail_setting_rows,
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

/// The drag edge's grab strip height: the reference grab bar's own
/// `BAR_HEIGHT` — high enough to grab, thin enough to read as a
/// handle's footprint rather than chrome.
const DRAG_EDGE_PX: f32 = 8.0;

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
#[expect(
    clippy::struct_excessive_bools,
    reason = "view and machine state: each bool is its own concern (surface, focus, config, onboarding facts)"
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
    /// both key on it, at boot and on every config echo.
    mode: Verdict,
    executor: GpuiExecutor,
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
    extension_askable: bool,
    /// The wizard standing over this shell, if one does (PE2): its
    /// handle, for the one-wizard rule and the close watcher; its
    /// view, for the offers a Shell answer hands it.
    wizard: Option<(gpui::AnyWindowHandle, Entity<crate::onboarding::WizardView>)>,
    /// The pasted-images panel (py-6): the open door, the armed
    /// delete row (the single-arm seat), and the decoded thumbnails
    /// by path — the drawer's own state shape.
    /// The images panel behind its container (panel-containers PC2):
    /// the open door, the armed delete row — the model's state, the
    /// shell's transitions.
    images_panel: PanelContainer,
    /// The right edge rail (panel-containers PC3): the declared,
    /// dormant container `panel-slot` docks into — sized by the
    /// shared per-edge memory, standing only behind the config gate.
    rail: PanelContainer,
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
    /// A scheme edit awaiting the tick's apply point (the Kit's
    /// tokens and the pane's colors re-apply before the next frame).
    pending_theme: Option<ResolvedTheme>,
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
    /// The settings window's shell-owned state (settings-window
    /// SW3): open flag, page, drafts buffer, and the echo-refresh
    /// guard in one cohesive state; the Kit's stateful controls live
    /// on the window's view, whose entity the window itself owns.
    pub(crate) settings: crate::settings::SettingsState,
    /// The open Settings window's handle (settings-window SW3): one
    /// window per process, so a trigger while open switches the page
    /// and activates; every close route meets in
    /// [`Shell::settings_window_closed`] through the App's
    /// single-subscriber `on_window_closed`.
    pub(crate) settings_window: Option<gpui::AnyWindowHandle>,
    /// The close cause set before a removal (settings-window SW2's
    /// [`dropterm::core::settings::CloseCause`]): a user close
    /// returns the terminal, a supersede queues nothing. The
    /// observer consumes it; unset means the compositor's ✕ — a
    /// user close.
    pub(crate) settings_close_cause: Option<dropterm::core::settings::CloseCause>,
    /// The close watcher's subscription (settings-window SW3), held
    /// so the registration never unsubscribes.
    pub(crate) settings_close_watcher_subscription: Option<gpui::Subscription>,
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
    /// The standing dialog's dismissal payload, built at open. The
    /// pump emits it when a focus escape closes the dialog (the
    /// entity's latch path, where no sink runs), and every close
    /// clears it.
    dialog_dismiss: Option<dropterm::core::slots::SlotEvent>,
    /// A dismissed palette's departed list handle: the render's
    /// repair hands the keyboard back to the active pane while the
    /// dead handle holds it — the rename input's own repair shape.
    palette_focus_repair: Option<gpui::FocusHandle>,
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
    /// The band's font: the terminal's own resolved family (the
    /// reference band's rule — the band is the terminal speaking
    /// about itself).
    band_font: gpui::Font,
    /// The paste road's standing refusal verdict (the audit's F7):
    /// the cause and its deadline — the tick clears the chip when
    /// the 3 s window passes, a successful paste clears it early
    /// with its row.
    paste_refusal: Option<(dropterm::core::status::PasteRefusal, Instant)>,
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
    /// `sync_tab_titles` asks through it and the tick's drain lands
    /// replies through it.
    tab_chips: dropterm::core::tabs::TabTitleAsks,
    /// The tab mirror (panel-bands decision 16): the fleet's ids in
    /// strip order as they last crossed to the host, the diff the
    /// push reads. The `dropterm.tabs` verbs are judged against it.
    tabs_mirror: Vec<u32>,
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
/// right rail at the shared memory's default, and the rail state
/// fresh.
fn plugin_surfaces() -> (PanelContainer, PanelContainer, PanelRail) {
    (
        PanelContainer::Overlay(OverlayPanel::default()),
        PanelContainer::right_rail(DEFAULT_RAIL_WIDTH),
        PanelRail::default(),
    )
}

/// One laid chip as a band paints it (panel-bands): its label's runs
/// and the look its class resolves to through the engine, a `chip`
/// node, with the palette the rail resolves through. A plain-text
/// chip wears the resolved text color on its one run; a spans chip
/// keeps each span's own style, the row's way.
fn chip_vm(
    view: &str,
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
            view: view.to_owned(),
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

/// The manifest-declared commands as advertising rows, in dir order —
/// the scan's registry speaking, no interpreter (plugin-manifest).
fn declared_command_rows_of(
    manifests: &[dropterm::core::plugins_manifest::ScannedPlugin],
) -> Vec<dropterm::core::keybinds::CommandRow> {
    manifests
        .iter()
        .flat_map(|plugin| plugin.commands.iter())
        .map(|command| dropterm::core::keybinds::CommandRow {
            name: command.id.clone(),
            description: command.description.clone(),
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

    #[allow(clippy::too_many_arguments)]
    #[expect(
        clippy::too_many_lines,
        reason = "one struct literal; the boot facts ride their own helpers (plugins_boot_state)"
    )]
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
        let inputs = Self::plain_mode_inputs(mode, inputs);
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
        // The band state file is the shell's input, the Lua host's
        // dir rule: no pin reads the owner's real `panels.ron`.
        let (panels_file, panels_lines) = crate::panels::PanelsFile::load(panels_state);
        for line in &panels_lines {
            println!("dropterm: panels: {line}");
        }
        let mut bands = BandSet::declared(&plugin_manifests);
        bands.remember(panels_file);
        let manifest_rules: Vec<dropterm::core::style_engine::Rule> = plugin_manifests
            .iter()
            .flat_map(|plugin| plugin.styles.clone())
            .collect();
        let (images_panel, rail, panel_rail) = plugin_surfaces();
        Self {
            boot,
            show_open: boot,
            frames: 0,
            last_bounds: None,
            deferred_actions: Vec::new(),
            queued_verbs: Vec::new(),
            machine: SurfaceMachine::default(),
            mode,
            executor: GpuiExecutor::with_mode(mode),
            inputs,
            tabs,
            panes,
            config,
            signals_tx,
            pane_signals,
            theme,
            user_schemes,
            pending_theme: None,
            rendered_opacity,
            pending_opacity: None,
            rendered_font_family,
            pending_font_family: None,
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
            extension_askable: false,
            wizard: None,
            images_panel,
            rail,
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
                summon: load_summon_snapshot(),
                ..crate::settings::SettingsState::default()
            },
            settings_window: None,
            settings_close_cause: None,
            settings_close_watcher_subscription: None,
            settings_capture_focus: settings_focus,
            rename_focus_repair: None,
            respawn_focus_repair: None,
            palette: None,
            palette_focus_repair: None,
            dialog: None,
            dialog_focus: Vec::new(),
            dialog_focus_repair: Vec::new(),
            pending_dialog: None,
            dialog_dismiss: None,
            palette_focus: None,
            modal_focus,
            status_clock: None,
            band_font,
            paste_refusal: None,
            script_progress: None,
            was_hidden: true,
            command_timer_logged: (false, None, None),
            tab_titles,
            tab_chips: dropterm::core::tabs::TabTitleAsks::default(),
            tabs_mirror: Vec::new(),
            script_commands,
            hostname: std::fs::read_to_string("/proc/sys/kernel/hostname")
                .ok()
                .map(|host| host.trim().to_string()),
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
    pub(crate) fn is_window_mode(&self) -> bool {
        self.mode.is_window_mode()
    }

    /// The two facts a cold boot already holds about the page, as
    /// `(verdict, asked)`.
    fn shell_extension_facts(&self) -> (Verdict, bool) {
        (self.mode, self.config.gnome_extension_asked)
    }

    /// The wizard's facts, one pair per page (onboarding-wizard spec;
    /// the suggestions page's pair from onboarding-autocomplete): what
    /// a COSMIC binding summons, what the Shell said, the global
    /// `input_mode`, and the three settled flags.
    pub(crate) fn onboarding_facts(&self) -> dropterm::core::onboarding::Facts {
        dropterm::core::onboarding::Facts {
            summon_bound: !self.settings.summon.display.is_empty(),
            summon_settled: self.config.onboarding_dismissed,
            // R2: the page is askable only on a look's word in this
            // process, never on the flag — the drain records that word.
            extension_askable: self.extension_askable,
            extension_settled: self.config.gnome_extension_asked,
            // onboarding-autocomplete R5: the global mode read
            // shell-side; a profile's own pick is the profile's.
            suggestions_on: self.config.input_mode == InputMode::Rich,
            suggestions_settled: self.config.onboarding_autocomplete_settled,
        }
    }

    /// The family the terminal renders with (PA2,
    /// onboarding-autocomplete): the wizard's example line borrows it,
    /// so the sketch reads as it will at a prompt. The echo's font
    /// apply keeps it current.
    pub(crate) fn rendered_font_family(&self) -> &str {
        &self.rendered_font_family
    }

    /// Arms the wizard's extension page (onboarding-extension) and
    /// answers with the whole body of the look's thread, when this
    /// purpose needs one. A second look replaces the receiver, so an
    /// answer still in flight decides nothing.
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

    /// The standing wizard's handle, if one does (PE2): what a second
    /// opener closes.
    pub(crate) fn standing_wizard(&self) -> Option<gpui::AnyWindowHandle> {
        self.wizard.as_ref().map(|(handle, _)| *handle)
    }

    /// The standing wizard's view, if one does (PE2): the door an
    /// offer knocks on.
    pub(crate) fn wizard_view(&self) -> Option<Entity<crate::onboarding::WizardView>> {
        self.wizard.as_ref().map(|(_, view)| view.clone())
    }

    /// Records the wizard now standing (PE2). The close watcher clears
    /// the record; this sets it.
    pub(crate) fn record_wizard(
        &mut self,
        handle: gpui::AnyWindowHandle,
        view: Entity<crate::onboarding::WizardView>,
    ) {
        self.wizard = Some((handle, view));
    }

    /// Applies what the look's thread decided about the page
    /// (onboarding-extension): the thread only decides, and the
    /// decision is applied here, where a settings write and a queued
    /// window open both have the context they need.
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

    /// Publishes the config's placement for the served-state mirror,
    /// as [`Self::publish_phase`] does the phase: the mirror emits
    /// each property's `PropertiesChanged` only on a real change.
    fn publish_placement(&self) {
        let mut placement = Placement::from_config(&self.config);
        // Window mode's served pin (owner ruling, 2026-11-29): the
        // GNOME walk saw no animation, so the slide is not supported
        // there and the toggle reads off whatever the configuration
        // asks — as the app's own slide does in
        // [`Self::plain_mode_inputs`]. The extension answers a false
        // toggle with an instant show or hide, GNOME's own effect
        // skipped with it.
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
    /// spec): the rail's gate on, the view among the resolver's
    /// sections, and content to paint. The paint's own three
    /// conditions, read by the keyboard repair.
    fn view_paints(&self, view: &str) -> bool {
        self.config.panel_rail_enabled
            && order_rail_sections(
                &self.panel_rail.rail_views(),
                self.output_channels.sections(),
                self.config.panel_rail_sections.as_deref(),
            )
            .sections
            .iter()
            .any(|section| matches!(section, RailSectionRef::View(id) if *id == view))
            && self.panel_rail.has_content(view)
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

    fn pump(&mut self, cx: &mut Context<Self>) -> Pumped {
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
            self.dispatch(cx, startup, &mut actions, &mut tab_verbs);
        }
        // The startup mark (plugin-manifest spec): the first painted
        // frame's pump is the anchor — boot-to-frame milliseconds, the
        // 50 ms window's measure, sent once and in every session
        // (panel-bands decision 11 ended the plugins-dir gate on the
        // bus; the bus always stands). The mark is the host's first
        // work item, so `on_startup_finished` plugins load past this
        // point in either direction of the ruled branch.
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
        while let Ok(action) = self.verbs.try_recv() {
            self.dispatch(cx, action, &mut actions, &mut tab_verbs);
        }
        // The tray's activations (tray Task T3), drained beside the
        // verbs: each maps onto the verb queue's own action, so a
        // tray Toggle rides the debounced funnel and a tray Quit the
        // bypassing peel — one dispatch path, two arrival wires. Help
        // is not a verb: it arrives as the About window's open action,
        // applied at the tick's App-level point like every window
        // open (T4, the `apply_action` region's rule). A Toggle the
        // click's own focus loss already satisfied is swallowed
        // (only the tray's — a click on the icon unfocuses the
        // surface, a forwarded verb never does).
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
                self.dispatch(cx, verb, &mut actions, &mut tab_verbs);
            } else {
                println!(
                    "dropterm: tray help -> the about window at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                actions.push(Action::OpenAbout);
            }
        }
        self.drain_extension_page_decisions(&mut actions);
        // The window manager's close request (the plain strategy's X
        // button): the window's close hook queues it at whatever moment
        // it arrives, and it dispatches here so it rides the same
        // debounced hide funnel a forwarded `hide` does.
        for verb in std::mem::take(&mut self.queued_verbs) {
            self.dispatch(cx, verb, &mut actions, &mut tab_verbs);
        }
        // The panes' handed-up signals: one drain (repeat Hide sends
        // coalesce — a second hide on a hidden surface decides
        // nothing), the Hide actions run through the machine's hide
        // funnel exactly like the verb's.
        while let Ok(signal) = self.pane_signals.try_recv() {
            self.apply_pane_signal(signal, cx, &mut actions, &mut exited);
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
            self.measured(output, &mut actions);
        }
        // An activation loss while shown: the focus-loss decision
        // (the config gate plus the machine's focus latch), the hide
        // funnel when it fires.
        self.focus_loss_tick(&mut actions);
        // The slide clock: parking finished slides is the machine's
        // own truth (an `In` slide rides every shown surface until it
        // parks, and an unparked slide would block reshapes and drags
        // by the decision layer's own guards). The animated
        // translation of an `Out` slide is task 3's; the clock is
        // this shell's to tick.
        self.slide_park_tick(&mut actions);
        self.drag_walk_step(&mut actions);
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
        Pumped {
            actions,
            exited,
            tab_verbs,
            quit,
        }
    }

    /// One pane-signal arm of [`Shell::pump`]'s drain: the hide, the
    /// exits, and the paste family's three verdicts — the image
    /// paste's ledger row, the text paste's panel clearance, and the
    /// refusal's verdict chip.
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
                let intents = self.machine.decide_hide(self.inputs);
                self.execute_into(intents, actions);
            }
            view::PaneSignal::Show => {
                // The settings return's funnel rule (settings-window
                // SW2): `show_intent` at the tick, never through
                // `dispatch` — the sr-1 lesson: terminal effects are
                // decided at the tick's window point, and the toggle
                // debounce must not drop a return that follows a
                // summon quickly. A hidden surface starts its show, a
                // shown or measuring one is left alone (the guards
                // decide), the phase is published either way.
                println!(
                    "dropterm: pane show signal -> the show funnel at +{}ms",
                    self.boot.elapsed().as_millis()
                );
                self.show_intent(actions);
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
    fn drag_walk_step(&mut self, actions: &mut Vec<Action>) {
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
    /// machinery the walk drove.
    pub(crate) fn drag_edge_move(&mut self, pointer_y: f32, actions: &mut Vec<Action>) {
        if self.machine.drag.is_none() {
            return;
        }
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

    /// The drag edge's release — the settle: the dragged pixels
    /// quantize to a whole percent once, and a changed percent
    /// persists through the one write path (the walk logged this
    /// decision as "would persist" until the config-write slice
    /// landed; the real edge rides the slice).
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

    /// External config edits: coalesce every signaled change into one
    /// reload, recompute the decision inputs, and reshape the live
    /// surface if the geometry actually changed (the machine's own
    /// guards defer while a drag is armed or a slide animates).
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
    fn apply_config_reload(&mut self, dir: &std::path::Path, actions: &mut Vec<Action>) {
        let config = DropTermConfig::reload_from(dir, &self.config);
        // gpui-tabs Task 1: the strip's placement, border, and title
        // mode read the live config at render/sync time, so the echo
        // lands the snapshot the next frame reads.
        self.config.clone_from(config);
        // The served placement follows the config the shell now
        // holds, so `Edge` and `HAlign` reach the bus with the echo.
        self.publish_placement();
        self.note_menu_rows();
        self.settings.config_epoch += 1;
        // gpui-parity Task 1: the config echo reloads the
        // completions table on a background thread — an edited
        // `completions.toml` or the extended toggle's flip applies
        // live at the pane pass below (the libcosmic echo's own
        // re-arm).
        self.specs.arm_reload(config);
        // The theme-files rescan (F2): every echo re-reads the themes
        // dir — the themes watch and the config watch share this
        // channel — so a dropped, edited, or deleted scheme file is
        // current before the theme stage compares (and a deleted
        // worn scheme's GitHub-pair fallback re-themes through the
        // colors arm of the identity).
        self.user_schemes = dropterm::core::theme_files::load_dir(&dir.join("themes"));
        // gpui-theme Task 2: a scheme edit re-themes — resolved here,
        // applied at the tick's apply point before the next frame.
        // theme-defaults td-2: the funnel is shared with the
        // system-mode flip (a config echo and an OS flip stage the
        // same way).
        self.stage_theme_if_changed(config);
        // The live-opacity fix: an opacity edit stages the fleet
        // retune — the alpha is baked into each pane's skin at
        // spawn, so the live flip is the tick's apply point (the
        // theme's own stage/apply split).
        if config.opacity != self.rendered_opacity {
            println!(
                "dropterm: opacity {} -> {} (the panes retune on the tick)",
                self.rendered_opacity, config.opacity
            );
            self.pending_opacity = Some(config.opacity);
        }
        // The live-font fix: a font edit stages the fleet retune —
        // the family is resolved into each pane's skin and its
        // engine's host at spawn, so the live flip is the tick's
        // apply point (the theme's own stage/apply split). The raw
        // stored values compare; resolution against the held fonts
        // happens once at the apply.
        if config.font_name != self.rendered_font_family {
            println!(
                "dropterm: font {:?} -> {:?} (the panes retune on the tick)",
                self.rendered_font_family, config.font_name
            );
            self.pending_font_family = Some(config.font_name.clone());
        }
        let new_inputs = SurfaceInputs::from_config(config);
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
        let mut new_inputs = new_inputs;
        // The plain strategy's slide-less patch, re-applied (the
        // constructor's own comment): `from_config` reads the user's
        // toggle back in, and it stays moot in this mode.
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
            self.pending_theme = Some(resolved);
        }
    }

    /// The tick's theme apply point (gpui-theme Task 2): the Kit's
    /// tokens and the pane's colors from one resolution, applied here
    /// where the App context lives — before the frame the tick's own
    /// notify asks for, so a scheme edit lands without a restart.
    fn apply_pending_theme(&mut self, cx: &mut Context<Self>) {
        let Some(theme) = self.pending_theme.take() else {
            return;
        };
        apply_resolved_theme(cx, &theme);
        // Every pane re-themes on the same resolution (gpui-tabs: the
        // panes are a fleet now).
        for pane in self.panes.values() {
            pane.update(cx, |pane, cx| pane.retheme(&theme.colors, cx));
        }
    }

    /// The tick's opacity apply point (the live-opacity fix): every
    /// pane's skin retunes before the next frame, so a drawer slider
    /// or a hand edit lands on the running terminal without a
    /// restart. Idempotent for panes that already carry the value (a
    /// tab spawned between the echo and this pass read the rewritten
    /// config at its own boot).
    fn apply_pending_opacity(&mut self, cx: &mut Context<Self>) {
        let Some(opacity) = self.pending_opacity.take() else {
            return;
        };
        for pane in self.panes.values() {
            pane.update(cx, |pane, cx| pane.set_opacity(opacity, cx));
        }
        self.rendered_opacity = opacity;
    }

    /// The tick's font apply point (the live-font fix): the staged
    /// `font_name` resolves against the held fonts once, then every
    /// pane's skin and engine and the band's font retune before the
    /// next frame — a drawer picker pick or a hand edit lands on the
    /// running terminal without a restart. Idempotent for panes that
    /// already carry the resolution (a tab spawned between the echo
    /// and this pass read the rewritten config at its own boot; the
    /// engine's change gate skips the re-measure).
    fn apply_pending_font(&mut self, cx: &mut Context<Self>) {
        let Some(configured) = self.pending_font_family.take() else {
            return;
        };
        let wanted = configured.trim();
        let family = crate::terminal::host::resolve_family(
            cx.text_system(),
            (!wanted.is_empty()).then_some(wanted),
        );
        for pane in self.panes.values() {
            pane.update(cx, |pane, cx| pane.set_font_family(&family, cx));
        }
        self.band_font.family = family.into();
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
                ))
            })
            .collect();
        let snapshots: Vec<dropterm::core::session::TabSnapshot<'_>> = collected
            .iter()
            .map(
                |(title, title_override, pinned, cwd, shell, profile, ephemeral)| {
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
    /// to every pane through the live options pass — the loading row
    /// the menu carried clears, and the specs tier answers from the
    /// next typed prefix.
    fn drain_completions(&mut self, cx: &mut Context<Self>) {
        if let Some(table) = self.specs.drain() {
            println!(
                "dropterm: completions table loaded ({} command(s)) -> every pane",
                table.len()
            );
            for pane in self.panes.values() {
                let options = crate::terminal::suggest::pane_options(&self.config, Some(&table));
                pane.update(cx, |pane, cx| pane.apply_options(options, cx));
            }
        }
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
                        // The supersede rides ahead of the show, the
                        // same batch rule `show_intent` runs (SW4);
                        // coexist skips it — the summon leaves the
                        // window standing.
                        if self.settings_window.is_some() && !self.config.settings_coexist {
                            actions.push(Action::CloseSettingsWindow);
                        }
                        let intents = self.machine.decide_show(self.inputs);
                        self.execute_into(intents, actions);
                    }
                    SurfaceState::Hiding(handle) => {
                        // Mid-slide reversal: the supersede rides
                        // ahead, the same batch rule (SW4); the
                        // coexist skip is `show_intent`'s.
                        if self.settings_window.is_some() && !self.config.settings_coexist {
                            actions.push(Action::CloseSettingsWindow);
                        }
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
                self.show_intent(actions);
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

    /// The show half every tab-facing verb rides (the libcosmic
    /// `show_intent_surface`): show-from-hidden, a mid-slide-out
    /// reversal on the live surface, and nothing while already on its
    /// way — the machine's own guards decide.
    fn show_intent(&mut self, actions: &mut Vec<Action>) {
        // The exclusive pair's other half (settings-window SW4): a
        // show request while the window stands supersedes it — the
        // close rides ahead of the surface's own actions in the same
        // batch, and the superseded close queues no return. Coexist
        // skips the supersede: both windows stand together.
        if self.settings_window.is_some() && !self.config.settings_coexist {
            actions.push(Action::CloseSettingsWindow);
        }
        match self.machine.state {
            SurfaceState::Hidden => {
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

/// The windows' close watcher (settings-window SW3; the wizard's
/// record rides the same dispatcher, PE2): the App's
/// single-subscriber `on_window_closed` slot, so any later
/// window-close need must go through this dispatcher. The resets run
/// here — App level, no shell update on the stack — because
/// `remove_window` fired them. Registered once at boot; the test
/// scaffold registers the same watcher.
pub(crate) fn register_settings_close_watcher(cx: &mut App, shell: &Entity<Shell>) {
    let owned = shell.clone();
    let watcher = cx.on_window_closed(move |cx, id| {
        let is_settings = matches!(
            owned.read(cx).settings_window,
            Some(handle) if handle.window_id() == id
        );
        let is_wizard = matches!(
            owned.read(cx).wizard,
            Some((handle, _)) if handle.window_id() == id
        );
        if is_settings {
            owned.update(cx, Shell::settings_window_closed);
        }
        if is_wizard {
            owned.update(cx, |shell, _| shell.wizard = None);
        }
    });
    // The subscription unsubscribes on drop, so it lives on the shell
    // for the app's lifetime.
    shell.update(cx, |shell, _| {
        shell.settings_close_watcher_subscription = Some(watcher);
    });
}

/// The plain strategy's close hook: the window manager's close request
/// (the frame's X button, alt-F4) queues a hide and is refused, so GPUI
/// never destroys the window on its own. The hide then rides the one
/// path every hide rides, which keeps the machine, the published phase,
/// and the executor's registry truthful. A destroy-first close would
/// leave the machine `Shown` over no window, and `--is-visible` would
/// answer true with nothing on screen. `Window::on_window_should_close`
/// is the public hook at the pin; the `on_window_closed` observer slot
/// takes one subscriber, and the Settings dispatcher owns it. A shell
/// that is already gone cannot queue the hide, and then the window is
/// allowed to close.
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
/// neutral vocabulary onto the verb queue's own actions — Help maps
/// to nothing yet, because the shipped menu carries no Help item
/// until its About window lands (T4; no dead menu item, no phantom
/// verb).
fn tray_verb(action: crate::tray::TrayAction) -> Option<cli::Action> {
    match action {
        crate::tray::TrayAction::Toggle => Some(cli::Action::Toggle),
        crate::tray::TrayAction::Quit => Some(cli::Action::Quit),
        crate::tray::TrayAction::About => None,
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
        // over no window once the user clicked it.
        if shell.read(cx).mode.hides_on_window_close() {
            register_window_close_hook(window, cx, shell);
        }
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
/// synchronously, so no shell update may be on the stack.
#[expect(
    clippy::too_many_lines,
    reason = "the tick's whole apply surface — one arm per window action, the walks read them in order"
)]
fn apply_action(cx: &mut App, shell: &Entity<Shell>, action: Action) {
    match action {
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
        Action::CloseSettingsWindow => {
            // The supersede (settings-window SW4): the cause in one
            // short shell update, the removal at App level — the
            // observer's reset runs with no borrow on the stack, and
            // the `Superseded` cause queues no return.
            if let Some(handle) = shell.read(cx).settings_window {
                shell.update(cx, |shell, _| {
                    shell.settings_close_cause =
                        Some(dropterm::core::settings::CloseCause::Superseded);
                });
                let _ = handle.update(cx, |_, window, _| window.remove_window());
                println!(
                    "dropterm: settings window superseded by the show at +{}ms",
                    shell.read(cx).boot.elapsed().as_millis()
                );
            }
        }
        Action::OfferExtensionPage => {
            // The wizard's extension page (onboarding-extension R6):
            // the standing view decides under the cursor rule, and the
            // join's line reads here, at the App-level apply point.
            let facts = shell.read(cx).onboarding_facts();
            match shell.read(cx).wizard_view() {
                Some(view) => {
                    if view.update(cx, |view, cx| {
                        view.offer(dropterm::core::onboarding::Page::GnomeExtension, facts, cx)
                    }) {
                        println!("dropterm: setup wizard: the extension page joined");
                    }
                }
                // The boot's offer, with no wizard standing, opens the
                // wizard on the page — or on the summon page, when that
                // one is still owed and comes first in the walk. The
                // line names the page that actually opened; the walks
                // grep it.
                None => {
                    if let Some((_, view)) = crate::onboarding::open_onboarding(
                        cx,
                        shell,
                        crate::onboarding::Origin::FirstRun,
                    ) {
                        if view.read(cx).current_page()
                            == Some(dropterm::core::onboarding::Page::GnomeExtension)
                        {
                            println!("dropterm: setup wizard: opened on the extension page");
                        } else {
                            println!("dropterm: setup wizard: opened");
                        }
                    }
                }
            }
        }
        Action::OpenAbout => {
            // The tray's Help (tray Task T4): the About window, opened
            // here like every window — never inside a shell update. A
            // failed open logs and the daemon runs on; `QuitMode::
            // Explicit` means closing the window can never quit it
            // either.
            if crate::tray::open_about(cx).is_some() {
                println!(
                    "dropterm: about window opened at +{}ms",
                    shell.read(cx).boot.elapsed().as_millis()
                );
            }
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
            MoveDirection, activate_index_target, activate_last_target, cycle_next, cycle_prev,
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
                if let Some(index) = activate_index_target(len, usize::from(*slot))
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
                    Shell::open_settings_window(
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
        let mut extra = dropterm::core::palette::band_rows(self.bands.ids(), custom_binds);
        extra.extend(
            self.script_commands
                .iter()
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
        let fallback = alacritty_terminal::vte::ansi::Rgb { r: 0, g: 0, b: 0 };
        let pane_background =
            colors[alacritty_terminal::vte::ansi::NamedColor::Background].unwrap_or(fallback);
        let (_, fg) = tab_bar::strip_pair(Some(pane_background));
        let bg = tab_bar::hsla(pane_background.r, pane_background.g, pane_background.b);
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, bg);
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
    /// shape): where the keyboard returns is the target, the active
    /// pane's handle. The slot drops once anything else holds the
    /// keyboard.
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
                if let Some(pane) = self.active_pane() {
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
                let Some(id) = self.tabs.active_id() else {
                    return;
                };
                self.shell_verb(&action, id, window, cx);
            }
            Route::CloseSweep(sweep) => {
                // The tab menu's sweep keyed on the active tab, every
                // target through the gated front door.
                let Some(id) = self.tabs.active_id() else {
                    return;
                };
                for target in self.tabs.close_sweep(id, sweep) {
                    self.request_close(target, window, cx);
                }
            }
            Route::NewProfileTab(index) => self.open_profile_tab(index, cx),
            Route::SwitchProfile(index) => {
                if let Some(id) = self.tabs.active_id() {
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
                    Shell::open_settings_window(&shell, page, cx);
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
                // spec): fire-and-forget `RunCommand`, the active
                // pane's id the handler's ctx. A paneless session has
                // no tab to hand the handler — one line, the pick
                // dropped (the stale-pick drop's own culture).
                let Some(id) = self.tabs.active_id() else {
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
        if tab_bar::confirm_needed(self.config.close_confirmation_enabled, running) {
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
    /// bar's own routing). Below two tabs there is no row to host
    /// the input (panel-bands ruling 23): a swallowed no-op.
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
    /// the row vanished with a single tab left. Runs on the tick's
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
    /// read off the click — and, second, the listed addresses nothing
    /// declares.
    fn menu_entries(
        &self,
        site: &dropterm::core::context_menu::MenuSite,
    ) -> (Vec<dropterm::core::context_menu::MenuEntry>, Vec<String>) {
        dropterm::core::context_menu::compose_menu(
            &self.config.profiles,
            &self.plugin_manifests,
            self.config.context_menu_rows.as_deref(),
            site,
        )
    }

    /// The menu rows the user's list names that no plugin declares
    /// (context-menu-rows): one quiet line at each of the two moments
    /// that reveal one, the rescan and the config echo. Nothing missing
    /// is silent.
    fn note_menu_rows(&self) {
        let (_, undeclared) = self.menu_entries(&dropterm::core::context_menu::MenuSite::default());
        if !undeclared.is_empty() {
            println!("dropterm: plugins: menu rows configured but not declared: {undeclared:?}");
        }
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
        use crate::context_menu::{PickRoute, ShellPick};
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

    /// The one path every keybinds write takes: persist the whole
    /// `custom_key_binds` map, the echo drives the apply.
    fn write_keybinds(&mut self, write: &dropterm::core::settings::KeybindsWrite) {
        println!(
            "dropterm: keybinds write ({} custom entr{}) at +{}ms",
            write.0.len(),
            if write.0.len() == 1 { "y" } else { "ies" },
            self.boot.elapsed().as_millis()
        );
        if let Err(err) = write.persist(&dropterm::core::config::store::store_dir()) {
            eprintln!("dropterm: failed to persist keybinds write: {err}");
        }
    }

    /// The Keybindings page's gestures (the libcosmic arms' rules):
    /// arm a row's capture (clearing any standing conflict), disarm,
    /// revert a row's custom entry (its defaults come back on the
    /// echo), and buffer the search box.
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
        self.settings.keybind_capture = None;
        // The keyboard returns to the active pane (the modal repair's
        // rule).
        if let Some(pane) = self.active_pane() {
            pane.read(cx).focus_handle().focus(window, cx);
        }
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
            println!("dropterm: keybind capture canceled");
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
        match dropterm::core::keybinds::capture_verdict(
            &id,
            &binding,
            &self.config.custom_key_binds,
            &self.script_commands,
        ) {
            dropterm::core::keybinds::CaptureVerdict::Commit => {
                let write = dropterm::core::keybinds::with_custom_binding(
                    &self.config.custom_key_binds,
                    &id,
                    binding.clone(),
                );
                self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write));
                println!(
                    "dropterm: keybind captured for {id}: {}",
                    dropterm::core::keybinds::binding_display(&binding)
                );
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
            dropterm::core::keybinds::without_custom_binding(&self.config.custom_key_binds, id);
        self.write_keybinds(&dropterm::core::settings::KeybindsWrite(write));
        println!("dropterm: keybind reverted for {id}");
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
            cli::Action::SelectTab { index } => self.select_remote_tab(index, actions),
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
        self.show_intent(actions);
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
        if tab_bar::confirm_needed(self.config.close_confirmation_enabled, running) {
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
    fn select_remote_tab(&mut self, one_based: usize, actions: &mut Vec<Action>) {
        match dropterm::core::tabs::select_tab_target(self.tabs.records().len(), one_based) {
            Some(index) => {
                let id = self.tabs.records()[index].id;
                if self.tabs.select(id) {
                    println!(
                        "dropterm: select-tab {one_based} -> {id:?} at +{}ms",
                        self.boot.elapsed().as_millis()
                    );
                }
                self.show_intent(actions);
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
        self.show_intent(actions);
    }

    /// The remote `switch-profile-tab`: the name resolves exactly and
    /// case-sensitively against the live config, the target like
    /// every remote tab verb's; the respawn rides the shared in-place
    /// body. Unresolvable inputs warn and edit nothing — unlike
    /// duplicate-tab there is no sensible bare fallback — while the
    /// surface half still shows.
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
            self.show_intent(actions);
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
            self.show_intent(actions);
            return;
        };
        let id = self.tabs.records()[target].id;
        self.switch_tab_profile(id, profile_index, cx);
        self.show_intent(actions);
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

    /// The one settings trigger (settings-window SW3): the verb, the
    /// gear, the context menu's row, the palette's route — every
    /// open lands here. Opens exactly one window at the requested
    /// page (Appearance when none names one), queues the drop-down's
    /// explicit hide in both `hide_on_focus_loss` modes (plan
    /// amendment 2 — the handoff nobody has walked never gates the
    /// hide), and stores the handle. A trigger while open switches
    /// the page and activates the window instead — the one-window
    /// branch for correctness, never a documented gesture. Call at
    /// App level (the gc2 walk's rule: the window's build reads the
    /// shell); a caller living inside a shell update defers first
    /// (`Window::defer`), the same contract the old toggle routine
    /// set.
    pub(crate) fn open_settings_window(
        shell: &Entity<Shell>,
        page: dropterm::core::settings::SettingsPage,
        cx: &mut App,
    ) {
        if let Some(handle) = shell.read(cx).settings_window {
            // One window per process: the page swaps in place and
            // the window asks for focus.
            shell.update(cx, |shell, cx| {
                shell.set_settings_page(page, cx);
                println!(
                    "dropterm: settings window page -> {page:?} at +{}ms",
                    shell.boot.elapsed().as_millis()
                );
                cx.notify();
            });
            if let Err(err) = handle.update(cx, |_, window, _| window.activate_window()) {
                eprintln!("dropterm: settings window activate failed: {err:?}");
            }
            return;
        }
        shell.update(cx, |shell, cx| {
            // The press commits an open rename first, exactly like
            // the reference bar's corner affordances.
            shell.commit_open_rename(cx);
            shell.settings.open = true;
            shell.settings.page = page;
            // The exclusive pair's open half (settings-window SW4,
            // the coexist sever): the explicit hide rides the
            // pane-signal funnel in both `hide_on_focus_loss` modes
            // (plan amendment 2) — idempotent where the focus handoff
            // also fires, decisive where it never does. `settings_coexist`
            // skips it: the window opens over whatever the drop-down
            // is doing, and the flag records what this open did, so
            // the close restores only what it hid (the flip can land
            // mid-open through this very window).
            let coexist = shell.config.settings_coexist;
            shell.settings.hid_terminal = !coexist;
            if !coexist && let Err(err) = shell.signals_tx.send(view::PaneSignal::Hide) {
                println!("dropterm: settings hide signal failed: {err}");
            }
            println!(
                "dropterm: settings window opening at {page:?} at +{}ms{}",
                shell.boot.elapsed().as_millis(),
                if coexist {
                    " (coexist: the surface stands)"
                } else {
                    " (the surface hides)"
                },
            );
            cx.notify();
        });
        // The settings chord inside the window binds at open (SW3):
        // the action's effective chord — a custom override included —
        // answers to the same press the pane's own map does. A rebind
        // during one open applies at the next (the newest binding
        // wins in gpui; the plan owns the trade).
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
        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                origin: gpui::point(gpui::px(0.), gpui::px(0.)),
                size: gpui::size(gpui::px(960.), gpui::px(720.)),
            })),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Settings - DropTerm".into()),
                ..Default::default()
            }),
            window_min_size: Some(gpui::size(gpui::px(640.), gpui::px(420.))),
            is_resizable: true,
            app_id: Some(dropterm::core::APP_ID.to_string()),
            kind: gpui::WindowKind::Normal,
            ..Default::default()
        };
        match cx.open_window(options, |window, cx| {
            let view = crate::settings::SettingsWindow::new(shell.clone(), window, cx);
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        }) {
            Ok(window) => {
                let any: gpui::AnyWindowHandle = window.into();
                shell.update(cx, |shell, _| {
                    shell.settings_window = Some(any);
                });
                // The key context needs a focused element within the
                // window (the palette's own open shape): the capture
                // handle takes the keyboard at open, so Escape and the
                // chord resolve in here and the capture's hand-off has
                // a seat to leave from.
                let _ = any.update(cx, |_, window, cx| {
                    let capture = shell.read(cx).settings_capture_focus.clone();
                    capture.focus(window, cx);
                });
                println!(
                    "dropterm: settings window opened at {page:?} at +{}ms",
                    shell.read(cx).boot.elapsed().as_millis()
                );
            }
            Err(err) => {
                eprintln!("dropterm: settings window open failed: {err:?}");
                shell.update(cx, |shell, cx| {
                    shell.settings.open = false;
                    shell.settings.hid_terminal = false;
                    cx.notify();
                });
            }
        }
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

    /// Every close route's landing (settings-window SW3): the
    /// observer fired for the Settings window's removal — the ✕, the
    /// Escape, the chord, `remove_window`, the compositor all meet
    /// here. The handle clears, the open flag drops, the buffer and
    /// the per-open page state reset (the reopen-fresh rule), and a
    /// user close queues the drop-down's return through the
    /// pane-signal funnel — but only when this open hid it
    /// ([`Self::settings_hid_terminal`], the coexist sever: an open
    /// that never hid restores nothing — SW2's
    /// [`dropterm::core::settings::terminal_effect`], the cause the
    /// remover set, unset meaning the compositor's ✕: a user close).
    pub(crate) fn settings_window_closed(&mut self, cx: &mut Context<Self>) {
        let cause = self
            .settings_close_cause
            .take()
            .unwrap_or(dropterm::core::settings::CloseCause::User);
        let hid = std::mem::take(&mut self.settings.hid_terminal);
        self.settings_window = None;
        self.settings.open = false;
        self.settings.buffer.clear();
        self.settings.keybind_search.clear();
        self.settings.keybind_capture = None;
        self.settings.keybind_conflict = None;
        // The search rides the same reopen-fresh rule (settings-search
        // SS2): query, origin, and pick drop with the window.
        self.settings.search.clear();
        self.settings.search_origin = dropterm::core::settings::SettingsPage::Appearance;
        self.settings.search_picked = None;
        self.settings.pending_reverts.clear();
        self.settings.profile_selection = None;
        self.settings.profile_draft = None;
        self.settings.profile_delete_armed = None;
        if hid
            && dropterm::core::settings::terminal_effect(cause)
                == dropterm::core::settings::TerminalEffect::Return
            && let Err(err) = self.signals_tx.send(view::PaneSignal::Show)
        {
            println!("dropterm: settings return signal failed: {err}");
        }
        println!(
            "dropterm: settings window closed ({cause:?}) at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// The one write path every drawer commit rides (the libcosmic
    /// `write_config`'s discipline): clamp, persist through the
    /// store, and let the watcher's echo drive every apply — the
    /// drawer never applies anything itself, and drawer writes and
    /// hand edits remain one event stream. The rail's keys are the one
    /// exception (rail-settings spec): a write to one of them lands on
    /// the running config at once, because the echo drops the signal
    /// of a write that lands inside its quiet window.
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
    }

    /// One title sync (the tick's apply point): each pane's polled
    /// OSC 0/2 report and cwd read are latched on its record. The
    /// report is the ask's material and never a title's (panel-bands
    /// ruling 33: a tab is `Terminal N` unless a plugin names it), so
    /// the pass retitles nothing itself. The same pass gathers the
    /// ask material, every tab's row (its latched report, folder, and
    /// profile name), and asks through the Lua host for each provider
    /// with tabs due: the title provider's for the due rows, the
    /// strip's decoration source's for the whole list (panel-bands
    /// decision 13). Change-gated, never a per-tick ask, and nobody
    /// is asked with no provider known (tab-titles spec).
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
        // The decoration source receives the whole list whenever its
        // gate fires, so the due rows are the gate's word alone.
        if let Some((token, _)) = self.tab_chips.ask_due(&rows) {
            self.lua_host
                .send(dropterm::core::lua_host::HostCommand::QueryTabChips { token, tabs: rows });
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
                    self.config.bell_notification_enabled,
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

    /// The bands the column lays (panel-bands): the set's bands that
    /// stand, each at its resolved edge. A band stands on content:
    /// the strip band by its own rule, two tabs or one docked view
    /// (decision 2); the chips band on the shell's own chips or a
    /// seated view (decision 8); every other band on a seated view.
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
    /// 8): a progress item, or a paste's refusal still in its window.
    fn has_native_chips(&self) -> bool {
        self.script_progress.is_some() || self.paste_refusal.is_some()
    }

    /// The standing bands' elements (panel-bands), in declaration
    /// order, each under its band's id: the column's rows take theirs
    /// by name. A chips band is the chips of the shell's own and of
    /// its seated views in registration order; the strip band is the
    /// band's frame around the tab section. A band's fit width is its
    /// own laid width as its last frame recorded it; until a frame
    /// lands the window's bounds stand in.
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
        let shell = cx.entity();
        // The engine is borrowed off its own handle, so the closure
        // below can still reach the shell's other fields.
        let engine = Rc::clone(&self.style_engine);
        let engine = engine.borrow();
        standing
            .into_iter()
            .map(|(id, edge, height_px)| {
                // The band's controls, the same for every band: the
                // handle's drag and the menu's picks.
                let shell_for_resize = shell.clone();
                let on_resize = move |id: &str, height: f32, _window: &mut Window, cx: &mut App| {
                    shell_for_resize.update(cx, |shell, cx| shell.band_resized(id, height, cx));
                };
                let shell_for_menu = shell.clone();
                let on_menu_pick =
                    move |id: &str, pick: BandMenuPick, _window: &mut Window, cx: &mut App| {
                        Self::band_menu_pick(&shell_for_menu, id, pick, cx);
                    };
                if id == dropterm::core::plugins_manifest::SHELL_BAND_ID {
                    let section = self.strip_section(strip, fg, &engine, &palette, cx);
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
                let laid = self
                    .band_widths
                    .entry(id.clone())
                    .or_insert_with(|| Rc::new(Cell::new(0.0)))
                    .clone();
                let width = if laid.get() > 0.0 {
                    laid.get()
                } else {
                    window_width
                };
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
                .on_resize(on_resize)
                .on_menu_pick(on_menu_pick)
                .on_press(move |key, click, _window, cx| {
                    shell_for_press.update(cx, |shell, cx| shell.band_chip_pressed(key, click, cx));
                });
                (id, band.into_any_element())
            })
            .collect()
    }

    /// The strip band's section (panel-bands decision 12): the tab
    /// strip, with the chips of the views docked in the band in its
    /// slot after the last tab row. The band's frame around it is the
    /// caller's: the section owns its rows alone.
    fn strip_section(
        &self,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
        engine: &dropterm::core::style_engine::StyleSet,
        palette: &crate::band::ScriptPalette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let chips = self.band_chips(
            dropterm::core::plugins_manifest::SHELL_BAND_ID,
            engine,
            palette,
            fg,
        );
        let copied = self.copied_among(&chips);
        let shell_for_press = cx.entity();
        let on_press: Rc<crate::band::ChipPressFn> = Rc::new(move |key, click, _window, cx| {
            shell_for_press.update(cx, |shell, cx| shell.band_chip_pressed(key, click, cx));
        });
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
        self.tab_strip(cx, strip, fg)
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
                view: SHELL_CHIPS.to_owned(),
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
        self.panel_rail
            .band_views(band)
            .into_iter()
            .filter_map(|view| {
                let section = self
                    .panel_rail
                    .sections_laid(engine)
                    .into_iter()
                    .find(|section| section.id == view.id)?;
                Some(section.rows.into_iter().filter_map(|item| match item {
                    LaidItem::Chip(chip) => Some(chip_vm(&view.id, &chip, engine, palette, fg)),
                    _ => None,
                }))
            })
            .flatten()
            .collect()
    }

    /// A chip's click in a band (panel-bands decision 7): `copy`
    /// writes the clipboard, `action` runs its host verb, and a chip
    /// with neither reaches its view's owning plugin alone. The first
    /// two send nothing to Lua.
    fn band_chip_pressed(&mut self, key: &ChipKey, click: &ChipClick, cx: &mut Context<Self>) {
        match click {
            ChipClick::Copy(payload) => self.chip_copy(key, payload, cx),
            ChipClick::Action(dropterm::core::slots::ChipAction::ScrollToBottom) => {
                self.scroll_active_to_bottom(cx);
            }
            ChipClick::Press => self.lua_host.panel_chip(&key.view, &key.chip),
            // The progress chip's click forks on the standing item
            // (panel-bands decision 8): the cancel intent while the
            // item is cancellable, and the copy otherwise.
            ChipClick::Progress => {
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
            ChipClick::Inert => {}
        }
    }

    /// A chip's copy (panel-bands decision 7): the clipboard write
    /// and the `✓` flash.
    fn chip_copy(&mut self, key: &ChipKey, payload: &str, cx: &mut Context<Self>) {
        println!(
            "dropterm: band chip copy {}.{} ({} bytes) at +{}ms",
            key.view,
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
        // The column is the window's height; with no window bounds
        // yet, the clamp has no cap.
        let column_px = self
            .last_bounds
            .map_or(u32::MAX, |bounds| px_height(f32::from(bounds.size.height)));
        let Some(band) = self.bands.get_mut(id) else {
            return;
        };
        band.resize(px_height(height), column_px);
        self.bands_changed(BANDS_WRITE_DEBOUNCE);
        cx.notify();
    }

    /// A press on a row of a band's menu (panel-bands ruling 30), at
    /// the App level: the Settings door opens a window, which no
    /// shell update may wrap, the way the strip's gear does it. Every
    /// other pick lands in the shell.
    fn band_menu_pick(shell: &Entity<Self>, id: &str, pick: BandMenuPick, cx: &mut App) {
        if pick == BandMenuPick::Settings {
            Self::open_settings_window(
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
    pub(crate) fn pump_bands_save(&mut self) {
        if let Some(due) = self.bands_due
            && Instant::now() >= due
        {
            self.bands_due = None;
            self.write_bands_state();
        }
    }

    /// The band state file, written whole and atomically (panel-bands
    /// spec): every band as it stands and the entries nothing
    /// declares. A failed write costs one line and leaves the old
    /// file; the next change tries again.
    fn write_bands_state(&self) {
        let text = self.bands.to_file().encode();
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
                crate::terminal::clipboard::copy_image_file(path);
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
        // The rail's gap lines wait for this report (rail-sections
        // spec). It latches before the early return, so a first
        // report of no views counts.
        self.rail_section_notices.note_registry_report();
        if views == self.panel_views {
            return;
        }
        let ids: Vec<&str> = views.iter().map(|row| row.id.as_str()).collect();
        println!(
            "dropterm: plugins: panel views {ids:?} at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.panel_views.clone_from(&views);
        self.panel_rail.note_views(views);
        self.close_dialog(cx);
        cx.notify();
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

    /// The Side panel page's rows (rail-settings spec): one read of
    /// the running list, the registry's views, and the open channels.
    /// Nothing is stored: the page rebuilds the rows on every render
    /// and every press, so a second copy can never go stale.
    pub(crate) fn rail_setting_rows(&self) -> Vec<RailSettingRow> {
        let views = self.panel_rail.rail_views();
        rail_setting_rows(
            self.config.panel_rail_sections.as_deref(),
            &views,
            self.output_channels.sections(),
        )
    }

    /// One press of a row's toggle on the Side panel page
    /// (rail-settings spec): the plan is drawn against the live rows,
    /// by address, and written through the one settings write path,
    /// which lands it on the running config at once. A press that
    /// changes nothing writes nothing.
    pub(crate) fn rail_section_toggle(
        &mut self,
        address: &str,
        ticked: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(list) = plan_rail_section_toggle(&self.rail_setting_rows(), address, ticked) {
            self.write_settings(&dropterm::core::settings::PlannedWrite::PanelRailSections(
                list,
            ));
        }
        cx.notify();
    }

    /// One press of a row's Up or Down on the Side panel page
    /// (rail-settings spec): the toggle's own shape over the move
    /// planner.
    pub(crate) fn rail_section_move(
        &mut self,
        address: &str,
        direction: dropterm::core::settings::ReorderDirection,
        cx: &mut Context<Self>,
    ) {
        if let Some(list) = plan_rail_section_move(&self.rail_setting_rows(), address, direction) {
            self.write_settings(&dropterm::core::settings::PlannedWrite::PanelRailSections(
                list,
            ));
        }
        cx.notify();
    }

    /// One channel's open (output-channels spec): the seat is taken
    /// — idempotent, the store's own rule — and the log lines the
    /// open costs come back for the drain to print: the creation
    /// line, on the seat's first open only, and — once per session —
    /// the notice that the rail's gate is off, since a section may
    /// stand where nothing shows it.
    fn open_output_channel(&mut self, plugin: &str, name: &str) -> Vec<String> {
        let mut lines = Vec::new();
        if self.output_channels.open(plugin, name) {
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
                dropterm::core::lua_host::HostEvent::OutputOpen { plugin, name } => {
                    let lines = self.open_output_channel(&plugin, &name);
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
                dropterm::core::lua_host::HostEvent::TabChipsProvider { present } => {
                    self.tab_chips.note_provider(present);
                }
                dropterm::core::lua_host::HostEvent::TabChips {
                    token,
                    stale,
                    values,
                } => self.land_tab_chips(token, stale, values, cx),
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
    fn tab_strip(
        &self,
        cx: &mut Context<Self>,
        strip: gpui::Hsla,
        fg: gpui::Hsla,
    ) -> tab_bar::TabBarView {
        let shell = cx.entity();
        // The strip's palette beside the band's (SE3): same scheme,
        // the strip's own fg and background — one color source.
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        let bg = resolve_theme(&self.config, &self.user_schemes).colors
            [alacritty_terminal::vte::ansi::NamedColor::Background]
            .map_or(strip, |rgb| tab_bar::hsla(rgb.r, rgb.g, rgb.b));
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, bg);
        let bar = tab_bar::TabBarView::new(self.tabs.rows(), strip, fg)
            .styled(std::rc::Rc::clone(&self.style_engine), palette)
            .on_select({
                let shell = shell.clone();
                move |id, _window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.select_tab(id, cx));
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
            .on_move({
                let shell = shell.clone();
                move |dragged, to, _window, cx: &mut App| {
                    shell.update(cx, |shell, cx| shell.tab_moved(dragged, to, cx));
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
            .on_settings({
                let shell = shell.clone();
                move |_window: &mut gpui::Window, cx: &mut App| {
                    Self::open_settings_window(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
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
    fn drag_edge_strip(cx: &mut Context<Self>, strip: gpui::Hsla) -> gpui::AnyElement {
        let shell = cx.entity();
        gpui::div()
            .w_full()
            .flex_none()
            .h(gpui::px(DRAG_EDGE_PX))
            .bg(strip)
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
    /// — the reference bar's own capture shape.
    fn drag_capture(cx: &mut Context<Self>) -> gpui::AnyElement {
        let move_shell = cx.entity();
        let up_shell = move_shell.clone();
        gpui::canvas(
            move |_, _, _| (),
            move |_, (), window: &mut Window, _: &mut App| {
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
                        let (armed, ms) = {
                            let shell = move_shell.read(cx);
                            (
                                shell.machine.drag.is_some(),
                                shell.boot.elapsed().as_millis(),
                            )
                        };
                        if !armed {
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
                            shell.drag_edge_move(event.position.y.as_f32(), actions);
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
                        if up_shell.read(cx).machine.drag.is_some() {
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
                    Self::open_settings_window(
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
                let (entries, _) = menu_shell.read_with(cx, |shell, _| shell.menu_entries(&site));
                crate::context_menu::build_menu(
                    menu,
                    &entries,
                    &site,
                    &menu_profiles,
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

    /// The rail's mount decision (panel-containers PC3): gate-off
    /// passes the column through byte-identically (the composition
    /// pin's law); gate-on lays the column beside the empty rail at
    /// the rail's remembered width. The rail is shell chrome — the
    /// hairline the column already carries stays on the column. The
    /// rail's sections lay in the order [`order_rail_sections`]
    /// resolves (rail-sections spec): this paints what it returns and
    /// builds no order of its own.
    #[expect(
        clippy::too_many_lines,
        reason = "the rail's whole mount: the roots' resolves, the sections, the row painter's flip — one column"
    )]
    fn rail_column(&self, column: impl gpui::IntoElement, cx: &Context<Self>) -> gpui::AnyElement {
        if !self.config.panel_rail_enabled {
            return column.into_any_element();
        }
        let PanelContainer::Edge(rail) = &self.rail else {
            return column.into_any_element();
        };
        let theme = cx.theme();
        // The rail's rules resolve through the standing palette (SE4):
        // the scheme words the declarations carry, one color source
        // with the band's. Unset values leave today's look.
        let colors = resolve_theme(&self.config, &self.user_schemes).colors;
        let scheme_pair = tab_bar::strip_pair(None);
        let palette = crate::band::ScriptPalette::resolve(&colors, scheme_pair.0, scheme_pair.1);
        let engine = self.style_engine.borrow();
        let paint = |value: Option<&dropterm::core::slots::SlotColor>| match value {
            Some(dropterm::core::slots::SlotColor::Token(token)) => palette.color(token),
            Some(dropterm::core::slots::SlotColor::Hex(hex)) => crate::band::parse_hex(hex),
            None => None,
        };
        let panel = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "panel",
            classes: &[],
            id: None,
            inline: &[],
        });
        // Every channel line is the same `output-line` node: resolved
        // once for them all.
        let line_style = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "output-line",
            classes: &[],
            id: None,
            inline: &[],
        });
        // Every field is the same `panel-input` node
        // (panel-controls): resolved once for them all.
        let input_style = engine.resolve(&dropterm::core::style_engine::StyleNode {
            element: "panel-input",
            classes: &[],
            id: None,
            inline: &[],
        });
        let sections = self.panel_rail.sections_laid(&engine);
        let views = self.panel_rail.rail_views();
        let order = order_rail_sections(
            &views,
            self.output_channels.sections(),
            self.config.panel_rail_sections.as_deref(),
        );
        // One painter per tenant. The list decides which sections lay
        // and in what order (rail-sections spec); neither painter
        // sorts, and a section the list leaves out is never painted,
        // though its seat and its content stand.
        let paint_view = |section: &PanelSectionVm| {
            // The section is one `panel-view` node: its id the
            // view's registration id, its resolved values on the
            // section container.
            let view = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "panel-view",
                classes: &[],
                id: Some(&section.id),
                inline: &[],
            });
            let title = gpui::div()
                .text_size(gpui::px(11.))
                .text_color(theme.muted_foreground)
                .child(section.title.clone());
            let shell = cx.entity();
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
                let runs = crate::band::paint_script_segment(&row.runs, &palette);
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
                            dropterm::core::style_engine::FontWeight::Bold => {
                                gpui::FontWeight::BOLD
                            }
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
            let mut section_div = gpui::div()
                .debug_selector(move || format!("panel-view-{section_id}"))
                .flex()
                .flex_col()
                .gap(gpui::px(4.))
                .child(title)
                .child(rows);
            if let Some(background) = paint(view.background.as_ref()) {
                section_div = section_div.bg(background);
            }
            if let Some(color) = paint(view.color.as_ref()) {
                section_div = section_div.text_color(color);
            }
            section_div
        };
        let paint_channel = |section: OutputSection<'_>| {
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
            section_div
        };
        let rail = div()
            .id("panel-rail")
            .h_full()
            .overflow_y_scroll()
            .w(gpui::px(rail.width_px()))
            .border_l_1()
            .border_color(theme.border)
            .bg(paint(panel.background.as_ref()).unwrap_or(theme.background))
            .text_color(paint(panel.color.as_ref()).unwrap_or(theme.foreground))
            .text_size(gpui::px(13.))
            .p(gpui::px(8.))
            .flex()
            .flex_col()
            .gap(gpui::px(8.))
            .children(order.sections.iter().filter_map(|section| match *section {
                // A listed view that stands without content this round
                // has no laid section, so it paints nothing.
                RailSectionRef::View(id) => {
                    let section = sections.iter().find(|laid| laid.id == id)?;
                    Some(paint_view(section))
                }
                RailSectionRef::Channel { plugin, name } => {
                    let section = self
                        .output_channels
                        .sections()
                        .find(|channel| channel.plugin == plugin && channel.name == name)?;
                    Some(paint_channel(section))
                }
            }));
        drop(engine);
        div()
            .size_full()
            .flex()
            .flex_row()
            .child(column.into_any_element())
            .child(rail)
            .into_any_element()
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

    fn sliding_band(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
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
        let drag_edge = Self::drag_edge_strip(cx, strip);
        if self.inputs.geometry.edge == Edge::Bottom {
            children.insert(0, drag_edge);
        } else {
            children.push(drag_edge);
        }
        // The drag capture (the 2026-11-16 grow-drag lesson): div
        // move/up listeners are hover-gated inside their hitbox
        children.push(Self::drag_capture(cx));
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
        // The dormant rail's mount (panel-containers PC3): gate-off
        // is this exact element, gate-on wraps the column beside an
        // empty rail at the rail's remembered width — the seam
        // `panel-slot` docks into, no tenant.
        let column = self.rail_column(column, cx);
        let Some(playing) = self.machine.slide else {
            return column.into_any_element();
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
                    .child(column),
            )
            .into_any_element()
    }
}

impl gpui::Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        // The windowless arm's completion (py-5): a remote close
        // armed the modal with no window on the stack to focus it on;
        // the first paint that carries it takes the keyboard, exactly
        // the front door's arm.
        if self.pending_close.is_some() && !self.modal_focus.is_focused(window) {
            self.modal_focus.focus(window, cx);
        }
        // The rename's own repair: a departed input's handle hands
        // the keyboard to the active pane the same way, and the slot
        // drops once anything else holds the keyboard.
        if let Some(departed) = self.rename_focus_repair.take()
            && departed.is_focused(window)
        {
            if let Some(pane) = self.active_pane() {
                pane.read(cx).focus_handle().focus(window, cx);
            }
            // Keep watching until the repair lands (anything else
            // holding the keyboard needs no repair).
            if departed.is_focused(window) {
                self.rename_focus_repair = Some(departed);
            }
        }
        // The respawn's own repair: a profile respawn's departed
        // pane hands the keyboard to the active pane the same way
        // (its handle belongs to no live pane, so the tab swap's
        // repair above can't catch it), and the slot drops once
        // anything else holds the keyboard.
        if let Some(departed) = self.respawn_focus_repair.take()
            && departed.is_focused(window)
        {
            if let Some(pane) = self.active_pane() {
                pane.read(cx).focus_handle().focus(window, cx);
            }
            // Keep watching until the repair lands (anything else
            // holding the keyboard needs no repair).
            if departed.is_focused(window) {
                self.respawn_focus_repair = Some(departed);
            }
        }
        // The palette's repair: a dismissed palette's list handle
        // dangles the same way a departed rename input's does — the
        // keyboard returns to the active pane, the slot dropping once
        // anything else holds it. The dialog's repair walks its own
        // slot the same way, one handle at a time.
        let pane_focus = self.active_pane().map(|pane| pane.read(cx).focus_handle());
        let Self {
            palette_focus_repair,
            dialog_focus_repair,
            ..
        } = self;
        Self::repair_modal_focus(palette_focus_repair, pane_focus.as_ref(), window, cx);
        Self::repair_modal_focus_many(dialog_focus_repair, pane_focus.as_ref(), window, cx);
        let pending = self.pending_close;
        let mut band = self.sliding_band(cx).into_any_element();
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

struct MeasureProbe {
    slot: Arc<Mutex<Option<(u32, u32)>>>,
    opened: Instant,
    fired: bool,
}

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
    // lay, so the boot line says none: it names the tabs alone.
    println!(
        "dropterm: tab bar: {} tab(s) ([{}]), edge {:?}",
        tabs.records().len(),
        tabs.records()
            .iter()
            .map(|tab| tab.title.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        edge,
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
    // A rail field claims Tab, Shift-Tab, and Escape the same way
    // (panel-controls): Tab cycles the view's fields and never leaves
    // the rail, Escape hands the keyboard back.
    bind_panel_input_keys(cx);
    // The system-mode watch (theme-defaults td-2) spawns before the
    // boot theme apply: fallback-then-correct — the apply below reads
    // the cell (dark until the portal answers) and never blocks, and
    // the app boots hidden, so a correction lands through the tick
    // before any human sees a frame.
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
    let lua_host = dropterm::core::lua_host::LuaHost::with_embedded(
        config_dir.join("plugins"),
        dropterm::core::plugins_manifest::core_plugins(),
    );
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
        )
    });
    // The served placement's cell is handed over here and not through
    // `Shell::new`: the constructor's list is at clippy's ceiling, and
    // no test scaffold needs the cell. The hand-over publishes the
    // placement the shell booted with.
    shell.update(cx, |shell, _| shell.serve_placement(placement));
    // Window mode's retained output: display metadata stands in for
    // the measuring pass (spec open question 3's ruling — no
    // measuring surface exists for a toplevel, and the layer path's
    // fractional-safe stretch has no Normal twin). The layer path
    // never reads display metadata (its probe is the fractional-safe
    // read); this is the one mode-gated exception.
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
    // Every Settings window close route meets in one observer
    // (settings-window SW3).
    register_settings_close_watcher(cx, &shell);
    // The onboarding (onboarding-wizard spec): the wizard asks each
    // setup question once, consulted here at cold boot only — a warm
    // forward exits at the single-instance seam before GPUI boots, and
    // Shell::new must stay window-free for the test host. The model
    // decides (`core::onboarding::landing`): the first owed page
    // opens, nothing owed opens nothing.
    crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
    // The wizard's GNOME Shell extension page (onboarding-extension):
    // the consultation follows the onboarding one, both read the shell
    // at App level, and no gate stands between them — the old ask
    // waited for the summon page to settle, which it never did off
    // COSMIC (R3). Boot does not wait on the Shell's answer; the tick
    // applies it when it comes.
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
                // The live-font fix: a font edit retunes every pane's
                // skin, engine, and the band's font on the same apply
                // point.
                shell.update(cx, Shell::apply_pending_font);
                // gpui-parity Task 1: a landed completions load
                // stores the table and pushes it to the panes.
                shell.update(cx, Shell::drain_completions);
                // gpui-parity Task 3: the debounced session save.
                shell.update(cx, Shell::pump_session_save);
                // panel-bands: the band state file's debounced write,
                // on the same apply point.
                shell.update(cx, |shell, _| shell.pump_bands_save());
                // gpui-tabs Task 1: the tab titles sync on the same
                // apply point — each pane's report and cwd polled,
                // re-resolved through core only on a move.
                shell.update(cx, Shell::sync_tab_titles);
                // panel-bands: the tab mirror's push, on the same
                // apply point. The fleet's ids cross to the host
                // whenever they change.
                shell.update(cx, |shell, _| shell.push_tabs_mirror());
                // gpui-tabs Task 2: each pane's latched attention
                // signals land on the same apply point.
                shell.update(cx, Shell::poll_tab_attention);
                // gpui-status Task 1: the band's snapshot (clock
                // and segments) lands on the same apply point — the
                // render reads the stored state only.
                shell.update(cx, Shell::refresh_status_band);
                // rail-sections: the rail's two gap lines, said when
                // their lists change. Once per tick, so a burst of
                // changes costs one line.
                shell.update(cx, |shell, _| {
                    for line in shell.note_rail_sections() {
                        println!("{line}");
                    }
                });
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
                } else {
                    // Keep frames flowing (the clock band) — the
                    // scaffold's coexistence seam.
                    shell.update(cx, |_, cx| cx.notify());
                }
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slide_exits_through_the_anchored_edge() {
        // The bounce walk's regression pin: the window-space top sign
        // sends the content out through the surface's anchored screen
        // edge — a top drawer's hidden pose sits above the surface
        // (negative top), a bottom one's sits below it (positive). The
        // crossed arms had each drawer rising in and sinking out
        // through its free edge, which read as bouncing on the
        // mid-screen line.
        assert_eq!(Shell::slide_top_offset(Edge::Top, 835.0), -835.0);
        assert_eq!(Shell::slide_top_offset(Edge::Bottom, 835.0), 835.0);
        // Rest is rest on either edge — byte-identical to the
        // unwrapped column.
        assert_eq!(Shell::slide_top_offset(Edge::Top, 0.0), 0.0);
        assert_eq!(Shell::slide_top_offset(Edge::Bottom, 0.0), 0.0);
    }

    #[gpui::test]
    fn the_kit_backdrop_paints_no_window_of_its_own(cx: &mut gpui::TestAppContext) {
        // The slide's canvas rule (the fifth walk's pin): the Kit's
        // window-frame token is neutralized on the theme apply route —
        // a static 1 px frame at the window bounds would read as a
        // fixed rectangle while the drawer slides inside it. The
        // drawer paints its own frame (the band's border overlay);
        // the window is the transparent canvas behind it.
        cx.update(gpui_component::init);
        cx.update(|cx| apply_kit_theme(cx, &DropTermConfig::default(), &[]));
        cx.update(|cx| {
            assert_eq!(
                cx.theme().window_border,
                gpui::transparent_black(),
                "the Kit's window frame must not paint over the slide's canvas"
            );
        });
    }

    #[test]
    fn the_drag_edge_strip_paints_the_bands_chrome() {
        // The free-edge gap's pin: the grab strip is 8 px of column
        // height the drawer's frame overlay borders on both ends —
        // built without a background it paints nothing, and the
        // desktop behind the dropdown shows through the border's
        // inner side as a gap. The strip must carry the band chrome
        // it merges into (the same strip pair the status band and the
        // tab strip paint), a GPUI-side fact with no headless paint
        // assertion — so the builder's body is pinned, the manifest
        // pins' own idiom.
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
                .expect("the shell source beside the crate root");
        let start = source
            .find("fn drag_edge_strip(")
            .expect("the drag edge's builder beside its doc");
        let body = &source[start
            ..source[start..]
                .find("\n    fn ")
                .map(|at| start + at)
                .expect("the next method closes the builder's slice")];
        assert!(
            body.contains(".bg("),
            "the grab strip paints chrome — a transparent slot shows what is behind the drawer:\n{body}"
        );
    }

    #[test]
    fn the_re_show_pre_grant_frame_queues_nothing() {
        // The steady-state re-show's self-hide (2026-11-18): a carried
        // `Some(true)` from the destroyed predecessor made the fresh
        // window's pre-grant inactive frame read as a real focus loss,
        // and the pump's decision hid the just-shown surface. The rule
        // the render applies must queue only a genuine GAINED->LOST
        // transition on the watched window — the seatless rest state a
        // fresh open starts from (`reset_show_watch` clears the carry)
        // and every stay-put read queue nothing.
        assert!(activation_loss_queues(Some(true), false));
        assert!(!activation_loss_queues(None, false));
        assert!(!activation_loss_queues(Some(false), false));
        assert!(!activation_loss_queues(None, true));
        assert!(!activation_loss_queues(Some(true), true));
    }

    #[test]
    fn the_toggle_log_resets_on_the_first_dump_and_appends_after() {
        // The trace's own bound (resource-audit ra-1): dumps append,
        // so without a reset the env-gated log grows across runs
        // while `DROPTERM_TOGGLE_DEBUG` is set. The process's first
        // dump truncates the file; every later dump appends behind it.
        let dir = std::env::temp_dir().join("dropterm-toggle-log-tests-ra1");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture dir");
        let log = dir.join("toggle.log");
        std::fs::write(&log, "a stale run's evidence\n").expect("stale fixture");

        Shell::append_toggle_dump(&log, true, "first").expect("the first dump writes");
        Shell::append_toggle_dump(&log, false, "second").expect("a later dump writes");

        // The stale run is gone — one session's evidence per file —
        // and this run's two dumps both stand in order.
        assert_eq!(
            std::fs::read_to_string(&log).expect("the log stands"),
            "first\nsecond\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the paste walk's one-shot scenario: standing panel, seated pane, verb, and row assertion in a single narrative"
    )]
    #[gpui::test]
    fn a_paste_closes_a_standing_panel_and_records_its_row(cx: &mut gpui::TestAppContext) {
        // The covering report's model half: with the images panel
        // standing — the drawer-width pane and its backdrop over the
        // terminal — an image paste must close it first (the armed
        // pair dies with the close), the path's ledger row must
        // land, and a standing refusal verdict must retire. A paste
        // on a closed panel records the row and touches nothing
        // else.
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let config = DropTermConfig::default();
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let mut tabs = tab_bar::TabList::default();
        let tab = tabs.spawn(false);
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tabs,
                    HashMap::new(),
                    config.clone(),
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    // The tray drain rides empty in these scaffolds
                    // (the quit-decision helper wires a live one).
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    // The Lua host rides dormant here: no command is
                    // ever sent, so no thread, no scan, no log.
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });

        let path = std::path::PathBuf::from("/cache/paste/paste-20261119-101010-1.png");
        let bytes = b"png-bytes".to_vec();
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.images_panel = PanelContainer::Overlay(OverlayPanel {
                    open: true,
                    armed: Some(path.clone()),
                    ..OverlayPanel::default()
                });
                shell.paste_refusal = Some((
                    dropterm::core::status::PasteRefusal::OverCap,
                    Instant::now(),
                ));
            });
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.note_pasted_image(tab, path.clone(), &bytes, cx);
            });
        });
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            assert!(
                !shell.images_panel.is_open(),
                "the paste must close the standing panel"
            );
            assert_eq!(
                shell.images_panel.armed(),
                None,
                "the armed pair dies with the close"
            );
            assert_eq!(
                shell.paste_refusal, None,
                "a landed paste retires the refusal verdict"
            );
            assert!(
                shell
                    .tabs
                    .pasted_images(tab)
                    .is_some_and(|rows| rows.iter().any(|row| row.path == path)),
                "the ledger row must record"
            );
        });

        // A paste on a closed panel: the row records, the closed
        // panel stays closed.
        let second = std::path::PathBuf::from("/cache/paste/paste-20261119-101010-2.png");
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.note_pasted_image(tab, second, b"more".as_slice(), cx);
            });
        });
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            assert!(!shell.images_panel.is_open(), "a closed panel stays closed");
            assert_eq!(
                shell
                    .tabs
                    .pasted_images(tab)
                    .map(<[dropterm::core::tabs::PastedImage]>::len),
                Some(2)
            );
        });
    }

    /// The shared scaffold of the paste-clearance tests below: a
    /// shell over one empty tab, its pane-signal channel wired, and
    /// the panel left standing with a row armed and a refusal verdict
    /// flashing — the exact state a paste lands into. The windowed
    /// context rides home with the shell (the verb calls need a
    /// window).
    fn shell_with_standing_panel(
        cx: &mut gpui::TestAppContext,
    ) -> (
        Entity<Shell>,
        std::sync::mpsc::Sender<view::PaneSignal>,
        TabId,
        &mut gpui::VisualTestContext,
    ) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let config = DropTermConfig::default();
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let mut tabs = tab_bar::TabList::default();
        let tab = tabs.spawn(false);
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tabs,
                    HashMap::new(),
                    config.clone(),
                    signals_tx.clone(),
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    // The tray drain rides empty in these scaffolds
                    // (the quit-decision helper wires a live one).
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    // The Lua host rides dormant here: no command is
                    // ever sent, so no thread, no scan, no log.
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.images_panel = PanelContainer::Overlay(OverlayPanel {
                    open: true,
                    armed: Some(std::path::PathBuf::from(
                        "/cache/paste/paste-20261119-101010-1.png",
                    )),
                    ..OverlayPanel::default()
                });
                shell.paste_refusal = Some((
                    dropterm::core::status::PasteRefusal::OverCap,
                    Instant::now(),
                ));
            });
        });
        (shell, signals_tx, tab, cx)
    }

    #[gpui::test]
    fn a_text_paste_signal_drops_the_standing_panel(cx: &mut gpui::TestAppContext) {
        // The covering report's second report: a keyboard text paste
        // lands while the panel stands (the pane holds the keyboard
        // under the veil) and nothing closed it — the text pasted
        // into the veil, the cursor visibly marching right under it.
        // The TextPasted signal rides the pane's text-paste funnel to
        // the pump, and the panel must yield with no ledger row
        // recorded (a text paste leaves none).
        let (shell, signals_tx, tab, cx) = shell_with_standing_panel(cx);
        signals_tx
            .send(view::PaneSignal::TextPasted)
            .expect("the signal queues");
        cx.update(|_window, cx| {
            shell.update(cx, Shell::pump);
        });
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            assert!(
                !shell.images_panel.is_open(),
                "the text paste must close the standing panel"
            );
            assert_eq!(
                shell.images_panel.armed(),
                None,
                "the armed pair dies with the close"
            );
            assert_eq!(
                shell.paste_refusal, None,
                "a landed paste retires the refusal verdict"
            );
            assert_eq!(
                shell
                    .tabs
                    .pasted_images(tab)
                    .map(<[dropterm::core::tabs::PastedImage]>::len),
                Some(0),
                "a text paste records no ledger row"
            );
        });
    }

    #[ignore = "the verb's boot seats the engine's own PTY and its live reader thread cannot satisfy the gpui test scheduler's thread-affinity gate across the suite: every assertion runs and passes, then the reader trips the gate at teardown (observed as intermittent suite failures under parallel load) — read the stdout, not the exit code (just test a_repaste_verb -- --ignored)"]
    #[gpui::test]
    fn a_repaste_verb_pastes_with_the_panel_standing_down(cx: &mut gpui::TestAppContext) {
        // The covering report's third report: the panel's own
        // Re-paste verb wrote the row's path while its veil stood —
        // the paste landed under the very panel that issued it. The
        // verb must clear its own panel first, then reach the
        // engine's paste channel.
        let (shell, _signals_tx, tab, cx) = shell_with_standing_panel(cx);
        // One real pane behind the standing panel: the verb's paste
        // needs the active seat (the engine's own PTY, the boot
        // funnel's plain shell) — seated on the scaffold's own tab,
        // the active one.
        let config = DropTermConfig::default();
        let (engine, pane) = cx
            .update(|_window, cx| {
                let request = view::PaneRequest::for_command(
                    &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                    None,
                    &config,
                    &[],
                );
                view::boot_pane(cx, &config, request, None, tab, None)
            })
            .expect("boot the pane");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.panes.insert(tab, pane);
            });
        });
        let path = std::path::PathBuf::from("/cache/paste/paste-20261119-101010-1.png");
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.images_verb(
                    crate::images_panel::PanelVerb::Repaste(path.clone()),
                    window,
                    cx,
                );
            });
        });
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            assert!(
                !shell.images_panel.is_open(),
                "the re-paste must not paste under its own panel"
            );
            assert_eq!(
                shell.images_panel.armed(),
                None,
                "the armed pair dies with the close"
            );
            assert!(
                engine.lock().expect("engine lock").needs_update,
                "the re-paste must reach the engine's paste funnel"
            );
        });
    }

    /// The respawn pin's `sh` profile — a literal that outgrew the
    /// test it fed once `Profile` gained `input_mode` (rich-input
    /// RI-1); a named constructor keeps the test under the line
    /// ceiling.
    fn sh_profile() -> dropterm::core::profile::Profile {
        dropterm::core::profile::Profile {
            name: "sh".to_owned(),
            command: "/bin/sh".to_owned(),
            cwd: None,
            color_scheme: None,
            env: None,
            font_size: None,
            scrollback_lines: None,
            input_mode: None,
        }
    }

    /// The respawn test's one-profile config: `/bin/sh` under the
    /// name "sh", everything else default.
    fn sh_profile_config() -> DropTermConfig {
        DropTermConfig {
            shell: Some("/bin/sh".to_string()),
            profiles: vec![sh_profile()],
            ..DropTermConfig::default()
        }
    }

    #[gpui::test]
    #[ignore = "the respawn's two live PTY reader threads (the swapped-out pane's and the respawned pane's) cannot satisfy the gpui test scheduler's thread-affinity gate across the suite: every assertion runs and passes, then a surviving reader trips the gate in a later test — read the stdout, not the exit code (just test a_profile_respawn -- --ignored)"]
    fn a_profile_respawn_seeds_the_departed_pane_repair(cx: &mut gpui::TestAppContext) {
        // The respawn's keyboard hand-off (the switch-profile focus
        // loss): the swap drops its pane in place, so the departed
        // handle belongs to no live pane — the render's repair needs
        // the slot, seeded with the departed handle, never the
        // respawned pane's.
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let config = sh_profile_config();
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let mut tabs = tab_bar::TabList::default();
        let tab = tabs.spawn(false);
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tabs,
                    HashMap::new(),
                    config.clone(),
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    // The tray drain rides empty in these scaffolds
                    // (the quit-decision helper wires a live one).
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    // The Lua host rides dormant here: no command is
                    // ever sent, so no thread, no scan, no log.
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });

        // One real pane behind the scaffold's tab (the active one):
        // the respawn replaces exactly it.
        let old_handle = cx.update(|_window, cx| {
            let request = view::PaneRequest::for_command(
                &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                None,
                &config,
                &[],
            );
            let (_terminal, pane) =
                view::boot_pane(cx, &config, request, None, tab, None).expect("boot the pane");
            let handle = pane.read(cx).focus_handle();
            shell.update(cx, |shell, _| {
                shell.panes.insert(tab, pane);
            });
            handle
        });

        cx.update(|_window, cx| {
            shell.update(cx, |shell, cx| {
                shell.switch_tab_profile(tab, 0, cx);
            });
        });
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            assert_eq!(
                shell.respawn_focus_repair,
                Some(old_handle.clone()),
                "the respawn must seed the repair slot with the departed pane's handle"
            );
            let new_handle = shell
                .panes
                .get(&tab)
                .map(|pane| pane.read(cx).focus_handle());
            assert_ne!(
                new_handle,
                Some(old_handle),
                "the respawn must replace the pane, not keep it"
            );
            assert_ne!(
                shell.respawn_focus_repair, new_handle,
                "the repair slot must never carry the respawned pane's own handle"
            );
        });
    }

    #[gpui::test]
    fn a_landed_system_open_closes_the_standing_panel(cx: &mut gpui::TestAppContext) {
        // The open-behavior supersession's pin (owner ruling,
        // 2026-11-20): the Open-shaped verbs hand their path to the
        // system and the drawer closes for the launch — the launched
        // window is the feedback, the drawer gets out of its way, an
        // armed pair dies with the close like every close. The
        // launch call itself stays outside the hermetic tests (a
        // real viewer spawn), so the verb's Ok arm routes through
        // the landed seam; its refusal arm — the warn — leaves the
        // panel put, nothing opened to close for.
        let (shell, _signals_tx, _tab, cx) = shell_with_standing_panel(cx);
        cx.update(|_window, cx| {
            shell.update(cx, super::Shell::system_open_landed);
        });
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            assert!(
                !shell.images_panel.is_open(),
                "the landed launch must close the standing panel"
            );
            assert_eq!(
                shell.images_panel.armed(),
                None,
                "the armed pair dies with the close"
            );
        });
    }

    struct ConfirmVerbProbe {
        fired: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    }

    impl gpui::Render for ConfirmVerbProbe {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let cancel: ModalFn = {
                let fired = std::rc::Rc::clone(&self.fired);
                std::rc::Rc::new(move |_, _| fired.borrow_mut().push("cancel"))
            };
            let proceed: ModalFn = {
                let fired = std::rc::Rc::clone(&self.fired);
                std::rc::Rc::new(move |_, _| fired.borrow_mut().push("proceed"))
            };
            // The verbs at known seats — the window's own top-left
            // corners, inside sized frames — so the click needs no
            // card-layout geometry.
            gpui::div()
                .size_full()
                .child(gpui::div().absolute().top_0().left_0().child(confirm_verb(
                    "probe-cancel",
                    "Cancel",
                    false,
                    cancel,
                )))
                .child(
                    gpui::div()
                        .absolute()
                        .top_0()
                        .left(px(200.))
                        .child(confirm_verb("probe-proceed", "Close Tab", true, proceed)),
                )
        }
    }

    struct CloseConfirmProbe {
        fired: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
        focus: gpui::FocusHandle,
        /// The armed verb — the shell's own slot in miniature, and
        /// the cycle/press closures below in miniature: the pair is
        /// written to mirror `close_confirm_modal`'s, so a drift on
        /// either side fails these walks. The `Rc` lets the closures
        /// reach the slot the way the shell's actions reach its own.
        armed: std::rc::Rc<std::cell::Cell<Option<usize>>>,
    }

    impl gpui::Render for CloseConfirmProbe {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let cancel: ModalFn = {
                let fired = std::rc::Rc::clone(&self.fired);
                std::rc::Rc::new(move |_, _| fired.borrow_mut().push("cancel"))
            };
            let proceed: ModalFn = {
                let fired = std::rc::Rc::clone(&self.fired);
                std::rc::Rc::new(move |_, _| fired.borrow_mut().push("proceed"))
            };
            // The probe's own cycle/press, the shell's actions
            // mirrored: Tab cycles the armed slot, Enter presses it.
            // The verbs ride in cloned, the originals stay for the
            // layer's click wiring.
            let armed = std::rc::Rc::clone(&self.armed);
            let cycle = |first: usize, step: usize| -> ModalFn {
                let armed = std::rc::Rc::clone(&armed);
                let fired = std::rc::Rc::clone(&self.fired);
                std::rc::Rc::new(move |_, _| {
                    let index = match armed.get() {
                        None => first,
                        Some(index) => (index + step) % CLOSE_CONFIRM_VERBS,
                    };
                    armed.set(Some(index));
                    fired
                        .borrow_mut()
                        .push(if index == 0 { "cycle 0" } else { "cycle 1" });
                })
            };
            let next = cycle(0, 1);
            let prev = cycle(CLOSE_CONFIRM_VERBS - 1, CLOSE_CONFIRM_VERBS - 1);
            let press: ModalFn = {
                let armed = std::rc::Rc::clone(&self.armed);
                let listener_cancel = std::rc::Rc::clone(&cancel);
                let listener_proceed = std::rc::Rc::clone(&proceed);
                std::rc::Rc::new(move |window: &mut Window, cx: &mut App| match armed.get() {
                    None => {}
                    Some(0) => listener_cancel(window, cx),
                    Some(_) => listener_proceed(window, cx),
                })
            };
            let colors = tab_bar::strip_pair(None);
            close_confirm_layer(
                "probe",
                colors,
                &self.focus,
                gpui::div().into_any_element(),
                &cancel,
                &proceed,
                &next,
                &prev,
                &press,
                self.armed.get(),
            )
        }
    }

    /// The close-confirm probe's mount: the modal layer over the
    /// shell's own band shape, drawn once, its keyboard focused —
    /// the palette's own harness shape, hosted by the Kit Root. The
    /// hosting is the point: the app's windows are KitRoot-hosted
    /// (`open_shaped_window`), and the Kit Root's surface div carries
    /// the `Root` key context whose tab bindings sit above every
    /// other surface's. A probe mounted bare hides that context from
    /// the dispatch path, so its pins pass while the real window
    /// routes Tab to the Root's traversal — the exact harness drift
    /// that landed the sink green on 2026-11-26 while the hardware
    /// stayed dead.
    fn mount_close_confirm_probe(
        cx: &mut gpui::TestAppContext,
    ) -> (
        gpui::VisualTestContext,
        gpui::Entity<CloseConfirmProbe>,
        std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    ) {
        cx.update(gpui_component::init);
        // The boot's close-confirm binds: the verbs' keys in the
        // modal's own context, so they outrank the Kit Root's
        // `Root`-context tab traversal this mount deliberately hosts.
        cx.update(|cx| {
            cx.bind_keys([
                gpui::KeyBinding::new("tab", CloseConfirmNextVerb, Some("close-confirm")),
                gpui::KeyBinding::new("shift-tab", CloseConfirmPrevVerb, Some("close-confirm")),
                gpui::KeyBinding::new("enter", CloseConfirmPressVerb, Some("close-confirm")),
                gpui::KeyBinding::new("space", CloseConfirmPressVerb, Some("close-confirm")),
            ]);
        });
        let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let probe = std::rc::Rc::clone(&fired);
        let handle = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(640.), px(400.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    let probe = cx.new(|cx| CloseConfirmProbe {
                        fired: probe,
                        focus: cx.focus_handle(),
                        armed: std::rc::Rc::new(std::cell::Cell::new(None)),
                    });
                    cx.new(|cx| KitRoot::new(probe, window, cx))
                },
            )
            .expect("open the modal probe window")
        });
        let root: gpui::Entity<KitRoot> = cx.update(|cx| {
            handle
                .root(cx)
                .expect("the probe window rides its Kit Root")
        });
        let entity: gpui::Entity<CloseConfirmProbe> = cx.update(|cx| {
            root.read(cx)
                .view()
                .clone()
                .downcast::<CloseConfirmProbe>()
                .expect("the probe is the Root's own content")
        });
        let mut cx = gpui::VisualTestContext::from_window(handle.into(), cx);
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        // The layer's keyboard hold: focused, the modal's standing
        // shape once the shell's arm has taken the seat.
        cx.update(|window, cx| {
            let focus = entity.read(cx).focus.clone();
            focus.focus(window, cx);
        });
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        (cx, entity, fired)
    }

    #[gpui::test]
    fn a_modal_button_click_routes_its_verb(cx: &mut gpui::TestAppContext) {
        // The Kit-Button migration's pin, the close-confirm's own
        // copy of the images panel's: the modal's verbs moved from
        // on_mouse_down divs to Button on_click — a full press and
        // release must route the verb (the bare divs this replaces
        // gave the hand no hover or pressed feedback at all, and
        // fired on the raw press instead of a click).
        cx.update(gpui_component::init);
        let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let probe = std::rc::Rc::clone(&fired);
        let handle = cx
            .update(|cx| {
                cx.open_window(
                    gpui::WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                            origin: gpui::Point::default(),
                            size: gpui::size(px(640.), px(400.)),
                        })),
                        ..Default::default()
                    },
                    |_, cx| cx.new(|_| ConfirmVerbProbe { fired: probe }),
                )
            })
            .expect("open the verb probe window");
        let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });

        // A full click on each verb: the quiet Cancel, then the
        // danger Close Tab.
        cx.simulate_click(gpui::point(px(20.), px(14.)), gpui::Modifiers::default());
        cx.simulate_click(gpui::point(px(220.), px(14.)), gpui::Modifiers::default());
        assert_eq!(
            *fired.borrow(),
            vec!["cancel", "proceed"],
            "the modal button clicks must route their verbs: {:?}",
            fired.borrow()
        );
    }

    #[gpui::test]
    fn a_card_press_stays_and_a_scrim_press_cancels(cx: &mut gpui::TestAppContext) {
        // The occlusion pin (the images panel's nested-backdrop
        // lesson applied to the modal): the card's own occlusion
        // must keep its presses — the buttons' included — off the
        // scrim's cancel listener, so a click on the card's bare
        // interior records nothing while a press on the exposed
        // scrim is the one cancel. The nested build without the
        // occlusion saw every card press bubble into the scrim and
        // cancel under the user's hand.
        let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);

        // The card's bare interior (the centered 320 px card holds
        // this seat; the right-justified verbs sit far right of it).
        cx.simulate_click(gpui::point(px(200.), px(200.)), gpui::Modifiers::default());
        assert!(
            fired.borrow().is_empty(),
            "a card interior press cancelled the modal: {:?}",
            fired.borrow()
        );

        // The exposed scrim, left of the card.
        cx.simulate_click(gpui::point(px(40.), px(40.)), gpui::Modifiers::default());
        assert_eq!(
            *fired.borrow(),
            vec!["cancel"],
            "the scrim press must be the one cancel"
        );
    }

    #[gpui::test]
    fn one_tab_arms_cancel_and_enter_presses_it(cx: &mut gpui::TestAppContext) {
        // The close-confirm keyboard's own pin: Tab arms the first
        // verb with the ring, Enter presses it. The harness hosts the
        // probe in the Kit Root, so the `Root` context's traversal
        // binding is live — the 2026-11-30 dead keyboard (bindings
        // outrank listeners, so the key-down sink never saw Tab) and
        // the 2026-11-26 Escape-only modal both fail here.
        let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            *fired.borrow(),
            ["cycle 0", "cancel"],
            "Tab arms the first verb, Enter presses it"
        );
    }

    #[gpui::test]
    fn two_tabs_cycle_to_proceed(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
        cx.simulate_keystrokes("tab tab enter");
        assert_eq!(
            *fired.borrow(),
            ["cycle 0", "cycle 1", "proceed"],
            "two Tabs cycle to the destructive verb"
        );
    }

    #[gpui::test]
    fn shift_tab_cycles_back(cx: &mut gpui::TestAppContext) {
        let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
        cx.simulate_keystrokes("tab tab shift-tab enter");
        assert_eq!(
            *fired.borrow(),
            ["cycle 0", "cycle 1", "cycle 0", "cancel"],
            "Shift-Tab cycles back"
        );
    }

    #[gpui::test]
    fn an_unarmed_enter_is_swallowed(cx: &mut gpui::TestAppContext) {
        // The swallow rule's edge: with no verb armed, Enter dies on
        // the path — never a silent proceed on a modal the keyboard
        // never walked.
        let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
        cx.simulate_keystrokes("enter");
        assert!(
            fired.borrow().is_empty(),
            "an unarmed Enter must not fire any verb: {:?}",
            fired.borrow()
        );
    }

    #[gpui::test]
    fn a_landed_open_hides_a_stay_open_surface_itself(cx: &mut gpui::TestAppContext) {
        // The ruling's second leg: a grab-holding surface
        // (`hide_on_focus_loss` on) loses its keyboard to the viewer
        // and the focus-loss hide walks it out — the launch sends
        // nothing. A stay-open surface (`off`) shares focus and
        // never loses it that way, so the landed launch hands its
        // own Hide through the pane-signal channel: the same funnel
        // the Hide action rides, decided at the tick's window point.
        let (shell, _signals_tx, _tab, cx) = shell_with_standing_panel(cx);
        // Flag on (the default): the launch hands nothing — the
        // viewer's grab runs the natural focus-loss hide.
        cx.update(|_, cx| {
            shell.update(cx, super::Shell::system_open_landed);
        });
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            assert!(
                shell.pane_signals.try_recv().is_err(),
                "the grab-holding surface hides through focus loss, never through the launch"
            );
        });
        // Flag off: the stay-open surface hands its own Hide into
        // the pane-signal channel — the same funnel the Hide action
        // rides (the funnel's consume side is the machine's own
        // decide_hide pin).
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.inputs.hide_on_focus_loss = false;
            });
        });
        cx.update(|_, cx| {
            shell.update(cx, super::Shell::system_open_landed);
        });
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            assert!(
                matches!(shell.pane_signals.try_recv(), Ok(view::PaneSignal::Hide)),
                "the stay-open surface must hand its own hide for the launch"
            );
        });
    }

    #[test]
    fn the_thumbs_cache_sheds_orphans_when_a_tab_closes() {
        // The thumbnail cache's lifetime bound (ra-2): decoded panel
        // thumbnails outlived their tabs — the panel only ever shows
        // ledgers that are still alive, so a path no live ledger
        // holds is unreachable and drops at the close. A duplicate
        // tab shares its source's paths, so the rule is the union of
        // live ledgers: a path held by a second tab survives the
        // first's close.
        let mut tabs = tab_bar::TabList::default();
        let first = tabs.spawn(false);
        let second = tabs.spawn(false);
        let shared = std::path::PathBuf::from("/cache/paste/paste-20261108-140301-1.png");
        let only_first = std::path::PathBuf::from("/cache/paste/paste-20261108-140301-2.png");
        tabs.note_pasted_image(first, shared.clone(), b"bytes");
        tabs.note_pasted_image(first, only_first.clone(), b"bytes");
        tabs.note_pasted_image(second, shared.clone(), b"bytes");

        let mut thumbs = HashMap::new();
        thumbs.insert(shared.clone(), 1u8);
        thumbs.insert(only_first.clone(), 2u8);
        assert_eq!(Shell::prune_orphaned_thumbs(&mut thumbs, &tabs), 0);

        let _ = tabs.close(first);
        assert_eq!(Shell::prune_orphaned_thumbs(&mut thumbs, &tabs), 1);
        assert!(thumbs.contains_key(&shared));
        assert!(!thumbs.contains_key(&only_first));
    }

    #[test]
    fn the_session_shape_detects_every_structural_change() {
        // The change detector's coverage (gpui-parity Task 3): every
        // structural truth the save triggers on moves the shape — a
        // reorder, a pin, a rename pin, an active switch, a cwd move
        // — while shell-title churn stays quiet. Ids are deterministic
        // from a default list, so a fresh two-tab pair is the shared
        // baseline each mutation compares against.
        use dropterm::core::tabs::MoveDirection;

        fn two_tabs() -> tab_bar::TabList {
            let mut tabs = tab_bar::TabList::default();
            let first = tabs.spawn(false);
            let _ = tabs.spawn(false);
            // The spawns leave the second active; the baseline holds
            // the first so the switch arm has a direction.
            tabs.select(first);
            tabs
        }
        let baseline = session_shape(&two_tabs());

        let mut moved = two_tabs();
        let second = moved.records()[1].id;
        moved.move_by(second, MoveDirection::Left);
        assert_ne!(session_shape(&moved), baseline, "a reorder marks");

        let mut pinned = two_tabs();
        let first = pinned.records()[0].id;
        pinned.toggle_pin(first);
        assert_ne!(session_shape(&pinned), baseline, "a pin marks");

        let mut renamed = two_tabs();
        renamed.commit_rename(first, "work");
        assert_ne!(session_shape(&renamed), baseline, "a rename pin marks");

        let mut switched = two_tabs();
        switched.select(second);
        assert_ne!(session_shape(&switched), baseline, "a switch marks");

        let mut retitled = two_tabs();
        retitled.sync_title(first, Some("churn".to_string()), None);
        assert_eq!(
            session_shape(&retitled),
            baseline,
            "a shell title without a cwd move stays quiet (the Guake cadence)"
        );

        let mut cd = two_tabs();
        cd.sync_title(
            first,
            Some("elsewhere".to_string()),
            Some(std::path::PathBuf::from("/elsewhere")),
        );
        assert_ne!(session_shape(&cd), baseline, "a cwd move marks");
    }

    /// Pins `XDG_STATE_HOME` to `dir` for the guard's lifetime and
    /// restores the process's prior value on drop — the quit tests'
    /// session writes land inside `dir`, never the developer's own
    /// state (the TERM test's save/restore precedent; no parallel test
    /// of this crate reads the real state dir).
    struct XdgStateRedirect(Option<std::ffi::OsString>);

    impl XdgStateRedirect {
        fn to(dir: &std::path::Path) -> Self {
            // SAFETY: single-threaded within the owning test's
            // critical section; restored in Drop below.
            unsafe {
                let prior = std::env::var_os("XDG_STATE_HOME");
                std::env::set_var("XDG_STATE_HOME", dir);
                Self(prior)
            }
        }
    }

    impl Drop for XdgStateRedirect {
        fn drop(&mut self) {
            // SAFETY: as above — restoring what the process carried.
            unsafe {
                match self.0.take() {
                    Some(value) => std::env::set_var("XDG_STATE_HOME", value),
                    None => std::env::remove_var("XDG_STATE_HOME"),
                }
            }
        }
    }

    /// The quit-decision scaffold (tray Task T2, grown by T3): a shell
    /// over one empty tab with its verb channel's and tray channel's
    /// senders in hand — the exact wires a forwarded `quit` and a
    /// tray activation ride (`shell_with_standing_panel`'s shape,
    /// minus its standing panel, plus the senders).
    fn shell_with_verb_wire(
        cx: &mut gpui::TestAppContext,
        config: DropTermConfig,
    ) -> (
        Entity<Shell>,
        std::sync::mpsc::Sender<cli::Action>,
        std::sync::mpsc::Sender<crate::tray::TrayAction>,
        &mut gpui::VisualTestContext,
    ) {
        let ((shell, verbs, tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, config, Verdict::LayerShell);
        (shell, verbs, tray, cx)
    }

    /// The mode-aware verb-wire scaffold's handles: the shell, both
    /// senders, and the published phase's handle — a plain-mode shell
    /// has no measuring pass, so a test seeds the retained output
    /// itself, and the phase is what `--is-visible` derives from.
    type VerbWire = (
        Entity<Shell>,
        std::sync::mpsc::Sender<cli::Action>,
        std::sync::mpsc::Sender<crate::tray::TrayAction>,
        Arc<std::sync::Mutex<SurfacePhase>>,
    );

    /// [`shell_with_verb_wire`] under a chosen surface strategy.
    fn shell_with_verb_wire_in_mode(
        cx: &mut gpui::TestAppContext,
        config: DropTermConfig,
        mode: Verdict,
    ) -> (VerbWire, &mut gpui::VisualTestContext) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let (verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (tray_tx, tray_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
        let mut tabs = tab_bar::TabList::default();
        tabs.spawn(false);
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            let shell_phase = Arc::clone(&phase);
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    mode,
                    SurfaceInputs::from_config(&config),
                    shell_phase,
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tabs,
                    HashMap::new(),
                    config,
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    tray_rx,
                    // Dormant here too: nothing dispatches Lua in
                    // this scaffold.
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        ((shell, verbs_tx, tray_tx, phase), cx)
    }

    /// The pane-signal tests' scaffold handles: the shell, both wires
    /// (the verb channel a dispatch-shaped probe rides, the signal
    /// channel the panes hold), and the published phase's handle.
    type SignalWire = (
        Entity<Shell>,
        std::sync::mpsc::Sender<cli::Action>,
        std::sync::mpsc::Sender<view::PaneSignal>,
        std::sync::Arc<std::sync::Mutex<SurfacePhase>>,
    );

    /// The scaffold the pane-signal tests share: the shell plus both
    /// wires and the published phase's handle, so a test can read
    /// what the tick published.
    fn shell_with_signal_wire(
        cx: &mut gpui::TestAppContext,
    ) -> (SignalWire, &mut gpui::VisualTestContext) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let (verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
        let mut tabs = tab_bar::TabList::default();
        tabs.spawn(false);
        let signals_wire = signals_tx.clone();
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            let shell_phase = Arc::clone(&phase);
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&DropTermConfig::default()),
                    shell_phase,
                    Arc::new(std::sync::Mutex::new(0u32)),
                    verbs_rx,
                    // The scaffold's startup action: Hide, not the
                    // default Toggle — the surface stands hidden
                    // while the first pump still arms the toggle
                    // debounce exactly as any accepted verb does,
                    // which is the pane-signal tests' precondition.
                    cli::Action::Hide,
                    tabs,
                    HashMap::new(),
                    DropTermConfig::default(),
                    signals_wire,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        ((shell, verbs_tx, signals_tx, phase), cx)
    }

    #[gpui::test]
    fn a_quit_verb_bypasses_the_debounce_persists_then_quits(cx: &mut gpui::TestAppContext) {
        // The quit decision layer (tray Task T2): a quit must not be
        // dropped by the toggle debounce — the guard sees only
        // toggle-shaped verbs, and this pump dispatches the startup
        // Toggle plus a queued one before the quit, so the 150 ms
        // window is genuinely armed when the quit arrives. The quit's
        // own order is fixed inside the dispatch: the session write
        // happens before the exit request, so when the pump returns
        // quit the file is already on disk — the tick's cx.quit() is
        // the next and final step. The persistence-toggle half rides
        // the same test on purpose: the redirect is a process-global
        // env write, and two parallel gpui tests each mutating
        // `XDG_STATE_HOME` race — one scoped redirect at a time,
        // sequentially, is the hygiene the TERM test's precedent
        // demands.
        let state = std::env::temp_dir().join(format!("dropterm-quit-test-{}", std::process::id()));
        {
            let _xdg = XdgStateRedirect::to(&state);
            let (shell, verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
            verbs.send(cli::Action::Toggle).expect("the toggle queues");
            verbs.send(cli::Action::Quit).expect("the quit queues");
            let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
            assert!(
                pumped.quit,
                "the quit must not be dropped by the armed toggle debounce"
            );
            assert!(
                dropterm::core::session::state_file_path().is_file(),
                "the session persisted before the quit landed"
            );
        }
        std::fs::remove_dir_all(&state).ok();
        // The persistence toggle gates the quit write exactly as it
        // gates the debounced tick's ("disabled, the file on disk
        // waiting untouched"): a quit must not resurrect a session the
        // user turned persistence off for — but the quit itself is
        // unconditional (the T-A ruling on the interpretation).
        let state =
            std::env::temp_dir().join(format!("dropterm-quit-off-test-{}", std::process::id()));
        {
            let _xdg = XdgStateRedirect::to(&state);
            let config = DropTermConfig {
                session_persistence_enabled: false,
                ..DropTermConfig::default()
            };
            let (shell, verbs, _tray, cx) = shell_with_verb_wire(cx, config);
            verbs.send(cli::Action::Quit).expect("the quit queues");
            let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
            assert!(pumped.quit, "the quit is unconditional");
            assert!(
                !dropterm::core::session::state_file_path().is_file(),
                "a disabled persistence leaves the session file untouched"
            );
        }
        std::fs::remove_dir_all(&state).ok();
    }

    #[test]
    fn a_tray_toggle_is_swallowed_only_over_a_fresh_focus_loss_hide() {
        // The tray click's two halves (owner report 2026-11-21, "not
        // handling show/hide properly"): the press unfocuses the
        // shown surface — with `hide_on_focus_loss` on, the hide
        // funnel fires a tick before the SNI `Activate`'s Toggle
        // arrives — and the Toggle, dispatched against the just-hidden
        // surface, would re-show what the same click just hid. The
        // swallow covers exactly that pairing: hidden NOW, hidden by
        // a focus loss JUST NOW. A plain hidden toggle (no focus loss
        // behind it), a stale one (the window past), and a shown
        // surface's toggle all pass through untouched.
        use dropterm::core::intent::SurfaceHandle;
        use dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE;
        let now = Instant::now();
        let shown = SurfaceState::Shown(SurfaceHandle::next());
        let hiding = SurfaceState::Hiding(SurfaceHandle::next());
        let hidden = SurfaceState::Hidden;
        assert!(
            tray_toggle_swallowed(&hidden, Some(now), now),
            "the same click's focus-loss hide swallows its own Toggle"
        );
        assert!(
            tray_toggle_swallowed(&hiding, Some(now), now),
            "the slide-out the focus loss started swallows it too — the Toggle \
             would otherwise reverse-show the hide mid-flight"
        );
        assert!(
            !tray_toggle_swallowed(&shown, Some(now), now),
            "a shown surface's toggle is never swallowed"
        );
        assert!(
            !tray_toggle_swallowed(&hidden, None, now),
            "a plain hidden toggle — the summon — still shows"
        );
        let stale = now
            .checked_sub(TOGGLE_DEBOUNCE + Duration::from_millis(50))
            .expect("an instant comfortably before the window");
        assert!(
            !tray_toggle_swallowed(&hidden, Some(stale), now),
            "a focus-loss hide outside the window no longer swallows"
        );
    }

    #[gpui::test]
    fn a_tray_click_hides_once_not_hide_then_reshow(cx: &mut gpui::TestAppContext) {
        // The end-to-end repro of the owner's report: shown and
        // focused, the tray click's press unfocuses the surface (the
        // focus-loss hide fires on the next pump), then the click's
        // release delivers the SNI Activate's Toggle (the pump after
        // that). The end state must be hidden — once — never the
        // hide-then-reshow flicker the two independent signals
        // produced without coalescing.
        let (shell, _verbs, tray, cx) = shell_with_verb_wire(
            cx,
            DropTermConfig {
                slide_animation_enabled: true,
                ..DropTermConfig::default()
            },
        );
        // Consume the startup toggle on its own pump.
        cx.update(|_window, cx| {
            shell.update(cx, Shell::pump);
        });
        // The state a real show leaves: shown on a handle, the focus
        // latch armed by the map-time GAINED.
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.machine.state =
                    SurfaceState::Shown(dropterm::core::intent::SurfaceHandle::next());
                shell.machine.focused = true;
                shell.focus_lost = true;
            });
        });
        // The click's first half: the press's activation loss runs
        // the focus-loss hide (the default config arms it) — the
        // surface enters its slide-out, `Hiding`.
        let hidden_by_focus_loss = cx.update(|_window, cx| shell.update(cx, Shell::pump));
        assert!(
            matches!(
                cx.update(|_window, cx| shell.read(cx).machine.state),
                SurfaceState::Hiding(_) | SurfaceState::Hidden
            ),
            "the focus-loss half of the click hides (hide_on_focus_loss is on by default)"
        );
        assert!(
            !hidden_by_focus_loss.quit,
            "sanity: the focus-loss hide is not a quit"
        );
        // The click's second half: the release's Activate Toggle. It
        // must be swallowed by its own click's focus-loss hide — not
        // re-show the surface the same click just hid.
        tray.send(crate::tray::TrayAction::Toggle)
            .expect("the tray activation queues");
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        assert!(
            matches!(
                cx.update(|_window, cx| shell.read(cx).machine.state),
                SurfaceState::Hiding(_) | SurfaceState::Hidden
            ),
            "the tray Toggle after its own focus-loss hide stays hidden — no re-show"
        );
    }

    #[test]
    fn the_tray_actions_map_onto_the_verb_queue() {
        // The tray drain's one mapping (tray Task T3): Toggle rides
        // the same debounced funnel a forwarded toggle rides, Quit the
        // same debounce-bypassing peel — and Help maps to nothing yet,
        // because the shipped menu carries no Help item until its
        // About window lands (T4; no dead menu item, no phantom verb).
        assert_eq!(
            tray_verb(crate::tray::TrayAction::Toggle),
            Some(cli::Action::Toggle)
        );
        assert_eq!(
            tray_verb(crate::tray::TrayAction::Quit),
            Some(cli::Action::Quit)
        );
        assert_eq!(tray_verb(crate::tray::TrayAction::About), None);
    }

    #[gpui::test]
    fn a_tray_quit_quits_through_the_verb_funnel(cx: &mut gpui::TestAppContext) {
        // The tray drain beside the verbs (tray Task T3): the
        // backend's activation reaches the pump on its own channel and
        // dispatches as the verb it maps to — a tray Quit takes the
        // same debounce-bypassing, session-persisting path a forwarded
        // `dropterm quit` does. (No session-write assert here: T2's
        // decision tests pin that path; this pins the drain.)
        let (shell, _verbs, tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        tray.send(crate::tray::TrayAction::Quit)
            .expect("the tray activation queues");
        let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
        assert!(pumped.quit, "the tray's Quit must reach the quit path");
    }

    #[gpui::test]
    fn a_tray_about_routes_the_about_window_open(cx: &mut gpui::TestAppContext) {
        // The About wiring (tray Task T4): the menu's third item
        // reaches the pump as a window action — App-level work like
        // every open (the `apply_action` region's rule), never a verb
        // on the funnel.
        let (shell, _verbs, tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        tray.send(crate::tray::TrayAction::About)
            .expect("the tray activation queues");
        let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
        assert!(
            pumped
                .actions
                .iter()
                .any(|action| matches!(action, Action::OpenAbout)),
            "the tray's About must arrive as the About window action"
        );
    }

    /// The shell's own show path (the `show` verb's body), applied the
    /// way the tick applies a pump's actions: a fixture that stands the
    /// surface up without dispatching a verb, so the toggle debounce
    /// such a verb arms is not what a later close has to get past.
    fn show_and_apply(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
        let actions = cx.update(|_window, cx| {
            let mut actions = Vec::new();
            shell.update(cx, |shell, _| shell.show_intent(&mut actions));
            actions
        });
        cx.update(|_, cx| {
            for action in actions {
                apply_action(cx, shell, action);
            }
        });
    }

    /// The config the window tests run under. Session persistence is
    /// off so that no test of this family can write a session file: the
    /// write path resolves the process-wide `XDG_STATE_HOME` at write
    /// time, and a shell whose debounced write came due mid-test would
    /// land in whatever directory that variable names then.
    fn window_test_config() -> DropTermConfig {
        DropTermConfig {
            session_persistence_enabled: false,
            ..DropTermConfig::default()
        }
    }

    // --- window mode's close button (gnome-window Task 8) ---

    /// Both window-mode verdicts, for the tests that can loop: the
    /// pure ones, with no shell to stand up.
    const WINDOW_MODES: [Verdict; 2] = [Verdict::PlainWindow, Verdict::X11Window];

    /// The close contract under one window-mode verdict: the window
    /// manager's close request is refused, so GPUI never destroys the
    /// window on its own. The hook queues a hide, the tick dispatches
    /// it down the one hide path, and the machine, the published phase
    /// (`--is-visible` derives from it), and the executor's registry
    /// all read hidden. The daemon outlives its window: the shell
    /// shows again afterwards.
    fn x_button_hides_the_window_and_the_app_keeps_running(
        cx: &mut gpui::TestAppContext,
        mode: Verdict,
    ) {
        let ((shell, _verbs, _tray, phase), cx) =
            shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
        // No startup verb. As the first pump's own toggle it would arm
        // the debounce the close's hide rides, and it could hide the
        // window by itself; the close request has to be the only input.
        // The retained output is the boot's seed in production: plain
        // mode has no measuring pass, so the show needs it here.
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.pending_startup = None;
                shell.machine.output_size = Some((1280, 720));
            });
        });
        show_and_apply(&shell, cx);
        let SurfaceState::Shown(handle) = cx.update(|_window, cx| shell.read(cx).machine.state)
        else {
            panic!("the plain strategy shows a window");
        };
        let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(handle));
        assert_eq!(
            *phase.lock().expect("the phase lock"),
            SurfacePhase::Shown,
            "the phase publishes the show"
        );

        // The user's X button.
        let closed = gpui::VisualTestContext::from_window(window, cx).simulate_close();
        assert!(
            !closed,
            "the hook refuses the close: the hide path removes the window, never GPUI"
        );
        assert!(
            cx.update(|_window, cx| window.update(cx, |_, _, _| ()).is_ok()),
            "a refused close leaves the window standing"
        );

        pump_and_apply(&shell, cx);

        assert!(
            matches!(
                cx.update(|_window, cx| shell.read(cx).machine.state),
                SurfaceState::Hidden
            ),
            "the close's hide runs the machine to hidden"
        );
        assert_eq!(
            *phase.lock().expect("the phase lock"),
            SurfacePhase::Hidden,
            "the served phase flips, so --is-visible answers false"
        );
        assert!(
            cx.update(|_window, cx| window.update(cx, |_, _, _| ()).is_err()),
            "the remove arm destroyed the window"
        );
        assert!(
            !cx.update(|_window, cx| shell.read(cx).executor.is_live(handle)),
            "the executor retires the closed surface's handle"
        );

        // The daemon outlives its window: the next summon shows again.
        show_and_apply(&shell, cx);
        assert!(
            matches!(
                cx.update(|_window, cx| shell.read(cx).machine.state),
                SurfaceState::Shown(_)
            ),
            "the shell shows again after the close"
        );
    }

    #[gpui::test]
    fn the_x_button_hides_the_plain_window_and_the_app_keeps_running(
        cx: &mut gpui::TestAppContext,
    ) {
        x_button_hides_the_window_and_the_app_keeps_running(cx, Verdict::PlainWindow);
    }

    #[gpui::test]
    fn the_x_button_hides_the_x11_window_and_the_app_keeps_running(cx: &mut gpui::TestAppContext) {
        x_button_hides_the_window_and_the_app_keeps_running(cx, Verdict::X11Window);
    }

    #[gpui::test]
    fn a_layer_shell_window_carries_no_close_hook(cx: &mut gpui::TestAppContext) {
        // The hook is the plain strategy's alone. A layer surface is
        // never framed, so the open that registers the hook for a
        // plain-mode shell registers nothing here, and a close request
        // on the window queues no hide and moves no state.
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, window_test_config(), Verdict::LayerShell);
        // No startup verb: the first pump's own toggle would move the
        // machine whatever the close request does.
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| shell.pending_startup = None);
        });
        let handle = dropterm::core::intent::SurfaceHandle::next();
        cx.update(|_, cx| {
            open_shaped_window(
                cx,
                &shell,
                handle,
                gpui::WindowOptions::default(),
                "close-hook probe",
            );
        });
        let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(handle));
        gpui::VisualTestContext::from_window(window, cx).simulate_close();
        assert!(
            cx.update(|_window, cx| shell.read(cx).queued_verbs.is_empty()),
            "a close request on a layer-shell shell's window queues no verb"
        );
        pump_and_apply(&shell, cx);
        assert!(
            matches!(
                cx.update(|_window, cx| shell.read(cx).machine.state),
                SurfaceState::Hidden
            ),
            "nothing moved: the machine never left hidden"
        );
    }

    // --- window mode's size memory, the shell's half (gnome-window Task 4) ---

    /// The remove arm reads the window's last live size before the
    /// removal, and the next show opens at it. The read is also
    /// where the config stays out: a border resize changes no
    /// percent and no surface input.
    fn border_resize_survives_a_hide_and_show(cx: &mut gpui::TestAppContext, mode: Verdict) {
        let ((shell, verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.pending_startup = None;
                shell.machine.output_size = Some((1280, 720));
            });
        });
        show_and_apply(&shell, cx);
        let SurfaceState::Shown(first) = cx.update(|_window, cx| shell.read(cx).machine.state)
        else {
            panic!("the plain strategy shows a window");
        };
        let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(first));
        // The user drags the window manager's border.
        gpui::VisualTestContext::from_window(window, cx)
            .simulate_resize(gpui::Size::new(px(900.), px(500.)));

        verbs.send(cli::Action::Hide).expect("the hide verb queues");
        pump_and_apply(&shell, cx);
        assert!(
            matches!(
                cx.update(|_window, cx| shell.read(cx).machine.state),
                SurfaceState::Hidden
            ),
            "the verb hides the window"
        );

        show_and_apply(&shell, cx);
        let SurfaceState::Shown(second) = cx.update(|_window, cx| shell.read(cx).machine.state)
        else {
            panic!("the plain strategy shows the window again");
        };
        let reopened = cx.update(|_window, cx| shell.read(cx).executor.window_of(second));
        assert_eq!(
            cx.update(|_window, cx| reopened.update(cx, |_, window, _| window.viewport_size()))
                .expect("the reopened window stands"),
            gpui::Size::new(px(900.), px(500.)),
            "the next show opens at the size the user left"
        );
        let (height_percent, width_percent, geometry) = cx.update(|_window, cx| {
            let shell = shell.read(cx);
            (
                shell.config.height_percent,
                shell.config.width_percent,
                shell.inputs.geometry,
            )
        });
        assert_eq!(
            (height_percent, width_percent),
            (
                dropterm::core::config::DEFAULT_HEIGHT_PERCENT,
                dropterm::core::config::DEFAULT_WIDTH_PERCENT,
            ),
            "a border resize writes nothing to the config"
        );
        assert_eq!(
            geometry,
            dropterm::core::geometry::Geometry::from_config(&DropTermConfig::default()),
            "and nothing to the surface inputs"
        );
    }

    #[gpui::test]
    fn a_border_resize_survives_a_hide_and_show_and_never_reaches_the_config(
        cx: &mut gpui::TestAppContext,
    ) {
        border_resize_survives_a_hide_and_show(cx, Verdict::PlainWindow);
    }

    #[gpui::test]
    fn a_border_resize_survives_a_hide_and_show_in_the_x11_window(cx: &mut gpui::TestAppContext) {
        border_resize_survives_a_hide_and_show(cx, Verdict::X11Window);
    }

    #[test]
    fn the_plain_inputs_patch_kills_the_slide_and_keeps_the_focus_loss_setting() {
        // `hide_on_focus_loss` applies in window mode as on the
        // drawer: the one patch plain mode makes to the surface inputs
        // kills the slide and nothing else, on either backend.
        for mode in WINDOW_MODES {
            for hide_on_focus_loss in [true, false] {
                let mut inputs = SurfaceInputs::from_config(&DropTermConfig::default());
                inputs.hide_on_focus_loss = hide_on_focus_loss;
                inputs.slide_animation_enabled = true;
                let patched = Shell::plain_mode_inputs(mode, inputs);
                assert!(
                    !patched.slide_animation_enabled,
                    "{mode:?}: a toplevel cannot slide itself anywhere"
                );
                assert_eq!(patched.hide_on_focus_loss, hide_on_focus_loss);
            }
        }
    }

    // --- window mode's slide, boot seed, and show (x11-window Task 3) ---
    //
    // One scaffold per test: each helper below stands one shell up,
    // so a test that needs both verdicts is a pair of thin twins.

    /// The section's test config with the slide armed explicitly: the
    /// slide ships off by default (main's `033d0d2`), and these tests
    /// ask what the constructor's patch and an echo do to an armed
    /// toggle, so the arming is spelled out rather than inherited.
    fn sliding_test_config() -> DropTermConfig {
        DropTermConfig {
            slide_animation_enabled: true,
            ..window_test_config()
        }
    }

    /// Whether a shell built under `mode` starts with the slide
    /// armed. The test config arms it, so the answer is what the
    /// constructor's patch decided.
    fn fresh_shell_slides(cx: &mut gpui::TestAppContext, mode: Verdict) -> bool {
        assert!(
            SurfaceInputs::from_config(&sliding_test_config()).slide_animation_enabled,
            "the test config arms the slide, so a disarmed shell is the patch's doing"
        );
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, sliding_test_config(), mode);
        cx.update(|_window, cx| shell.read(cx).inputs.slide_animation_enabled)
    }

    #[gpui::test]
    fn a_plain_window_shell_is_built_with_the_slide_off(cx: &mut gpui::TestAppContext) {
        // A toplevel cannot slide itself off-screen: an armed slide
        // would animate content inside a static rectangle.
        assert!(
            !fresh_shell_slides(cx, Verdict::PlainWindow),
            "the constructor disarms the slide"
        );
    }

    #[gpui::test]
    fn an_x11_window_shell_is_built_with_the_slide_off(cx: &mut gpui::TestAppContext) {
        assert!(
            !fresh_shell_slides(cx, Verdict::X11Window),
            "the constructor disarms the slide"
        );
    }

    /// Whether a shell under `mode` still has the slide after one
    /// config echo from a config that arms it. The echo recomputes
    /// the surface inputs, so the constructor's patch has to hold a
    /// second time there.
    fn slide_after_a_config_echo(cx: &mut gpui::TestAppContext, mode: Verdict) -> bool {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, sliding_test_config(), mode);
        let store = ScratchDir::new("slide-config-echo");
        dropterm::core::config::store::save_atomic(
            &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
            &sliding_test_config(),
        )
        .expect("the fixture writes the armed section");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
                shell.inputs.slide_animation_enabled
            })
        })
    }

    #[gpui::test]
    fn a_config_echo_leaves_the_plain_windows_slide_off(cx: &mut gpui::TestAppContext) {
        assert!(!slide_after_a_config_echo(cx, Verdict::PlainWindow));
    }

    #[gpui::test]
    fn a_config_echo_leaves_the_x11_windows_slide_off(cx: &mut gpui::TestAppContext) {
        assert!(!slide_after_a_config_echo(cx, Verdict::X11Window));
    }

    #[gpui::test]
    fn a_config_echo_leaves_the_layer_shells_slide_armed(cx: &mut gpui::TestAppContext) {
        // The control for the two tests above: the echo does hand the
        // armed slide to a surface that can slide, so their `false`
        // is the window-mode patch and not an echo that did nothing.
        assert!(slide_after_a_config_echo(cx, Verdict::LayerShell));
    }

    // --- the served placement (gnome-extension Task 3) ---

    /// What the served-state mirror's placement cell holds after each
    /// of the shell's two publish points: the hand-over of the cell,
    /// and a config echo that moves the placement.
    #[gpui::test]
    fn a_shell_publishes_its_placement_at_the_hand_over_and_at_every_config_echo(
        cx: &mut gpui::TestAppContext,
    ) {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, sliding_test_config(), Verdict::PlainWindow);
        let served = Arc::new(Mutex::new(Placement {
            edge: Edge::Bottom,
            h_align: dropterm::core::config::HAlign::Right,
            slide_animation: false,
        }));
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| shell.serve_placement(&served));
        });

        // The hand-over publishes the placement the shell booted with,
        // over whatever the cell held before — the slide pinned off by
        // the window-mode shell (owner ruling, 2026-11-29), the
        // configuration opting in explicitly (the slide ships off by
        // default, `033d0d2`).
        assert_eq!(
            *served.lock().expect("served placement lock"),
            Placement {
                slide_animation: false,
                ..Placement::default()
            }
        );

        let moved = DropTermConfig {
            edge: Edge::Bottom,
            h_align: dropterm::core::config::HAlign::Left,
            slide_animation_enabled: false,
            ..window_test_config()
        };
        let store = ScratchDir::new("placement-config-echo");
        dropterm::core::config::store::save_atomic(
            &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
            &moved,
        )
        .expect("the fixture writes the moved section");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
            });
        });

        // The echo publishes the config it just applied.
        assert_eq!(
            *served.lock().expect("served placement lock"),
            Placement::from_config(&moved)
        );
    }

    /// The served pin is the window mode's, not the property's: a
    /// layer-shell shell serves the configuration's toggle as it
    /// stands, and both window verdicts serve `false` even when the
    /// configuration asks for the slide (owner ruling, 2026-11-29).
    /// The configuration opts in explicitly — the slide ships off by
    /// default (`033d0d2`), and the point is the config's choice
    /// served through.
    #[gpui::test]
    fn a_window_mode_shell_serves_the_slide_off_and_a_layer_shell_shell_serves_the_config(
        cx: &mut gpui::TestAppContext,
    ) {
        let config = DropTermConfig {
            slide_animation_enabled: true,
            ..window_test_config()
        };
        for (mode, expected) in [
            (Verdict::LayerShell, true),
            (Verdict::PlainWindow, false),
            (Verdict::X11Window, false),
        ] {
            let ((shell, _verbs, _tray, _phase), cx) =
                shell_with_verb_wire_in_mode(cx, config.clone(), mode);
            let served = Arc::new(Mutex::new(Placement::default()));
            cx.update(|_window, cx| {
                shell.update(cx, |shell, _| shell.serve_placement(&served));
            });
            assert_eq!(
                served
                    .lock()
                    .expect("served placement lock")
                    .slide_animation,
                expected,
                "{mode:?}: the served slide toggle"
            );
        }
    }

    /// What [`boot_seed`] observed on one shell.
    #[derive(Debug, PartialEq, Eq)]
    struct BootSeed {
        /// The seed's own result.
        seeded: Result<(), NoDisplay>,
        /// The output the machine retains afterwards.
        retained: Option<(u32, u32)>,
        /// The display the seed could read.
        display: Option<(u32, u32)>,
    }

    /// The boot's retained-output seed, run on a fresh `mode` shell.
    fn boot_seed(cx: &mut gpui::TestAppContext, mode: Verdict) -> BootSeed {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
        cx.update(|_window, cx| {
            let display = primary_output(cx);
            let seeded = seed_window_mode_output(cx, &shell, mode);
            let retained = shell.read(cx).machine.output_size;
            BootSeed {
                seeded,
                retained,
                display,
            }
        })
    }

    fn window_mode_boot_seeds_the_retained_output(cx: &mut gpui::TestAppContext, mode: Verdict) {
        // Window mode has no measuring pass. The boot seeds the
        // machine's retained output from display metadata, and every
        // show after that is the direct open. Without the seed a show
        // asks the executor for a `Measure`, which the plain
        // translation answers with nothing, so no window would open.
        let BootSeed {
            seeded,
            retained,
            display,
        } = boot_seed(cx, mode);
        let display = display.expect("the test session advertises a display");
        assert_eq!(seeded, Ok(()), "{mode:?}: the boot goes on");
        assert_eq!(
            retained,
            Some(display),
            "{mode:?}: the machine retains the display's size"
        );
    }

    #[gpui::test]
    fn a_plain_window_boot_seeds_the_retained_output_from_the_display(
        cx: &mut gpui::TestAppContext,
    ) {
        window_mode_boot_seeds_the_retained_output(cx, Verdict::PlainWindow);
    }

    #[gpui::test]
    fn an_x11_window_boot_seeds_the_retained_output_from_the_display(
        cx: &mut gpui::TestAppContext,
    ) {
        window_mode_boot_seeds_the_retained_output(cx, Verdict::X11Window);
    }

    #[gpui::test]
    fn a_layer_shell_boot_retains_no_output(cx: &mut gpui::TestAppContext) {
        // The layer path never reads display metadata: its measuring
        // pass is the fractional-safe read. The seed leaves it alone
        // and the boot goes on.
        let BootSeed {
            seeded,
            retained,
            display: _,
        } = boot_seed(cx, Verdict::LayerShell);
        assert_eq!(seeded, Ok(()));
        assert_eq!(retained, None);
    }

    /// A dispatched `show` under one window-mode verdict, from the
    /// boot's own seed: the verb alone takes the machine to a shown
    /// window. One pump is the whole show: a measuring pass would
    /// leave the machine in its `Measuring` state with no window.
    fn dispatched_show_opens_a_window_without_a_measuring_pass(
        cx: &mut gpui::TestAppContext,
        mode: Verdict,
    ) {
        let ((shell, verbs, _tray, phase), cx) =
            shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| shell.pending_startup = None);
            seed_window_mode_output(cx, &shell, mode)
                .expect("the test session advertises a display");
        });
        verbs.send(cli::Action::Show).expect("the show verb queues");
        pump_and_apply(&shell, cx);

        let state = cx.update(|_window, cx| shell.read(cx).machine.state);
        let SurfaceState::Shown(handle) = state else {
            panic!("{mode:?}: a dispatched show opens the window outright, got {state:?}");
        };
        assert!(
            cx.update(|_window, cx| shell.read(cx).executor.is_live(handle)),
            "{mode:?}: the show's open landed in the executor's registry"
        );
        assert_eq!(
            *phase.lock().expect("the phase lock"),
            SurfacePhase::Shown,
            "{mode:?}: --is-visible derives shown"
        );
    }

    #[gpui::test]
    fn a_dispatched_show_opens_a_plain_window_without_a_measuring_pass(
        cx: &mut gpui::TestAppContext,
    ) {
        dispatched_show_opens_a_window_without_a_measuring_pass(cx, Verdict::PlainWindow);
    }

    #[gpui::test]
    fn a_dispatched_show_opens_an_x11_window_without_a_measuring_pass(
        cx: &mut gpui::TestAppContext,
    ) {
        dispatched_show_opens_a_window_without_a_measuring_pass(cx, Verdict::X11Window);
    /// The live reload's law (`docs/configuration.md`, "How edits
    /// apply"): a section file that does not parse right now changes
    /// nothing while the app runs. The last good values stay in
    /// effect, the file stays where the editor left it, and nothing
    /// is moved aside: the startup read's quarantine is the startup
    /// read's alone.
    #[gpui::test]
    fn a_live_reload_keeps_the_last_good_config_over_a_file_that_does_not_parse(
        cx: &mut gpui::TestAppContext,
    ) {
        let config = DropTermConfig {
            panel_rail_enabled: true,
            ..DropTermConfig::default()
        };
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
        let store = ScratchDir::new("live-reload-broken");
        let section = store.0.join("config.ron");
        std::fs::write(&section, "((").expect("the fixture writes the broken file");

        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
            });
        });

        let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(rail_stands, "the last good values stay in effect");
        let on_disk = std::fs::read_to_string(&section).expect("the file is still there");
        assert_eq!(on_disk, "((", "the file stays where the editor left it");
        assert!(
            !store.0.join("config.ron.bak").exists(),
            "nothing is moved aside while the app runs"
        );
    }

    /// The same law for a deleted file: nothing changes until the
    /// next start, and the reload writes nothing back.
    #[gpui::test]
    fn a_live_reload_keeps_the_last_good_config_over_a_deleted_file(cx: &mut gpui::TestAppContext) {
        let config = DropTermConfig {
            panel_rail_enabled: true,
            ..DropTermConfig::default()
        };
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
        let store = ScratchDir::new("live-reload-deleted");

        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
            });
        });

        let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(rail_stands, "the last good values stay in effect");
        assert!(
            !store.0.join("config.ron").exists(),
            "the reload writes nothing back"
        );
    }

    /// The other half of the law: the hold ends the moment the file
    /// parses again, and the corrected values apply.
    #[gpui::test]
    fn a_live_reload_applies_the_file_once_it_parses_again(cx: &mut gpui::TestAppContext) {
        let config = DropTermConfig {
            panel_rail_enabled: true,
            ..DropTermConfig::default()
        };
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
        let store = ScratchDir::new("live-reload-corrected");
        let section = store.0.join("config.ron");
        std::fs::write(&section, "((").expect("the fixture writes the broken file");

        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
            });
        });
        let held = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(held, "held while the file does not parse");

        dropterm::core::config::store::save_atomic(&section, &DropTermConfig::default())
            .expect("the editor saves a file that parses");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
            });
        });

        let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(!rail_stands, "the corrected file's values apply");
    }

    // --- a rail write lands at once (rail-settings RT2) ---

    /// A rail write lands on the running config at once (rail-settings
    /// RT2): with no tick pumped and no echo drained, the config the
    /// shell reads already carries the write, and the file holds the
    /// same value.
    #[gpui::test]
    fn a_rail_write_lands_on_the_running_config_before_any_echo(cx: &mut gpui::TestAppContext) {
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        let store = ScratchDir::new("rail-write-at-once");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.write_settings_in(
                    &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                    &store.0,
                );
            });
        });

        let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(
            stands,
            "the running config carries the write with no tick pumped"
        );
        assert!(
            DropTermConfig::load_from(&store.0).panel_rail_enabled,
            "the file holds the same value"
        );
    }

    /// A landed echo changes nothing (rail-settings RT2): the reload
    /// over the same store reads the value the write already landed.
    #[gpui::test]
    fn a_landed_echo_leaves_a_rail_write_as_it_is(cx: &mut gpui::TestAppContext) {
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        let store = ScratchDir::new("rail-write-landed-echo");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.write_settings_in(
                    &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                    &store.0,
                );
            });
        });
        let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(stands, "the write landed first");

        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                let mut actions = Vec::new();
                shell.apply_config_reload(&store.0, &mut actions);
            });
        });

        let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(stands, "a landed echo changes nothing");
    }

    /// The hazard the at-once step exists for (rail-settings RT2). The
    /// echo's quiet window drops the signal of a write that lands
    /// inside it, so without the at-once step the running config would
    /// stay behind the file until a later echo landed. With the window
    /// standing and the signal pending, the drain returns before any
    /// reload, and the running config still carries the write.
    #[gpui::test]
    fn a_rail_write_reaches_the_running_config_inside_the_echo_s_quiet_window(
        cx: &mut gpui::TestAppContext,
    ) {
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        let store = ScratchDir::new("rail-write-quiet-window");
        // The echo's signal, pending. The scaffold drops its sender,
        // so the pin hands the shell a channel of its own.
        let (config_tx, config_rx) = std::sync::mpsc::channel::<()>();
        config_tx.send(()).expect("the signal queues");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.config_changes = config_rx;
                shell.write_settings_in(
                    &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                    &store.0,
                );
                shell.config_quiet_until = Some(Instant::now() + Duration::from_secs(3600));
                // A reload bumps the window's epoch; the drain must not.
                let epoch = shell.settings.config_epoch;
                shell.drain_config_changes(&mut Vec::new());
                assert_eq!(
                    shell.settings.config_epoch, epoch,
                    "the quiet window returns before any reload"
                );
            });
        });

        let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(
            stands,
            "the running config carries the write, though its echo was dropped"
        );
    }

    /// A failed persist applies nothing (rail-settings RT2): the
    /// running config takes a rail write only after the file took it,
    /// so a store that cannot hold the file leaves the config as it
    /// was.
    #[gpui::test]
    fn a_rail_write_that_fails_to_persist_applies_nothing(cx: &mut gpui::TestAppContext) {
        let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        let store = ScratchDir::new("rail-write-failed");
        // A store dir that cannot hold a file: a regular file stands
        // where the directory would be.
        let blocked = store.0.join("blocked");
        std::fs::write(&blocked, b"").expect("the blocker file");
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.write_settings_in(
                    &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                    &blocked,
                );
            });
        });

        let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
        assert!(
            !stands,
            "a write the file did not take never reaches the running config"
        );
    }

    /// The order the two pins above stand on, against the source: the
    /// write path persists through the store first, and lands a rail
    /// write on the running config only after that.
    #[test]
    fn a_rail_write_persists_before_it_lands_on_the_running_config() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
                .expect("the shell source beside the crate root");
        let start = source
            .find("fn write_settings_in(")
            .expect("the write path beside its doc");
        let end = start
            + source[start..]
                .find("\n    }\n")
                .expect("the write path's closing brace");
        let body = &source[start..end];
        let persisted = body
            .find(".persist(")
            .expect("the write path persists through the store");
        let applied = body
            .find(".apply_live(")
            .expect("a rail write lands on the running config");
        assert!(
            persisted < applied,
            "the file takes the write before the running config does:\n{body}"
        );
        assert_eq!(
            body.matches(".apply_live(").count(),
            1,
            "one landing step, in the one write path:\n{body}"
        );
    }

    /// The two press methods, against the source the way the accept
    /// gesture's pin is (rail-settings RT4): each plans against the
    /// live rows before anything else, and writes through
    /// `Shell::write_settings` and nothing else. No pin clicks a row,
    /// because a click writes through the real store.
    #[test]
    fn the_rail_presses_plan_against_the_live_rows_and_write_through_write_settings_alone() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
                .expect("the shell source beside the crate root");
        for method in ["fn rail_section_toggle(", "fn rail_section_move("] {
            let start = source
                .find(method)
                .unwrap_or_else(|| panic!("{method} is gone from the shell"));
            let end = start
                + source[start..]
                    .find("\n    }\n")
                    .unwrap_or_else(|| panic!("{method} has no closing brace"));
            let body = &source[start..end];
            let planned_at = body
                .find("self.rail_setting_rows()")
                .unwrap_or_else(|| panic!("{method} does not plan against the live rows:\n{body}"));
            let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
                panic!("{method} does not write through the one settings write path:\n{body}")
            });
            assert!(
                planned_at < first_write,
                "{method}: the plan against the live rows comes before any write:\n{body}"
            );
            assert_eq!(
                body.matches("self.write_settings(").count(),
                1,
                "{method}: one write, and no second:\n{body}"
            );
            for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
                assert!(
                    !body.contains(other),
                    "{method} must write through `Shell::write_settings` alone; found {other}:\n{body}"
                );
            }
        }
    }

    /// The side panel's toggle verb (rail-settings RT5), against the
    /// source: the verb handoff routes the action to one funnel, and the
    /// funnel reads the live gate before it writes through
    /// `Shell::write_settings` and nothing else. No pin picks the row or
    /// presses the chord, because both write through the real store.
    #[test]
    fn the_side_panel_toggle_verb_reads_the_live_gate_and_writes_through_write_settings_alone() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
                .expect("the shell source beside the crate root");
        let start = source
            .find("pub(crate) fn shell_verb(")
            .expect("the verb handoff beside its doc");
        let end = start
            + source[start..]
                .find("\n    }\n")
                .expect("the handoff's closing brace");
        let handoff = &source[start..end];
        assert!(
            handoff.contains("TermAction::TogglePanelRail =>")
                && handoff.contains("self.toggle_panel_rail(cx)"),
            "the handoff routes the side panel's toggle to its funnel:\n{handoff}"
        );

        let start = source
            .find("fn toggle_panel_rail(")
            .expect("the funnel beside its doc");
        let end = start
            + source[start..]
                .find("\n    }\n")
                .expect("the funnel's closing brace");
        let body = &source[start..end];
        let gate_at = body
            .find("self.config.panel_rail_enabled")
            .unwrap_or_else(|| panic!("the funnel does not read the live gate:\n{body}"));
        let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
            panic!("the funnel does not write through the one settings write path:\n{body}")
        });
        assert!(
            gate_at < first_write,
            "the live gate is read before the write:\n{body}"
        );
        assert_eq!(
            body.matches("self.write_settings(").count(),
            1,
            "one write, and no second:\n{body}"
        );
        for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
            assert!(
                !body.contains(other),
                "the funnel must write through `Shell::write_settings` alone; found {other}:\n{body}"
            );
        }
    }

    #[test]
    fn exit_after_parses_positive_milliseconds_only() {
        use std::time::Duration;
        assert_eq!(
            exit_after_from_env(Some("4000")),
            Some(Duration::from_secs(4))
        );
        assert_eq!(
            exit_after_from_env(Some("  4000\t")),
            Some(Duration::from_secs(4))
        );
        // Unset, empty, non-numeric, and non-positive all mean "run
        // like a real app" — zero especially, so a stray `=0` can't
        // quit at boot.
        assert_eq!(exit_after_from_env(None), None);
        assert_eq!(exit_after_from_env(Some("")), None);
        assert_eq!(exit_after_from_env(Some("soon")), None);
        assert_eq!(exit_after_from_env(Some("0")), None);
        assert_eq!(exit_after_from_env(Some("-5")), None);
    }

    #[test]
    fn the_machine_states_map_onto_the_served_phases() {
        use dropterm::core::intent::SurfaceHandle;
        assert_eq!(phase_of(&SurfaceState::Hidden), SurfacePhase::Hidden);
        assert_eq!(
            phase_of(&SurfaceState::Measuring(SurfaceHandle::next())),
            SurfacePhase::Measuring
        );
        assert_eq!(
            phase_of(&SurfaceState::Shown(SurfaceHandle::next())),
            SurfacePhase::Shown
        );
        assert_eq!(
            phase_of(&SurfaceState::Hiding(SurfaceHandle::next())),
            SurfacePhase::Hiding
        );
    }

    #[test]
    fn drag_walk_positions_parse_strictly() {
        // The walk's affordance: a comma-separated list of absolute
        // window-y pointer positions. Every entry must parse — a
        // malformed list boots no drag walk at all (visibly wrong in
        // a walk log, never silently half-armed).
        assert_eq!(drag_walk_positions(None), None);
        assert_eq!(drag_walk_positions(Some("")), None);
        assert_eq!(drag_walk_positions(Some("   ")), None);
        assert_eq!(drag_walk_positions(Some("216")), Some(vec![216.]));
        assert_eq!(
            drag_walk_positions(Some("216, 240,270 , 305")),
            Some(vec![216., 240., 270., 305.])
        );
        assert_eq!(drag_walk_positions(Some("216,soon,270")), None);
    }

    #[test]
    fn tab_walk_count_defaults_to_one_and_clamps() {
        // The real app's drawer boots one tab; the walk arm adds rows
        // only when it parses, and a runaway count clamps.
        assert_eq!(tab_walk_count(None), 1);
        assert_eq!(tab_walk_count(Some("")), 1);
        assert_eq!(tab_walk_count(Some("soon")), 1);
        assert_eq!(tab_walk_count(Some("0")), 1);
        assert_eq!(tab_walk_count(Some("-3")), 1);
        assert_eq!(tab_walk_count(Some(" 4 ")), 4);
        assert_eq!(tab_walk_count(Some("99")), 16);
    }

    #[test]
    fn theme_identity_tracks_the_scheme_and_mode_not_geometry() {
        use dropterm::core::config::ThemePreference;

        // The reads run under the seam: parallel seam tests force the
        // shared cell for their own bodies, and an unseamed read here
        // would see whichever mode a neighbor holds (the identity
        // comparisons below need every read to agree).
        dropterm::core::system_mode::with_system_mode(true, || {
            let base = DropTermConfig::default();
            let base_id = theme_identity(&resolve_theme(&base, &[]));
            assert_eq!(theme_identity(&resolve_theme(&base, &[])), base_id);

            // A geometry-only edit never re-themes.
            let geometry_only = DropTermConfig {
                height_percent: 70,
                ..DropTermConfig::default()
            };
            assert_eq!(theme_identity(&resolve_theme(&geometry_only, &[])), base_id);

            // A scheme-name edit does.
            let scheme = DropTermConfig {
                color_scheme_dark: "Dracula".to_string(),
                ..DropTermConfig::default()
            };
            assert_ne!(theme_identity(&resolve_theme(&scheme, &[])), base_id);

            // A preference flip changes the mode (System follows the
            // OS mode cell; Light resolves light).
            let pref = DropTermConfig {
                theme_preference: ThemePreference::Light,
                ..DropTermConfig::default()
            };
            assert_ne!(theme_identity(&resolve_theme(&pref, &[])), base_id);
        });
    }

    #[test]
    fn resolve_theme_follows_the_system_mode_cell() {
        // theme-defaults td-2: `System` reads the real OS mode — the
        // cell the portal watch feeds — through the same
        // `effective_is_dark` seam, so a light OS resolves the GitHub
        // Light default and a dark OS the dark one. No literal dark
        // survives at the site.
        use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
        let config = DropTermConfig::default();
        let light =
            dropterm::core::system_mode::with_system_mode(false, || resolve_theme(&config, &[]));
        assert!(!light.dark);
        assert_eq!(light.name, "GitHub Light");
        assert_eq!(
            light.colors[NamedColor::Background],
            Some(Rgb {
                r: 0xFF,
                g: 0xFF,
                b: 0xFF
            })
        );
        let dark =
            dropterm::core::system_mode::with_system_mode(true, || resolve_theme(&config, &[]));
        assert!(dark.dark);
        assert_eq!(dark.name, "GitHub Dark");
        assert_eq!(
            dark.colors[NamedColor::Background],
            Some(Rgb {
                r: 0x0D,
                g: 0x11,
                b: 0x17
            })
        );
    }

    #[test]
    fn a_system_mode_flip_changes_the_identity_a_geometry_edit_does_not() {
        // The revision-bump funnel's decision (the pump stages a
        // re-theme through the identity gate): the *same* config
        // resolves a different identity under each OS mode, while a
        // geometry-only edit under one mode still resolves the same
        // identity — the echo-absorbing gate the flip rides.
        let config = DropTermConfig::default();
        let dark_id = dropterm::core::system_mode::with_system_mode(true, || {
            theme_identity(&resolve_theme(&config, &[]))
        });
        let light_id = dropterm::core::system_mode::with_system_mode(false, || {
            theme_identity(&resolve_theme(&config, &[]))
        });
        assert_ne!(dark_id, light_id);
        let geometry_only = DropTermConfig {
            height_percent: 70,
            ..DropTermConfig::default()
        };
        let geometry_id = dropterm::core::system_mode::with_system_mode(true, || {
            theme_identity(&resolve_theme(&geometry_only, &[]))
        });
        assert_eq!(geometry_id, dark_id);
    }

    #[test]
    fn resolved_theme_colors_agree_with_the_panes_boot_colors() {
        use alacritty_terminal::vte::ansi::NamedColor;

        // One resolution chain: the theme the Kit applies and the
        // colors the pane paints must come from the same glue
        // decisions, or the chrome and the terminal drift apart on a
        // live edit.
        let config = DropTermConfig::default();
        // Both resolutions under one seam hold: parallel seam tests
        // force the shared cell, and two unseamed reads could land on
        // different modes and disagree for no chain reason.
        let (resolved, boot) = dropterm::core::system_mode::with_system_mode(true, || {
            (
                resolve_theme(&config, &[]).colors,
                view::boot_colors(&config, &[]),
            )
        });
        for nc in [
            NamedColor::Background,
            NamedColor::Foreground,
            NamedColor::BrightBlack,
            NamedColor::Blue,
            NamedColor::BrightBlue,
            NamedColor::Red,
            NamedColor::Green,
            NamedColor::Yellow,
            NamedColor::Cyan,
        ] {
            assert_eq!(resolved[nc], boot[nc], "{nc:?} must agree — one chain");
        }
    }

    #[test]
    fn theme_identity_carries_the_resolved_colors() {
        // The theme-files seam's live path: a user scheme file edited
        // in place — or deleted, falling back to the GitHub pair —
        // keeps its stored name and mode. The identity must carry the
        // resolved colors or the stage/apply machine would swallow
        // the change (name-and-mode equality, no re-theme).
        //
        // The fixture rides the loader's own public path (the twin's
        // palette type stays crate-private to the lib): one `Evening`
        // file written into a scratch dir, `load_dir` read back.
        fn evening_scheme(background: &str) -> dropterm::core::theme_files::UserScheme {
            use std::sync::atomic::{AtomicU32, Ordering};
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "dropterm-f2-identity-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir_all(&dir).expect("create scratch dir");
            std::fs::write(
                dir.join("Evening.ron"),
                format!("(foreground: \"#e6edf3\", background: \"{background}\")"),
            )
            .expect("write fixture scheme");
            let schemes = dropterm::core::theme_files::load_dir(&dir);
            std::fs::remove_dir_all(&dir).ok();
            schemes
                .into_iter()
                .next()
                .expect("the fixture scheme loads")
        }
        let config = DropTermConfig {
            color_scheme_dark: "Evening".to_string(),
            ..DropTermConfig::default()
        };
        let worn = theme_identity(&resolve_theme(&config, &[evening_scheme("#1a1b26")]));
        let edited = theme_identity(&resolve_theme(&config, &[evening_scheme("#2a2b3c")]));
        let deleted = theme_identity(&resolve_theme(&config, &[]));
        assert_ne!(worn, edited, "an in-place scheme edit must re-theme");
        assert_ne!(worn, deleted, "a deleted scheme's fallback must re-theme");
    }

    /// One pump whose returned window actions apply at the tick's
    /// App-level point — the test-side twin of the production tick's
    /// apply loop, so intent execution sees the live-surface
    /// registry it guards.
    fn pump_and_apply(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
        let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
        let actions = pumped.actions;
        cx.update(|_, cx| {
            for action in actions {
                apply_action(cx, shell, action);
            }
        });
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the open's whole contract — both hide_on_focus_loss modes, the window, the hide, the return — in one narrative"
    )]
    #[gpui::test]
    fn the_settings_verb_opens_the_window_and_queues_the_hide(cx: &mut gpui::TestAppContext) {
        // The open's contract (settings-window SW3), in both
        // `hide_on_focus_loss` modes (plan amendment 2): exactly one
        // window at the requested page, the handle stored, and the
        // drop-down's explicit hide riding the pane-signal funnel —
        // observed through a live measuring surface, whose destroy
        // intent only executes when the hide truly drained.
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            let shell_phase = Arc::clone(&phase);
            let config = DropTermConfig::default();
            let mut tabs = tab_bar::TabList::default();
            tabs.spawn(false);
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    shell_phase,
                    Arc::new(std::sync::Mutex::new(0u32)),
                    verbs_rx,
                    // The scaffold's startup Toggle: the surface
                    // reaches Measuring so the queued hide has a
                    // live surface to land on.
                    cli::Action::Toggle,
                    tabs,
                    HashMap::new(),
                    config,
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        // The startup show: a real measuring window, adopted into the
        // executor's registry.
        pump_and_apply(&shell, cx);
        assert_eq!(
            *phase.lock().expect("the phase lock"),
            SurfacePhase::Measuring,
            "the scaffold's surface stands measuring before the verb"
        );
        for hide_on_focus_loss in [true, false] {
            cx.update(|_, cx| {
                shell.update(cx, |shell, cx| {
                    shell.config.hide_on_focus_loss = hide_on_focus_loss;
                    cx.notify();
                });
            });
            // The verb rides the deferral, exactly the production
            // chord's path.
            cx.update(|window, cx| {
                let shell = shell.clone();
                shell.update(cx, |shell, cx| {
                    shell.shell_verb(
                        &crate::terminal::input::TermAction::Settings,
                        TabId(0),
                        window,
                        cx,
                    );
                });
            });
            cx.run_until_parked();
            cx.update(|_, cx| {
                let read = shell.read(cx);
                assert!(read.settings.open, "the verb opened settings");
                assert!(
                    read.settings_window.is_some(),
                    "the window's handle is stored"
                );
                assert_eq!(
                    read.settings.page,
                    dropterm::core::settings::SettingsPage::Appearance,
                    "the verb opens at the default page"
                );
            });
            // The queued hide drains at the tick and lands its
            // destroy: the measuring surface is gone (the executor's
            // live-surface guard would panic on a destroy without the
            // hide having truly run).
            pump_and_apply(&shell, cx);
            cx.update(|_, cx| {
                assert!(
                    matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
                    "the hide on open landed in both hide_on_focus_loss modes"
                );
            });
            // The close: the compositor's ✕ route (no cause set).
            cx.update(|_, cx| {
                let handle = shell.read(cx).settings_window.expect("the window stands");
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            });
            cx.run_until_parked();
            cx.update(|_, cx| {
                let read = shell.read(cx);
                assert!(!read.settings.open, "the close reset the open flag");
                assert!(
                    read.settings_window.is_none(),
                    "the close cleared the handle"
                );
            });
            // The close queued the return (a user close): absorb it,
            // so the next iteration's hide lands on a live surface —
            // exactly the production rhythm, the drop-down shown
            // again before settings opens once more.
            pump_and_apply(&shell, cx);
            cx.update(|_, cx| {
                assert!(
                    matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
                    "the close's return brought the surface back"
                );
            });
        }
    }

    #[gpui::test]
    fn a_window_close_returns_the_terminal_and_resets_the_page_state(
        cx: &mut gpui::TestAppContext,
    ) {
        // The close routes' shared landing (settings-window SW3):
        // every route reaches `settings_window_closed` through the
        // observer — the handle clears, the open flag drops, the
        // buffer and the per-open page state reset, and a user close
        // (the explicit route's set cause, or the compositor's ✕
        // where none was set) queues the drop-down's return, observed
        // through the funnel's show.
        let ((shell, _verbs, _signals, phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        // Absorb the scaffold's startup action, so the surface stands
        // hidden for the return's observation.
        cx.update(|_window, cx| shell.update(cx, Shell::pump));

        // Route 1: the explicit close through the stored handle —
        // the cause the in-window handlers set, the removal at App
        // level.
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Keybindings,
                cx,
            );
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                // The per-open state a user leaves behind.
                shell.settings.buffer.set_text(
                    dropterm::core::settings::TextField::Shell,
                    "/bin/tcsh".to_string(),
                );
                shell.settings.keybind_capture = Some("zoom_in".to_string());
                shell.settings.keybind_conflict = Some(("a".to_string(), "b".to_string()));
                cx.notify();
            });
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.settings_close_cause = Some(dropterm::core::settings::CloseCause::User);
            });
            let handle = shell.read(cx).settings_window.expect("the window stands");
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(!read.settings.open, "the open flag dropped");
            assert!(read.settings_window.is_none(), "the handle cleared");
            assert!(
                read.settings.keybind_capture.is_none() && read.settings.keybind_conflict.is_none(),
                "the per-open page state reset"
            );
            let config = read.config.clone();
            assert_eq!(
                read.settings
                    .buffer
                    .text(dropterm::core::settings::TextField::Shell, &config),
                String::new(),
                "the buffer cleared for a fresh reopen"
            );
        });
        // The return: the close queued the Show; the tick answers it
        // and the hidden surface starts its show (the action applies
        // at the tick's App-level point, so the new surface is
        // adopted).
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
                "the user close queued the drop-down's return"
            );
            assert_eq!(
                *phase.lock().expect("the phase lock"),
                SurfacePhase::Measuring,
                "the return's phase is published"
            );
        });

        // Route 2: the compositor's ✕, simulated by removing the
        // window with no cause set — the observer's unset-cause
        // default is a user close.
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Profiles,
                cx,
            );
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings.buffer.set_text(
                    dropterm::core::settings::TextField::Shell,
                    "/bin/tcsh".to_string(),
                );
                cx.notify();
            });
        });
        cx.update(|_, cx| {
            let handle = shell.read(cx).settings_window.expect("the window stands");
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(!read.settings.open, "the ✕ close reset the open flag");
            let config = read.config.clone();
            assert_eq!(
                read.settings
                    .buffer
                    .text(dropterm::core::settings::TextField::Shell, &config),
                String::new(),
                "the ✕ close cleared the buffer too"
            );
        });
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
                "the ✕ close queued the return as well"
            );
        });
    }

    #[gpui::test]
    fn a_show_request_while_the_window_is_open_closes_it_without_a_return(
        cx: &mut gpui::TestAppContext,
    ) {
        // The exclusive pair's other half (settings-window SW4): a
        // show request while the window stands — the show verb here,
        // the toggle from hidden in the second round — supersedes it:
        // the window removes with the `Superseded` cause, the show
        // still runs, and no return is queued (proven by the idle
        // pump after the surface is driven back under: a wrongly
        // queued return would start the show again).
        let ((shell, verbs, signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));

        for round in 0..2 {
            // Open the window; the surface stands hidden.
            cx.update(|_, cx| {
                Shell::open_settings_window(
                    &shell,
                    dropterm::core::settings::SettingsPage::Appearance,
                    cx,
                );
            });
            pump_and_apply(&shell, cx);
            cx.update(|_, cx| {
                let read = shell.read(cx);
                assert!(read.settings_window.is_some(), "the window stands");
                assert!(
                    matches!(read.machine.state, SurfaceState::Hidden),
                    "the surface stands hidden"
                );
            });
            // The show request supersedes the window and runs the
            // show. The scaffold's startup dispatch armed the toggle
            // debounce; a real summon lands well past it, and the
            // test waits the window out explicitly.
            std::thread::sleep(
                dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE
                    + std::time::Duration::from_millis(10),
            );
            let action = if round == 0 {
                cli::Action::Show
            } else {
                cli::Action::Toggle
            };
            verbs.send(action).expect("the show request queues");
            pump_and_apply(&shell, cx);
            cx.update(|_, cx| {
                let read = shell.read(cx);
                assert!(
                    read.settings_window.is_none() && !read.settings.open,
                    "the show request closed the window"
                );
                assert!(
                    matches!(read.machine.state, SurfaceState::Measuring(_)),
                    "the show itself still ran"
                );
                assert!(
                    read.settings_close_cause.is_none(),
                    "the superseded cause was consumed, not left standing"
                );
            });
            // Drive the surface back under; the idle pump then proves
            // the absence: a wrongly queued return would start the
            // show again right here.
            signals
                .send(view::PaneSignal::Hide)
                .expect("the hide queues");
            pump_and_apply(&shell, cx);
            cx.update(|_, cx| {
                assert!(matches!(shell.read(cx).machine.state, SurfaceState::Hidden));
            });
            pump_and_apply(&shell, cx);
            cx.update(|_, cx| {
                assert!(
                    matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
                    "the supersede queued no return — the idle pump finds nothing"
                );
            });
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the sever's whole contract — the show's no-supersede, the open's no-hide, the close's no-return — in one narrative"
    )]
    #[gpui::test]
    fn settings_coexist_leaves_the_pair_independent(cx: &mut gpui::TestAppContext) {
        // The coexist sever (`settings_coexist`, the exclusive pair's
        // opt-out): with the flag on, the window and the drop-down
        // ignore each other — the summon supersedes no window, the
        // open hides no surface, and the close returns nothing.
        // Three observations in one narrative: the show side (a
        // summon with the window standing leaves both standing), the
        // open side (a reopen over a standing surface leaves it
        // standing, where the default pairing would explicitly hide
        // it), and the close side (a user close over a hidden surface
        // leaves it hidden, where the default pairing would return
        // it).
        let ((shell, verbs, _signals, phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        // Absorb the scaffold's startup action: the surface stands
        // hidden, the debounce armed.
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| shell.config.settings_coexist = true);
        });

        // The show side: the window opens first, then the summon —
        // past the debounce — must leave the window standing while
        // the surface shows.
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Dropdown,
                cx,
            );
        });
        pump_and_apply(&shell, cx);
        std::thread::sleep(
            dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE
                + std::time::Duration::from_millis(10),
        );
        verbs.send(cli::Action::Toggle).expect("the summon queues");
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(
                read.settings_window.is_some() && read.settings.open,
                "the summon left the window standing"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the summon showed the surface"
            );
            assert_eq!(
                *phase.lock().expect("the phase lock"),
                SurfacePhase::Measuring,
                "the summon's phase published"
            );
        });

        // The open side: the window closes (a user close), and a
        // reopen while the surface stands must not hide it.
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.settings_close_cause = Some(dropterm::core::settings::CloseCause::User);
            });
            let handle = shell.read(cx).settings_window.expect("the window stands");
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(
                read.settings_window.is_none(),
                "the close cleared the handle"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the close queued no return — the standing surface stands"
            );
        });
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Dropdown,
                cx,
            );
        });
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings_window.is_some(), "the window stands again");
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the reopen left the standing surface alone (no explicit hide)"
            );
        });

        // The close side: hide the surface (a real toggle, past the
        // debounce — the window stays standing through it), then a
        // user close must leave it hidden.
        std::thread::sleep(
            dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE
                + std::time::Duration::from_millis(10),
        );
        verbs.send(cli::Action::Toggle).expect("the hide queues");
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(
                matches!(read.machine.state, SurfaceState::Hidden),
                "the toggle hid the surface"
            );
            assert!(
                read.settings_window.is_some(),
                "the hide left the window standing"
            );
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.settings_close_cause = Some(dropterm::core::settings::CloseCause::User);
            });
            let handle = shell.read(cx).settings_window.expect("the window stands");
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        });
        cx.run_until_parked();
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(
                read.settings_window.is_none(),
                "the close cleared the handle"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Hidden),
                "the coexist close returned nothing — the surface stays hidden"
            );
            assert!(
                !read.settings.hid_terminal,
                "the hid-at-open flag was consumed at the close"
            );
        });
    }

    #[gpui::test]
    fn a_trigger_while_open_switches_the_page_without_a_second_window(
        cx: &mut gpui::TestAppContext,
    ) {
        // The one-window branch (settings-window SW3, assumption 7):
        // a trigger naming a page while the window stands switches
        // the page and activates instead of opening a second window.
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
        });
        let windows_before = cx.update(|_, cx| cx.windows().len());
        let first = cx.update(|_, cx| shell.read(cx).settings_window);
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Keybindings,
                cx,
            );
        });
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).settings_window,
                first,
                "the same window stands"
            );
            assert_eq!(
                shell.read(cx).settings.page,
                dropterm::core::settings::SettingsPage::Keybindings,
                "the trigger switched the page"
            );
            assert_eq!(
                cx.windows().len(),
                windows_before,
                "no second window opened"
            );
        });
    }

    /// A chip wears the rule its class names (panel-bands decision
    /// 13): the builtin `chip.attention` rule reaches the failed
    /// command's chip through the palette's `attention` token, a
    /// plugin's `chip.remote` rule reaches its own chip alone, and a
    /// chip with no class keeps the plain foreground.
    #[test]
    fn a_chip_wears_the_rule_its_class_names() {
        use alacritty_terminal::term::color::Colors;
        use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
        use dropterm::core::slots::PanelChip;
        use dropterm::core::style_engine::{
            Rule, RuleOrigin, StyleSet, parse_declarations, parse_selector,
        };
        let mut engine = StyleSet::default();
        engine.set_builtin(crate::dialog_slot::builtin_rules());
        let parsed = parse_declarations(&serde_json::json!({ "color": "green" }));
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        engine.replace_manifest(vec![Rule {
            origin: RuleOrigin::Manifest {
                plugin: "tabber".to_owned(),
            },
            selector: parse_selector("chip.remote").expect("parses"),
            declarations: parsed.declarations,
        }]);
        let mut colors = Colors::default();
        colors[NamedColor::Red] = Some(Rgb {
            r: 200,
            g: 40,
            b: 40,
        });
        colors[NamedColor::Green] = Some(Rgb {
            r: 40,
            g: 200,
            b: 40,
        });
        let fg = tab_bar::hsla(245, 245, 245);
        let palette = crate::band::ScriptPalette::resolve(&colors, fg, tab_bar::hsla(10, 10, 10));
        let chip = |class: Option<&str>| PanelChip {
            chip: "c".to_owned(),
            text: Some("x".to_owned()),
            spans: None,
            badge: None,
            tip: None,
            class: class.map(str::to_owned),
            copy: None,
            action: None,
        };
        let failed = chip_vm("v", &chip(Some("attention")), &engine, &palette, fg);
        assert_eq!(
            failed.runs[0].color,
            tab_bar::hsla(200, 40, 40),
            "the builtin rule's token resolves to the scheme's bright-or-plain red"
        );
        let remote = chip_vm("v", &chip(Some("remote")), &engine, &palette, fg);
        assert_eq!(
            remote.runs[0].color,
            tab_bar::hsla(40, 200, 40),
            "the plugin's rule reaches its own chip"
        );
        let plain = chip_vm("v", &chip(None), &engine, &palette, fg);
        assert_eq!(
            plain.runs[0].color, fg,
            "a chip with no class keeps the look"
        );
    }

    /// The nav's page hooks (settings-window SW5): lowercase,
    /// hyphenated — the static forms the debug-bounds lookups take,
    /// one per page in page order.
    const NAV_PAGE_HOOKS: [&str; 11] = [
        "settings-nav-appearance",
        "settings-nav-window",
        "settings-nav-tabs",
        "settings-nav-side-panel",
        "settings-nav-dropdown",
        "settings-nav-terminal",
        "settings-nav-auto-complete",
        "settings-nav-advanced",
        "settings-nav-profiles",
        "settings-nav-keybindings",
        "settings-nav-plugins",
    ];

    #[gpui::test]
    fn the_window_lists_eleven_pages_under_three_headers(cx: &mut gpui::TestAppContext) {
        // The Obsidian shape's nav (settings-window SW5): eleven page
        // rows under three headers, the open page marked, and no
        // Status bar row (panel-bands PB17: the chips band answers to
        // no key). Every hook resolves to real bounds in the settings
        // window's own frame — the render proof the headless tests
        // can actually take.
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let mut settings = gpui::VisualTestContext::from_window(handle.expect("the window"), cx);
        for hook in NAV_PAGE_HOOKS {
            assert!(
                settings.debug_bounds(hook).is_some(),
                "{hook} rendered no row"
            );
        }
        assert!(
            settings.debug_bounds("settings-nav-status-bar").is_none(),
            "the old band's page renders no row"
        );
        for header in [
            "settings-nav-header-terminal",
            "settings-nav-header-profiles-keys",
            "settings-nav-header-plugins",
        ] {
            assert!(
                settings.debug_bounds(header).is_some(),
                "{header} rendered no group header"
            );
        }
        // The open page carries the active hook; the bounds sit inside
        // its own row's.
        let active = settings
            .debug_bounds("settings-nav-active")
            .expect("the open page is marked");
        let row = settings
            .debug_bounds("settings-nav-appearance")
            .expect("the appearance row");
        assert!(
            row.contains(&active.center()),
            "the active mark sits on the open page's row"
        );
    }

    /// The Side panel page's first card (rail-settings spec): the
    /// rail's switch, painted in the window at its own page. The page
    /// is a plain body like the Plugins page, so the proof the
    /// headless tests can take is the card's bounds in the frame.
    #[gpui::test]
    fn the_side_panel_page_paints_the_rail_switch(cx: &mut gpui::TestAppContext) {
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_window, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::SidePanel,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let mut page =
            gpui::VisualTestContext::from_window(handle.expect("the settings window"), cx);
        draw_a_frame(&mut page);
        page.debug_bounds("settings-rail-switch")
            .expect("the rail's switch card painted");
    }

    /// The Side panel page of a settings window over `shell`, drawn
    /// once: the rail rows' render pins.
    fn side_panel_page_over(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        cx.update(|cx| register_settings_close_watcher(cx, shell));
        cx.update(|cx| {
            Shell::open_settings_window(
                shell,
                dropterm::core::settings::SettingsPage::SidePanel,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|cx| shell.read(cx).settings_window);
        let mut page =
            gpui::VisualTestContext::from_window(handle.expect("the settings window"), cx);
        draw_a_frame(&mut page);
        page
    }

    /// The hooks' rows stand top to bottom: each starts at or below
    /// the end of the one before it.
    fn assert_stacked_in_order(
        page: &mut gpui::VisualTestContext,
        hooks: &[&'static str],
        because: &str,
    ) {
        let mut end = None;
        for hook in hooks {
            let bounds = page
                .debug_bounds(hook)
                .unwrap_or_else(|| panic!("{hook} rendered nothing: {because}"));
            if let Some(end) = end {
                assert!(
                    bounds.origin.y >= end,
                    "{hook} stands above the row before it: {because}"
                );
            }
            end = Some(bounds.origin.y + bounds.size.height);
        }
    }

    /// The shell's one read for the page (rail-settings RT3): the
    /// running list, the registry's views, and the open channels. With
    /// the list unset every standing section is a row in today's
    /// order, ticked.
    #[gpui::test]
    fn the_shell_lists_the_rail_s_sections_for_the_side_panel_page(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        let rows = cx.update(|cx| shell.read(cx).rail_setting_rows());
        assert_eq!(
            rows.iter()
                .map(|row| (row.address.as_str(), row.label.as_str()))
                .collect::<Vec<_>>(),
            [
                ("tasks", "Tasks"),
                ("toolkit/build", "build"),
                ("toolkit/zz-sentinel", "zz-sentinel"),
            ],
            "today's order: the view, then the channels in creation order, the fixture's sentinel last"
        );
        assert!(
            rows.iter().all(|row| row.ticked && row.loaded),
            "an unset list ticks every standing section"
        );
    }

    /// The page's rows with the list unset (rail-settings RT3): one
    /// row per standing section in page order, each carrying its
    /// toggle and its Up and Down; nothing unticked, nothing not
    /// loaded, and no empty line.
    #[gpui::test]
    fn the_side_panel_page_lists_the_rail_s_rows_in_page_order(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        let mut page = side_panel_page_over(&shell, cx);

        page.debug_bounds("settings-rail-list")
            .expect("the list card");
        assert_stacked_in_order(
            &mut page,
            &[
                "settings-rail-row-tasks",
                "settings-rail-row-toolkit/build",
                "settings-rail-row-toolkit/zz-sentinel",
            ],
            "today's order, a row per standing section",
        );
        for hook in [
            "settings-rail-up-tasks",
            "settings-rail-down-tasks",
            "settings-rail-up-toolkit/build",
            "settings-rail-down-toolkit/build",
        ] {
            page.debug_bounds(hook)
                .unwrap_or_else(|| panic!("{hook} rendered no button"));
        }
        assert_no_hook(
            &mut page,
            &[
                "settings-rail-empty",
                "settings-rail-unticked-tasks",
                "settings-rail-not-loaded-toolkit/build",
            ],
            "an unset list ticks and loads every row",
        );
    }

    /// A set list on the page (rail-settings RT3): the list's order
    /// with a not-loaded row in its place, then the sections the list
    /// leaves out, unticked. Each mark stands on its own kind of row
    /// alone.
    #[gpui::test]
    fn a_set_list_marks_its_unticked_and_not_loaded_rows(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["ghost/panel", "toolkit/build"]));
            });
        });
        let mut page = side_panel_page_over(&shell, cx);

        assert_stacked_in_order(
            &mut page,
            &[
                "settings-rail-row-ghost/panel",
                "settings-rail-row-toolkit/build",
                "settings-rail-row-tasks",
                "settings-rail-row-toolkit/zz-sentinel",
            ],
            "the list's order, then the unlisted sections in the rail's own order",
        );
        for hook in [
            "settings-rail-not-loaded-ghost/panel",
            "settings-rail-unticked-tasks",
            "settings-rail-unticked-toolkit/zz-sentinel",
        ] {
            page.debug_bounds(hook)
                .unwrap_or_else(|| panic!("{hook} rendered nothing"));
        }
        assert_no_hook(
            &mut page,
            &[
                "settings-rail-empty",
                "settings-rail-unticked-ghost/panel",
                "settings-rail-unticked-toolkit/build",
                "settings-rail-not-loaded-tasks",
                "settings-rail-not-loaded-toolkit/build",
            ],
            "a mark stands on its own kind of row alone",
        );
    }

    /// Nothing to list (rail-settings RT3): the page says so in one
    /// muted line under the switch, and lays no card.
    #[gpui::test]
    fn the_side_panel_page_says_so_when_no_section_stands(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("rail-page-empty");
        let plugins = dir.0.join("plugins");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        let mut page = side_panel_page_over(&shell, cx);

        page.debug_bounds("settings-rail-switch")
            .expect("the switch stands, whatever the list holds");
        page.debug_bounds("settings-rail-empty")
            .expect("the empty line");
        assert_no_hook(&mut page, &["settings-rail-list"], "no card without a row");
    }

    // --- the walk fixture, verified headlessly (rail-settings RT7) ---

    /// The owner's walk fixture: one plugin, `rail-settings-walk`, that
    /// activates at startup (a manifest whose `activation` is empty
    /// resolves to lazy). It registers the view `tasks` with two rows
    /// and opens the channels `build` and `deploy`. Both consts are the
    /// walk handoff's files, byte for byte.
    const RAIL_SETTINGS_WALK_MANIFEST: &str =
        r#"{ "name": "Rail settings walk", "activation": ["on_startup"] }"#;

    const RAIL_SETTINGS_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
\n\
d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
  return { rows = {\n\
    { text = 'ship the review' },\n\
    { text = 'water the plant' },\n\
  } }\n\
end)\n\
\n\
local build = d.output('build')\n\
build:line('compile started')\n\
build:line('compile done')\n\
\n\
local deploy = d.output('deploy')\n\
deploy:line('deploy started')";

    /// A Shell over the walk fixture with its load landed whole: both
    /// channels open, the registry reported, and the view's answer in.
    fn shell_over_rail_settings_walk(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let dir = ScratchDir::new("rail-settings-walk");
        let plugins = dir.0.join("plugins");
        let plugin = plugins.join("rail-settings-walk");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.json"), RAIL_SETTINGS_WALK_MANIFEST)
            .expect("the manifest writes");
        std::fs::write(plugin.join("plugin.lua"), RAIL_SETTINGS_WALK_SCRIPT)
            .expect("the script writes");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                output_lines(shell, "rail-settings-walk", "deploy").is_some()
                    && shell.panel_views.iter().any(|view| view.id == "tasks")
            }),
            "the load lands: both channels open and the registry reports"
        );
        // The view's content comes from the host's ask, which the
        // paneless shell has no pump to send.
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .any(|section| section.id == "tasks")
            }),
            "the view's answer lands"
        );
        shell
    }

    /// The walk's rows over the exact files the handoff shows
    /// (rail-settings RT7). Row 1: with the list unset the page's rows
    /// are today's order, every one ticked. Row 2: its two presses,
    /// planned against the fixture's own rows, give the list the row
    /// says `config.ron` carries. Row 3's page: a set list puts the
    /// not-loaded row first, leaves `deploy` ticked, and `tasks` and
    /// `build` unticked. Only the walk shows the painted page, the
    /// click through to the file and the rail, the palette's row and
    /// the bound chord, and the restart.
    #[gpui::test]
    fn the_walk_fixture_lists_its_sections_in_today_s_order(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_rail_settings_walk(cx);

        // Row 1: the list is unset, so the page lists today's order.
        let rows = cx.update(|cx| shell.read(cx).rail_setting_rows());
        assert_eq!(
            rows.iter()
                .map(|row| row.address.as_str())
                .collect::<Vec<_>>(),
            [
                "tasks",
                "rail-settings-walk/build",
                "rail-settings-walk/deploy"
            ],
            "today's order: the view, then the channels in creation order"
        );
        assert!(
            rows.iter().all(|row| row.ticked && row.loaded),
            "with the list unset nothing is hidden and nothing is not loaded"
        );

        // Row 2: untick `tasks`, then press Up on `deploy` against the
        // rows the first press leaves.
        let untick = plan_rail_section_toggle(&rows, "tasks", false)
            .expect("the first press writes the standing list without the row");
        assert_eq!(
            untick,
            section_list(&["rail-settings-walk/build", "rail-settings-walk/deploy"]),
            "the whole standing list, without the unticked row"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(untick);
            });
        });
        let rows = cx.update(|cx| shell.read(cx).rail_setting_rows());
        let after_up = plan_rail_section_move(
            &rows,
            "rail-settings-walk/deploy",
            dropterm::core::settings::ReorderDirection::Up,
        )
        .expect("a ticked row with a ticked row above it moves");
        assert_eq!(
            after_up,
            section_list(&["rail-settings-walk/deploy", "rail-settings-walk/build"]),
            "the list the walk row says config.ron carries"
        );

        // Row 3's page: the list names an id nothing stands behind.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["ghost/panel", "rail-settings-walk/deploy"]));
            });
        });
        let mut page = side_panel_page_over(&shell, cx);
        assert_stacked_in_order(
            &mut page,
            &[
                "settings-rail-row-ghost/panel",
                "settings-rail-row-rail-settings-walk/deploy",
                "settings-rail-row-tasks",
                "settings-rail-row-rail-settings-walk/build",
            ],
            "the list's order, then the unlisted sections in the rail's own order",
        );
        for hook in [
            "settings-rail-not-loaded-ghost/panel",
            "settings-rail-unticked-tasks",
            "settings-rail-unticked-rail-settings-walk/build",
        ] {
            page.debug_bounds(hook)
                .unwrap_or_else(|| panic!("{hook} rendered nothing"));
        }
        assert_no_hook(
            &mut page,
            &[
                "settings-rail-unticked-rail-settings-walk/deploy",
                "settings-rail-not-loaded-rail-settings-walk/deploy",
            ],
            "`deploy` is ticked and loaded",
        );
    }

    #[gpui::test]
    fn a_nav_click_swaps_the_page_and_writes_nothing(cx: &mut gpui::TestAppContext) {
        // The nav's contract (settings-window SW5): a click swaps the
        // content pane, writes nothing to the config, and keeps an
        // in-flight draft — the buffered state the reopen-fresh rule
        // clears only on close.
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                // An in-flight draft the page turn must keep.
                shell.settings.buffer.set_text(
                    dropterm::core::settings::TextField::Shell,
                    "/bin/tcsh".to_string(),
                );
                cx.notify();
            });
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let mut settings = gpui::VisualTestContext::from_window(handle.expect("the window"), cx);
        let row = settings
            .debug_bounds("settings-nav-profiles")
            .expect("the profiles row rendered");
        settings.simulate_click(row.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Profiles,
                "the click swapped the page"
            );
            let config = read.config.clone();
            assert_eq!(
                read.settings
                    .buffer
                    .text(dropterm::core::settings::TextField::Shell, &config),
                "/bin/tcsh",
                "the in-flight draft survived the page turn"
            );
        });
    }

    // --- the sidebar search (settings-search SS2) ---

    /// The SS2 rig: the signal-wire shell, the close watcher, and the
    /// settings window standing open at `page` — the shape every
    /// search test drives.
    fn search_rig(
        cx: &mut gpui::TestAppContext,
        page: dropterm::core::settings::SettingsPage,
    ) -> (
        Entity<Shell>,
        gpui::VisualTestContext,
        &mut gpui::VisualTestContext,
    ) {
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(&shell, page, cx);
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let settings = gpui::VisualTestContext::from_window(handle.expect("the window"), cx);
        (shell, settings, cx)
    }

    #[gpui::test]
    fn an_empty_query_lists_every_page(cx: &mut gpui::TestAppContext) {
        // Acceptance: an empty query shows the search box, every
        // page, and the full page — the window unfiltered.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
        assert!(
            settings.debug_bounds("settings-search").is_some(),
            "the search box rendered in the nav's header slot"
        );
        for hook in NAV_PAGE_HOOKS {
            assert!(
                settings.debug_bounds(hook).is_some(),
                "{hook} rendered no row"
            );
        }
        for header in [
            "settings-nav-header-terminal",
            "settings-nav-header-profiles-keys",
        ] {
            assert!(
                settings.debug_bounds(header).is_some(),
                "{header} rendered no group header"
            );
        }
        assert!(
            settings.debug_bounds("settings-row-font_name").is_some(),
            "the font row rendered"
        );
        assert!(
            settings.debug_bounds("settings-row-opacity").is_some(),
            "the opacity row rendered"
        );
        // The query is empty, so nothing about the shell's search
        // state moved.
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings.search.is_empty());
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Appearance
            );
        });
    }

    #[gpui::test]
    fn a_query_narrows_the_nav_and_the_rows(cx: &mut gpui::TestAppContext) {
        // Acceptance: a query leaves only the pages with a match in
        // the nav, under their headers (a header with no visible page
        // hides), and only the matching rows in the content pane.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("font size".to_string(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-nav-appearance").is_some(),
            "the matching page stays in the nav"
        );
        assert!(
            settings.debug_bounds("settings-nav-profiles").is_none(),
            "a page without a match leaves the nav"
        );
        assert!(
            settings
                .debug_bounds("settings-nav-header-terminal")
                .is_some(),
            "a header with a visible page stays"
        );
        assert!(
            settings
                .debug_bounds("settings-nav-header-profiles-keys")
                .is_none(),
            "a header with no visible page hides"
        );
        assert!(
            settings.debug_bounds("settings-row-font_size").is_some(),
            "the matching row rendered"
        );
        assert!(
            settings.debug_bounds("settings-row-opacity").is_none(),
            "a row without a match left the pane"
        );
    }

    #[gpui::test]
    fn a_toggle_in_a_filtered_row_writes(cx: &mut gpui::TestAppContext) {
        // Acceptance: a control in a filtered row still writes
        // through the single path — the filtered switch's press lands
        // in the store of the test's own.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Dropdown);
        let store = ScratchDir::new("settings-search-toggle");
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("focus".to_string(), cx);
            });
        });
        cx.run_until_parked();
        let toggle = settings
            .debug_bounds("settings-toggle-hide_on_focus_loss")
            .expect("the filtered toggle rendered");
        settings.simulate_click(toggle.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        let written = dropterm::core::config::store::load::<DropTermConfig>(
            &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        )
        .expect("the toggle's press persisted the section");
        assert!(
            !written.hide_on_focus_loss,
            "the filtered toggle wrote the flip (the default is on)"
        );
    }

    #[gpui::test]
    fn no_match_shows_the_empty_state(cx: &mut gpui::TestAppContext) {
        // Acceptance: no match shows a state naming the query and
        // nothing else — no pages, no rows — and the search itself
        // never writes.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
        let store = ScratchDir::new("settings-search-no-match");
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("zzqqx".to_string(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-no-match").is_some(),
            "the empty state rendered"
        );
        assert!(
            settings.debug_bounds("settings-nav-appearance").is_none(),
            "no page lists in the nav"
        );
        assert!(
            settings
                .debug_bounds("settings-nav-header-terminal")
                .is_none(),
            "no header lists either"
        );
        assert!(
            settings.debug_bounds("settings-row-font_name").is_none(),
            "no page row renders behind the state"
        );
        assert!(
            !store
                .0
                .join(dropterm::core::config::store::SETTINGS_FILE)
                .exists(),
            "the search wrote nothing"
        );
    }

    #[gpui::test]
    fn clearing_the_query_restores_the_pages_and_the_selection(cx: &mut gpui::TestAppContext) {
        // Acceptance: clearing restores every page and lands on the
        // page the selection rule names — the page picked during the
        // search, else the page open before it was typed.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
        // "tab" matches the Tabs page and the Keybindings page's
        // binding rows; the pick goes to the former, a section page
        // whose full rows carry hooks the assertion can read.
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("tab".to_string(), cx);
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.set_settings_page(dropterm::core::settings::SettingsPage::Tabs, cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-nav-appearance").is_none(),
            "the query still narrows the nav before the clear"
        );
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search(String::new(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-nav-appearance").is_some(),
            "every page is back after the clear"
        );
        assert!(
            settings.debug_bounds("settings-row-tab_position").is_some(),
            "the picked page's full rows are back after the clear"
        );
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).settings.page,
                dropterm::core::settings::SettingsPage::Tabs,
                "the picked page wins the clear"
            );
        });
        // The origin leg: a query typed and cleared with no pick
        // returns to the page that was open when it started — now the
        // Tabs page itself.
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("tab".to_string(), cx);
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search(String::new(), cx);
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).settings.page,
                dropterm::core::settings::SettingsPage::Tabs,
                "no pick returns to the origin page"
            );
        });
    }

    #[gpui::test]
    fn the_keybindings_page_under_a_query_hides_its_own_search_box(cx: &mut gpui::TestAppContext) {
        // SS3: under the sidebar's query the Keybindings page answers
        // with its own rows (the predicate its own box uses) and
        // hides its own box — two search boxes on one page would
        // compete. The own text survives untouched and governs again
        // when the global query clears.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
        // The page's own query first: it narrows the page's rows.
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.keybind_search("select".to_string(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-keybind-search").is_some(),
            "the page's own box renders with no global query"
        );
        assert!(
            settings
                .debug_bounds("settings-keybind-row-select_all")
                .is_some(),
            "the own query narrows the page's rows"
        );
        // The global query takes the page over: the own box hides,
        // the rows answer the global query.
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("copy".to_string(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-keybind-search").is_none(),
            "the page's own box hides under the global query"
        );
        assert!(
            settings.debug_bounds("settings-keybind-row-copy").is_some(),
            "the page's rows answer the global query"
        );
        assert!(
            settings
                .debug_bounds("settings-keybind-row-select_all")
                .is_none(),
            "a row the global query misses leaves the page"
        );
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).settings.keybind_search,
                "select",
                "the own query text survives the detour"
            );
        });
        // The global query clears: the box returns, the own text
        // governs again.
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search(String::new(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-keybind-search").is_some(),
            "the own box returns when the global query clears"
        );
        assert!(
            settings
                .debug_bounds("settings-keybind-row-select_all")
                .is_some(),
            "the own text governs the rows again"
        );
        assert!(
            settings.debug_bounds("settings-keybind-row-copy").is_none(),
            "a row the own text misses stays hidden"
        );
    }

    #[gpui::test]
    fn escape_clears_the_query_and_leaves_the_window_open(cx: &mut gpui::TestAppContext) {
        // SS3 (spec assumption 6): Escape with a non-empty query
        // clears it and the window stands; with an empty one it goes
        // on to the next layer — the close.
        let (shell, mut settings, cx) =
            search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings_search("font".to_string(), cx);
            });
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-nav-profiles").is_none(),
            "the query narrowed the nav"
        );
        // Escape's dispatch (the SW7 layering test's shape): the
        // action the keymap's Escape binding fires in the
        // settings-window context — the fixture registers no keymap,
        // so the test binds the same line production's boot does.
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let _ = handle
            .expect("the window stands")
            .update(cx, |_, window, cx| {
                window.dispatch_action(
                    Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
                    cx,
                );
            });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-nav-profiles").is_some(),
            "the clear restored every page"
        );
        cx.update(|_, cx| {
            assert!(
                shell.read(cx).settings.search.is_empty(),
                "Escape cleared the query"
            );
            assert!(
                shell.read(cx).settings_window.is_some(),
                "the window stands after the query's Escape"
            );
        });
        // The query is empty now: Escape goes on to the next layer.
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let _ = handle
            .expect("the window stands for the second Escape")
            .update(cx, |_, window, cx| {
                window.dispatch_action(
                    Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
                    cx,
                );
            });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(
                shell.read(cx).settings_window.is_none(),
                "the empty query's Escape closed the window"
            );
        });
    }

    #[test]
    fn the_nav_click_writes_nothing() {
        // The nav is navigation (settings-window SW5): its one job is
        // swapping the content pane — the single write path must stay
        // out of its click handler, pinned against the source the way
        // the band chrome's builder is.
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
                .expect("the settings source beside the crate root");
        let start = source
            .find("fn nav_column(")
            .expect("the nav's builder beside its doc");
        let body = &source[start
            ..source[start..]
                .find("\n    fn ")
                .map(|at| start + at)
                .expect("the next method closes the builder's slice")];
        assert!(
            !body.contains("write_settings"),
            "the nav click must never write config:\n{body}"
        );
    }

    #[gpui::test]
    fn escape_cancels_a_profile_draft_before_closing(cx: &mut gpui::TestAppContext) {
        // Escape's layering in the window (settings-window SW7): an
        // open profile draft cancels first — the window stands, the
        // draft is gone — and only the next Escape closes, queuing
        // the return.
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Profiles,
                cx,
            );
        });
        // An open draft.
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                    mode: dropterm::core::settings::ProfileDraftMode::Add,
                    name: "half-typed".to_string(),
                    command: String::new(),
                    cwd: String::new(),
                    scheme: None,
                    font_size: String::new(),
                    scrollback: String::new(),
                    env_rows: Vec::new(),
                    errors: Vec::new(),
                });
                cx.notify();
            });
        });
        // The first Escape: the draft cancels, the window stands.
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let _ = handle
            .expect("the window stands")
            .update(cx, |_, window, cx| {
                window.dispatch_action(
                    Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
                    cx,
                );
            });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(
                read.settings.profile_draft.is_none(),
                "the first Escape canceled the draft"
            );
            assert!(read.settings_window.is_some(), "the window stood");
            assert!(read.settings.open, "the window stands");
        });
        // The second Escape: the window closes and the return rides.
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let _ = handle
            .expect("the window stands")
            .update(cx, |_, window, cx| {
                window.dispatch_action(
                    Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
                    cx,
                );
            });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings_window.is_none(), "the second Escape closed");
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
                "the surface stands hidden before the tick"
            );
        });
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
                "the close's return brought the surface back"
            );
        });
    }

    #[gpui::test]
    fn leaving_the_profiles_page_clears_the_draft(cx: &mut gpui::TestAppContext) {
        // Leaving Profiles (settings-window SW7): the draft and any
        // armed delete clear — core's apply_profile_draft_transition
        // finally gains its caller — whatever route swaps the page.
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Profiles,
                cx,
            );
        });
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                    mode: dropterm::core::settings::ProfileDraftMode::Add,
                    name: "unsaved".to_string(),
                    command: String::new(),
                    cwd: String::new(),
                    scheme: None,
                    font_size: String::new(),
                    scrollback: String::new(),
                    env_rows: Vec::new(),
                    errors: Vec::new(),
                });
                shell.settings.profile_delete_armed = Some(0);
                cx.notify();
            });
        });
        // The nav route out of Profiles.
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
        });
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Appearance
            );
            assert!(
                read.settings.profile_draft.is_none(),
                "the draft cleared on leaving Profiles"
            );
            assert!(
                read.settings.profile_delete_armed.is_none(),
                "the armed delete cleared too"
            );
        });
    }

    #[gpui::test]
    fn the_capture_holds_the_keyboard_in_the_window(cx: &mut gpui::TestAppContext) {
        // A capture armed from the window (settings-window SW7): the
        // capture handle focuses in that window — the pane's claim
        // never reaches across, the window's key context holds the
        // keyboard while the capture stands.
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Keybindings,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let mut settings = gpui::VisualTestContext::from_window(handle.expect("the window"), cx);
        // Arm a capture through the handler the row drives: the
        // capture handle takes the keyboard inside the window that
        // tracks it.
        settings.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.keybind_capture_start("zoom_in".to_string(), window, cx);
            });
        });
        settings.update(|window, cx| {
            let capture = shell.read(cx).settings_capture_focus.clone();
            assert!(
                capture.is_focused(window),
                "the capture handle holds the keyboard in the settings window"
            );
        });
    }

    #[gpui::test]
    fn the_boot_onboarding_check_opens_fresh_and_stays_shut_bound_or_retired(
        cx: &mut gpui::TestAppContext,
    ) {
        // The boot consultation's arms (onboarding-wizard spec;
        // pinned at the settings-window handoff after the fresh
        // dev-config boot panicked on the old inline shape): nothing
        // bound and nothing settled, the summon page is owed and the
        // wizard opens; each page's flag retires its own page, and
        // nothing opens once every page holds — the walk's later
        // pages are settled in the fixture, so these two arms isolate
        // the summon page's own facts. The check itself must run at
        // App level — the old shape ran `open_onboarding` inside a
        // shell update and panicked on its own snapshot read.
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();

        // Fresh: the flow owes, one window opens.
        let ((shell, ..), cx) = {
            let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
            ((shell, verbs, signals, phase), cx)
        };
        cx.update(|_, cx| {
            let before = cx.windows().len();
            crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
            assert_eq!(
                cx.windows().len(),
                before + 1,
                "a fresh config opens the onboarding window"
            );
        });

        // Bound: the key retires the summon page; with the walk's
        // later pages settled too, nothing is owed and nothing opens.
        let ((shell2, ..), cx) = {
            let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
            ((shell, verbs, signals, phase), cx)
        };
        cx.update(|_, cx| {
            shell2.update(cx, |shell, cx| {
                shell.settings.summon.display = vec!["Ctrl+Shift+Q".to_string()];
                shell.config.onboarding_autocomplete_settled = true;
                cx.notify();
            });
            let before = cx.windows().len();
            crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
            assert_eq!(cx.windows().len(), before, "a bound key opens nothing");
        });

        // Retired: the flag retires the flow too — the arm settles
        // the walk's third page itself and does not rely on the
        // bound arm's fixture, so a fresh shell here stays green.
        cx.update(|_, cx| {
            shell2.update(cx, |shell, cx| {
                shell.settings.summon.display = Vec::new();
                shell.config.onboarding_dismissed = true;
                shell.config.onboarding_autocomplete_settled = true;
                cx.notify();
            });
            let before = cx.windows().len();
            crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
            assert_eq!(cx.windows().len(), before, "a retired flow opens nothing");
        });
    }

    #[gpui::test]
    fn a_cold_boot_lands_on_the_suggestions_page_and_a_rich_boot_opens_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        // The boot's two arms for the walk's third page
        // (onboarding-autocomplete criterion 7): with the summon page
        // settled, the extension not askable, the mode `Native`, and
        // the flag false, the suggestions page is owed and the wizard
        // opens on it; the same boot in `Rich` owes nothing — the page
        // is never offered while the mode is already on (R5) — and
        // nothing opens.
        let ((shell, ..), cx) = {
            let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
            ((shell, verbs, signals, phase), cx)
        };
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.config.onboarding_dismissed = true;
                cx.notify();
            });
            let before = cx.windows().len();
            crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
            assert_eq!(
                cx.windows().len(),
                before + 1,
                "a native boot owing only the suggestions page opens the wizard"
            );
            assert!(
                shell.read(cx).standing_wizard().is_some(),
                "the window that opened is the wizard's"
            );
            let view = shell
                .read(cx)
                .wizard_view()
                .expect("the standing wizard's view");
            assert_eq!(
                view.read(cx).current_page(),
                Some(dropterm::core::onboarding::Page::Suggestions),
                "the wizard opened on the suggestions page"
            );
        });

        // The same boot in `Rich`: nothing is owed, nothing opens.
        let ((shell2, ..), cx) = {
            let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
            ((shell, verbs, signals, phase), cx)
        };
        cx.update(|_, cx| {
            shell2.update(cx, |shell, cx| {
                shell.config.onboarding_dismissed = true;
                shell.config.input_mode = dropterm::core::config::InputMode::Rich;
                cx.notify();
            });
            let before = cx.windows().len();
            crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
            assert_eq!(cx.windows().len(), before, "a rich boot opens nothing");
            assert!(
                shell2.read(cx).standing_wizard().is_none(),
                "no wizard stands over a rich boot"
            );
        });
    }

    #[gpui::test]
    fn a_show_signal_runs_the_show_funnel(cx: &mut gpui::TestAppContext) {
        // The settings return's wire (settings-window SW2): the tick
        // answers a `PaneSignal::Show` with `show_intent` — a hidden
        // surface starts its show (no measurement retained in the
        // scaffold, so the measuring pass opens), a shown or
        // measuring one is left alone (the same handle stands), and
        // the phase is published for the served-state mirror.
        let ((shell, _verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        // Absorb the scaffold's startup action first, so the signal
        // pump below is purely the funnel's answer.
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            assert!(matches!(shell.read(cx).machine.state, SurfaceState::Hidden));
        });
        signals
            .send(view::PaneSignal::Show)
            .expect("the return queues");
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
                "the hidden surface started its show on the signal"
            );
        });
        assert_eq!(
            *phase.lock().expect("the phase lock"),
            SurfacePhase::Measuring,
            "the show's phase is published"
        );
        // A redundant return while the surface is on its way: the
        // funnel's own guard leaves it alone — the same handle, no
        // second start.
        let handle_before = cx.update(|_, cx| match shell.read(cx).machine.state {
            SurfaceState::Measuring(handle) => handle,
            other => panic!("the surface left Measuring: {other:?}"),
        });
        signals
            .send(view::PaneSignal::Show)
            .expect("the second return queues");
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            assert!(
                matches!(
                    shell.read(cx).machine.state,
                    SurfaceState::Measuring(h) if h == handle_before
                ),
                "a redundant Show leaves the on-its-way surface alone"
            );
        });
    }

    #[gpui::test]
    fn a_return_is_not_dropped_by_the_toggle_debounce(cx: &mut gpui::TestAppContext) {
        // The funnel rule the return rides (settings-window SW2): the
        // tick answers `PaneSignal::Show` with `show_intent`, never
        // through `dispatch` — so a return that follows a summon
        // quickly (the window opened, hid the surface, and closed
        // again inside the debounce window) cannot be dropped the way
        // a dispatch-shaped verb would be. The scaffold's first pump
        // absorbs the startup action (Hide here — the surface stays
        // hidden) and arms the debounce exactly as any accepted verb
        // does; the control dispatch inside the window proves the
        // guard is genuinely standing before the return bypasses it.
        let ((shell, verbs, signals, _phase), cx) = shell_with_signal_wire(cx);
        // Absorb the startup action: the debounce is armed now, the
        // surface hidden.
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            assert!(matches!(shell.read(cx).machine.state, SurfaceState::Hidden));
        });
        // The control: a dispatch-shaped show inside the debounce
        // window is dropped — the guard is genuinely armed.
        verbs.send(cli::Action::Show).expect("the show verb queues");
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
                "a dispatch-shaped show inside the window is dropped by the debounce"
            );
        });
        // The return, still inside the same debounce window: the tick
        // answers it with `show_intent` and the hidden surface starts
        // its show anyway.
        signals
            .send(view::PaneSignal::Show)
            .expect("the return queues");
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            assert!(
                matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
                "the return started the show despite the armed debounce"
            );
        });
    }

    // The live-opacity fix's model half: the fleet's baseline is the
    // booted config's own opacity (not a hard-coded full alpha), the
    // tick's apply point consumes a staged pass exactly once and
    // records what it landed, and an idle tick retunes nothing. The
    // echo half (the watcher's reload staging the pass) needs a real
    // config dir — the manual walk's row.
    #[gpui::test]
    fn an_opacity_edit_stages_one_fleet_retune(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let config = DropTermConfig {
            opacity: 80,
            ..DropTermConfig::default()
        };
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tab_bar::TabList::default(),
                    HashMap::new(),
                    config.clone(),
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    // The tray drain rides empty in these scaffolds
                    // (the quit-decision helper wires a live one).
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    // The Lua host rides dormant here: no command is
                    // ever sent, so no thread, no scan, no log.
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).rendered_opacity,
                80,
                "the booted fleet's baseline is the config's own opacity"
            );
        });

        // The staged pass lands once and records; the staging empties.
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| shell.pending_opacity = Some(40));
            shell.update(cx, Shell::apply_pending_opacity);
        });
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            assert_eq!(
                shell.rendered_opacity, 40,
                "the pass lands the staged value"
            );
            assert!(
                shell.pending_opacity.is_none(),
                "the pass consumes its staging"
            );
        });

        // An idle tick retunes nothing.
        cx.update(|_, cx| shell.update(cx, Shell::apply_pending_opacity));
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).rendered_opacity,
                40,
                "an idle tick must not retune"
            );
        });
    }

    // The live-font fix's fleet pass, the opacity test's own shape:
    // the booted baseline is the config's own `font_name` (the raw
    // stored value; resolution happens at the apply), the tick's
    // apply point consumes a staged edit exactly once — resolving
    // the name once and landing it on the band's font — and an idle
    // tick retunes nothing. The panes' own retune is the view test's
    // pin (`a_pane_boots_in_the_configured_family_and_a_live_edit_lands`);
    // the echo half needs a real config dir — the manual walk's row.
    #[gpui::test]
    fn a_font_edit_stages_one_fleet_retune(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let config = DropTermConfig::default();
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tab_bar::TabList::default(),
                    HashMap::new(),
                    config.clone(),
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    // The tray drain rides empty in these scaffolds
                    // (the quit-decision helper wires a live one).
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    // The Lua host rides dormant here: no command is
                    // ever sent, so no thread, no scan, no log.
                    dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).rendered_font_family,
                config.font_name,
                "the booted fleet's baseline is the config's own font_name"
            );
        });

        // The staged pass lands once — resolving the name (an unheld
        // one falls back) — records it, and retunes the band's font
        // with the panes.
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.pending_font_family = Some("Dropterm Unheld Test Face".to_string());
            });
            shell.update(cx, Shell::apply_pending_font);
        });
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            assert_eq!(
                shell.rendered_font_family, "Dropterm Unheld Test Face",
                "the pass lands the staged value"
            );
            assert!(
                shell.pending_font_family.is_none(),
                "the pass consumes its staging"
            );
            let expected = crate::terminal::host::resolve_family(
                cx.text_system(),
                Some("Dropterm Unheld Test Face"),
            );
            assert_eq!(
                shell.band_font.family.as_ref(),
                expected,
                "the band retunes to the resolved family"
            );
        });

        // An idle tick retunes nothing.
        cx.update(|_, cx| shell.update(cx, Shell::apply_pending_font));
        cx.update(|_, cx| {
            assert!(
                shell.read(cx).pending_font_family.is_none(),
                "an idle tick must not retune"
            );
        });
    }

    // --- the script-segment shell wiring (status-segments, SG2) ---

    /// A per-test scratch dir under the system temp dir, removed
    /// best-effort on drop (the lua-host suite's own shape).
    struct ScratchDir(std::path::PathBuf);

    thread_local! {
        /// The scratch dirs the mount harnesses build their fixtures
        /// in, kept for the test thread's own life. A `ScratchDir`
        /// removes itself on drop, and the interpreter loads a plugin
        /// on its own thread after the mount returns: a dir that was a
        /// harness local was gone before the scan, and the host found
        /// an empty plugins dir and no listener.
        static KEPT_SCRATCH: std::cell::RefCell<Vec<ScratchDir>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    /// Hand a scratch dir to the keeper: it lives as long as the test.
    fn keep_scratch(dir: ScratchDir) {
        KEPT_SCRATCH.with(|kept| kept.borrow_mut().push(dir));
    }

    impl ScratchDir {
        fn new(tag: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = format!(
                "dropterm-shell-segments-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&path).expect("create scratch dir");
            Self(path)
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// A paneless Shell over a chosen plugins dir — the segment
    /// wiring's own scaffold (the paste walk's construction minus the
    /// window: no pane means no inputs, and the drain/state path
    /// needs none).
    fn shell_over_plugins(
        plugins: std::path::PathBuf,
        cx: &mut gpui::TestAppContext,
    ) -> Entity<Shell> {
        shell_over_plugins_with_state(plugins, &absent_panels_state(), cx)
    }

    /// A `panels.ron` path nothing wrote: the state file's defaults,
    /// and never the owner's real file.
    fn absent_panels_state() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("dropterm-panels-absent-{}.ron", std::process::id()))
    }

    /// `shell_over_plugins` over a chosen band state file.
    fn shell_over_plugins_with_state(
        plugins: std::path::PathBuf,
        panels_state: &std::path::Path,
        cx: &mut gpui::TestAppContext,
    ) -> Entity<Shell> {
        shell_over_host(
            dropterm::core::lua_host::LuaHost::new(plugins),
            panels_state,
            cx,
        )
    }

    /// A Shell over the host `boot` builds (panel-bands): the dir's
    /// host carrying the binary's embedded plugins, which every load
    /// puts first.
    fn shell_over_the_boot_host(
        plugins: std::path::PathBuf,
        cx: &mut gpui::TestAppContext,
    ) -> Entity<Shell> {
        shell_over_host(
            dropterm::core::lua_host::LuaHost::with_embedded(
                plugins,
                dropterm::core::plugins_manifest::core_plugins(),
            ),
            &absent_panels_state(),
            cx,
        )
    }

    /// A paneless Shell over a chosen host and band state file — the
    /// scaffold every shell pin builds on.
    fn shell_over_host(
        lua_host: dropterm::core::lua_host::LuaHost,
        panels_state: &std::path::Path,
        cx: &mut gpui::TestAppContext,
    ) -> Entity<Shell> {
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let config = DropTermConfig::default();
        cx.update(|cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tab_bar::TabList::default(),
                    HashMap::new(),
                    config.clone(),
                    signals_tx,
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    lua_host,
                    std::sync::mpsc::channel::<()>().1,
                    panels_state,
                )
            })
        })
    }

    /// A plugin dir whose one plugin's manifest declares the `bands`
    /// array `bands`, and nothing else.
    fn declare_bands(dir: &ScratchDir, bands: &str) {
        let plugin = dir.0.join("plugins").join("toolkit");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            format!(r#"{{ "bands": [{bands}] }}"#),
        )
        .expect("the manifest");
    }

    /// The bands the shell lays for a shown drop-down with every
    /// view's answer landed, at `anchor`: `(id, edge, height)`, read
    /// through the shell's own stand rule, the strip band's included.
    fn standing_bands(shell: &Shell, anchor: Edge) -> Vec<(String, crate::panels::BandEdge, u32)> {
        shell
            .standing(anchor)
            .into_iter()
            .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
            .collect()
    }

    /// The scan's bands the set holds, hidden ones left out, as
    /// `(id, edge, height)`: what a file or a rescan made of the
    /// declarations, whatever stands. The strip band, the set's own,
    /// is left out: it has its own pins.
    fn held_bands(shell: &Shell) -> Vec<(String, crate::panels::BandEdge, u32)> {
        shell
            .bands
            .standing(Edge::Top, |id| {
                id != dropterm::core::plugins_manifest::SHELL_BAND_ID
            })
            .into_iter()
            .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
            .collect()
    }

    /// The shell reads its bands from the path it was given
    /// (panel-bands): the manifest's declarations merged with the
    /// remembered state, a declared band with no entry at its
    /// defaults.
    #[gpui::test]
    fn the_shell_reads_its_bands_from_the_path_it_was_given(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("bands-state");
        declare_bands(
            &dir,
            r#"{ "id": "build", "edge": "top" }, { "id": "chips" }"#,
        );
        let (plugins, state) = (dir.0.join("plugins"), dir.0.join("panels.ron"));
        std::fs::write(
            &state,
            crate::panels::PanelsFile {
                version: crate::panels::PANELS_VERSION,
                bands: std::collections::BTreeMap::from([(
                    "chips".to_owned(),
                    crate::panels::BandState {
                        edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                        hidden: false,
                        height_px: 40,
                    },
                )]),
            }
            .encode(),
        )
        .expect("the state file");
        keep_scratch(dir);
        let shell = shell_over_plugins_with_state(plugins, &state, cx);
        let standing = cx.update(|cx| held_bands(shell.read(cx)));
        assert_eq!(
            standing
                .iter()
                .map(|(id, edge, height)| (id.as_str(), *edge, *height))
                .collect::<Vec<_>>(),
            [
                ("build", crate::panels::BandEdge::Top, 28),
                ("chips", crate::panels::BandEdge::Top, 40),
            ],
            "`build` at its declared edge and default height, `chips` as its entry remembers it"
        );
    }

    /// A rescan re-declares the bands from the fresh scan
    /// (panel-bands): a band still declared keeps its state, one that
    /// left goes, and a new one starts at its defaults.
    #[gpui::test]
    fn a_rescan_redeclares_the_bands_from_the_fresh_scan(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("bands-rescan");
        declare_bands(&dir, r#"{ "id": "build" }, { "id": "chips" }"#);
        let (plugins, state) = (dir.0.join("plugins"), dir.0.join("panels.ron"));
        std::fs::write(
            &state,
            crate::panels::PanelsFile {
                version: crate::panels::PANELS_VERSION,
                bands: std::collections::BTreeMap::from([(
                    "chips".to_owned(),
                    crate::panels::BandState {
                        edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                        hidden: false,
                        height_px: 40,
                    },
                )]),
            }
            .encode(),
        )
        .expect("the state file");
        keep_scratch(dir);
        let shell = shell_over_plugins_with_state(plugins.clone(), &state, cx);

        let manifest = plugins.join("toolkit").join("plugin.json");
        std::fs::write(
            &manifest,
            r#"{ "bands": [{ "id": "logs", "edge": "bottom" }, { "id": "chips" }] }"#,
        )
        .expect("the edited manifest");
        cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
        let standing = cx.update(|cx| held_bands(shell.read(cx)));
        assert_eq!(
            standing
                .iter()
                .map(|(id, edge, height)| (id.as_str(), *edge, *height))
                .collect::<Vec<_>>(),
            [
                ("logs", crate::panels::BandEdge::Bottom, 28),
                ("chips", crate::panels::BandEdge::Top, 40),
            ],
            "`build` left, `logs` is new, and `chips` kept what the file remembered"
        );
    }

    /// With bands declared and remembered, the column is a bandless
    /// shell's while no view is seated in a band (panel-bands): a
    /// band nothing sits in lays nothing and costs no height.
    #[gpui::test]
    fn the_column_is_a_bandless_shells_while_no_view_is_seated_in_a_band(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let plain_dir = ScratchDir::new("bands-column-plain");
        let plain = shell_over_plugins(plain_dir.0.join("plugins"), cx);
        keep_scratch(plain_dir);
        let banded_dir = ScratchDir::new("bands-column-banded");
        declare_bands(
            &banded_dir,
            r#"{ "id": "chips" }, { "id": "build", "edge": "top" }"#,
        );
        let banded = shell_over_plugins(banded_dir.0.join("plugins"), cx);
        keep_scratch(banded_dir);
        let mut plain_visual = draw_rail_probe(&plain, cx);
        let mut banded_visual = draw_rail_probe(&banded, cx);
        for selector in ["probe-root", "probe-column"] {
            assert_eq!(
                banded_visual.debug_bounds(selector),
                plain_visual.debug_bounds(selector),
                "{selector}"
            );
        }
    }

    /// A Shell over one plugin that declares the band `build` and
    /// seats a view in it beside two rail views, drained until every
    /// view's answer lands: the ask names the band's view too.
    fn shell_with_a_band_seated_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let dir = ScratchDir::new("band-seat");
        let plugin = dir.0.join("plugins").join("toolkit");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
        )
        .expect("the manifest");
        let script = [
            "local d = require('dropterm')",
            "d.panel_view('rail', { container = 'right-rail', title = 'Rail' }, function()",
            "  return { rows = { { text = 'in the rail' } } }",
            "end)",
            "d.panel_view('other', { container = 'right-rail', title = 'Other' }, function()",
            "  return { rows = { { text = 'also in the rail' } } }",
            "end)",
            "d.panel_view('inband', { container = 'build', title = 'In band' }, function()",
            "  return { rows = { { text = 'in the band' } } }",
            "end)",
        ]
        .join("\n")
            + &format!("\nd.output('{OUTPUT_SENTINEL}')");
        std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
        let shell =
            shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_views.len() == 3),
            "the registry's report lands: three views, the band's among them"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                ["rail", "other", "inband"]
                    .iter()
                    .all(|id| shell.panel_rail.has_content(id))
            }),
            "every view answers the ask, the band's too"
        );
        shell
    }

    /// A view seated in a band is still asked, and is the rail's in no
    /// way (panel-bands): it paints no rail section, stands in no Side
    /// panel page row, and no gap line names it.
    #[gpui::test]
    fn a_band_seated_view_is_still_asked_and_is_never_the_rails(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_band_seated_view(cx);
        let asked = cx.update(|cx| shell.read(cx).panel_rail.due_views());
        assert_eq!(
            asked,
            ["rail", "other", "inband"],
            "the ask names every view, one trip for all"
        );
        let mut visual = rail_on(&shell, cx);
        assert!(
            visual.debug_bounds("panel-view-rail").is_some(),
            "a rail view paints its section"
        );
        assert!(
            visual.debug_bounds("panel-view-inband").is_none(),
            "a band view paints no rail section"
        );
        let rows: Vec<String> = cx.update(|cx| {
            shell
                .read(cx)
                .rail_setting_rows()
                .into_iter()
                .map(|row| row.address)
                .collect()
        });
        assert_eq!(
            rows,
            ["rail", "other", "toolkit/zz-sentinel"],
            "the page lists the rail's views and its channel, and the band's view never"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["rail"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: \
                         [\"other\", \"toolkit/zz-sentinel\"]"],
                    "the gap line names the rail view left out, and the band's view never"
                );
            });
        });
    }

    // --- the ask's two inputs in the shell (panel-bands, PB5) ---

    /// A Shell over one plugin that declares the band `chips`, seats
    /// in it a view answering the mirror's `scrolled_back`, counts
    /// the asks in a rail view, and opens a channel on each `wake`;
    /// drained to the registry's report, the first ask the test's.
    fn shell_over_a_mirror_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let dir = ScratchDir::new("mirror-view");
        let plugin = dir.0.join("plugins").join("toolkit");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
        )
        .expect("the manifest");
        let script = [
            "local d = require('dropterm')",
            "local asks = 0",
            "d.panel_view('chips', { container = 'chips', title = 'Chips' }, function(ctx)",
            "  return { rows = { { text = 'scrolled ' .. tostring(ctx.scrolled_back) } } }",
            "end)",
            "d.panel_view('rail', { container = 'right-rail', title = 'Rail' }, function()",
            "  asks = asks + 1",
            "  return { rows = { { text = 'ask ' .. asks } } }",
            "end)",
            "d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)",
        ]
        .join("\n")
            + &format!("\nd.output('{OUTPUT_SENTINEL}')");
        std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
        let shell =
            shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_views.len() == 2),
            "the registry's report lands: two views"
        );
        shell
    }

    /// The drop-down shown, the way the tick finds a real show: the
    /// machine reads Shown and the show detector runs, which arms one
    /// ask (panel-bands).
    fn show_the_surface(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.machine.state =
                    SurfaceState::Shown(dropterm::core::intent::SurfaceHandle::next());
                shell.clear_activity_on_show(cx);
            });
        });
    }

    /// A view's last text row, as `last_text_row` reads the `search`
    /// view's.
    fn view_text(shell: &Shell, view: &str) -> Option<String> {
        let laid = shell
            .panel_rail
            .sections_laid(&dropterm::core::style_engine::StyleSet::default());
        let section = laid.iter().find(|section| section.id == view)?;
        Some(laid_text_row(section.rows.last()?).runs[0].text.clone())
    }

    /// The ask carries the mirror the shell holds (panel-bands): a
    /// band view's answer reads it, a rail view's does not, and a
    /// refresh with no pane empties it.
    #[gpui::test]
    fn the_ask_carries_the_mirror_the_shell_holds(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_mirror_view(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.status_mirror = serde_json::json!({ "scrolled_back": 7 });
                shell.panel_ask_tick();
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.panel_rail.has_content("chips") && shell.panel_rail.has_content("rail")
            }),
            "both views answer the ask"
        );
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert_eq!(
                view_text(shell, "chips").as_deref(),
                Some("scrolled 7"),
                "the band view reads the mirror"
            );
            assert_eq!(view_text(shell, "rail").as_deref(), Some("ask 1"));
        });
        cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
        cx.update(|cx| {
            assert_eq!(
                shell.read(cx).status_mirror,
                serde_json::Value::Null,
                "no pane, no facts: the mirror empties"
            );
        });
    }

    /// While the drop-down is hidden a pull asks nothing, and the
    /// hidden-to-shown turn arms one ask, which spends (panel-bands
    /// ruling 20).
    #[gpui::test]
    fn hidden_a_pull_asks_nothing_and_the_show_arms_one_ask(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_mirror_view(cx);
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                view_text(shell, "rail").as_deref() == Some("ask 1")
            }),
            "the boot ask lands"
        );

        // Hidden: the pull in front of the wake sends no ask, so the
        // serial host serves the wake with the counter unmoved.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.note_dirty();
                shell.panel_ask_tick();
            });
        });
        wake_the_host(&shell, cx, 1);
        assert!(
            drain_until(cx, &shell, |shell| channel_stands(
                shell, "toolkit", "woke-1"
            )),
            "the wake behind the pull is served"
        );
        cx.update(|cx| {
            assert_eq!(
                view_text(shell.read(cx), "rail").as_deref(),
                Some("ask 1"),
                "hidden, the pull asked nothing"
            );
        });

        // The show: one ask, and then no second.
        show_the_surface(&shell, cx);
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                view_text(shell, "rail").as_deref() == Some("ask 2")
            }),
            "the show's ask lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        wake_the_host(&shell, cx, 2);
        assert!(
            drain_until(cx, &shell, |shell| channel_stands(
                shell, "toolkit", "woke-2"
            )),
            "the wake behind the spent ask is served"
        );
        cx.update(|cx| {
            assert_eq!(
                view_text(shell.read(cx), "rail").as_deref(),
                Some("ask 2"),
                "the show armed one ask, and it spent"
            );
        });
    }

    // --- the band in the shell (panel-bands, PB6) ---

    /// A Shell over one plugin that declares the band `chips` and
    /// seats in it the view `chips`, whose answer's rows are `rows`
    /// and a text row naming the chip presses its handler has seen;
    /// beside the `neighbor`, which names every `slot-event` it
    /// hears. Drained until the view's answer lands, the surface
    /// shown.
    /// `shell_over_a_chipped_band` over a chosen band state file.
    fn shell_over_a_chipped_band_at(
        cx: &mut gpui::TestAppContext,
        rows: &str,
        state: &std::path::Path,
    ) -> Entity<Shell> {
        let dir = ScratchDir::new("chipped-band");
        let plugin = dir.0.join("plugins").join("toolkit");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
        )
        .expect("the manifest");
        let script = [
            "local d = require('dropterm')",
            "local seen = {}",
            "d.on('slot-event', function(p)",
            "  if p.kind == 'chip:press' then seen[#seen + 1] = p.element_id end",
            "end)",
            "d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)",
            "d.panel_view('chips', { container = 'chips', title = 'Chips' }, function()",
            "  return { rows = {",
            rows,
            "    { text = 'saw ' .. table.concat(seen, ',') },",
            "  } }",
            "end)",
        ]
        .join("\n")
            + &format!("\nd.output('{OUTPUT_SENTINEL}')");
        std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
        let neighbor = dir.0.join("plugins").join("neighbor");
        std::fs::create_dir_all(&neighbor).expect("the neighbor dir");
        std::fs::write(
            neighbor.join("plugin.lua"),
            concat!(
                "local d = require('dropterm')\n",
                "d.on('slot-event', function(p)\n",
                "  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))\n",
                "end)"
            ),
        )
        .expect("the neighbor");
        let shell = shell_over_plugins_with_state(dir.0.join("plugins"), state, cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| !shell.panel_views.is_empty()),
            "the registry's report lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_rail.has_content("chips")),
            "the view's answer lands"
        );
        show_the_surface(&shell, cx);
        shell
    }

    fn shell_over_a_chipped_band(cx: &mut gpui::TestAppContext, rows: &str) -> Entity<Shell> {
        shell_over_a_chipped_band_at(cx, rows, &absent_panels_state())
    }

    /// The three chips the pins click: a copy, an action, and a
    /// plain press.
    const THREE_CHIPS: &str = "    { chip = 'cwd', text = '~/src', copy = '/home/u/src', tip = 'Click to copy the path' },\n    \
         { chip = 'jump', text = '↑ 12', action = 'scroll_to_bottom' },\n    \
         { chip = 'state', text = 'idle', tip = 'Click to tell the plugin' },";

    /// Three press chips too wide for a 150 px column.
    const WIDE_PRESS_CHIPS: &str = "    { chip = 'alpha', text = 'aaaaaaaaaaaaaaaaaaaa' },\n    \
         { chip = 'bravo', text = 'bbbbbbbbbbbbbbbbbbbb' },\n    \
         { chip = 'charlie', text = 'cccccccccccccccccccc' },";

    /// The shell's standing bands painted as a root, in a column of
    /// an optional fixed width: the headless render proof for a band,
    /// since the real column needs a live pane.
    struct BandProbe {
        shell: Entity<Shell>,
        column: Option<f32>,
    }

    impl gpui::Render for BandProbe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let bands = self
                .shell
                .update(cx, |shell, cx| shell.standing_bands(None, cx));
            let column = div()
                .size_full()
                .debug_selector(|| "probe-column".to_owned())
                .children(bands.into_iter().map(|(_, band)| band));
            let column: gpui::AnyElement = match self.column {
                Some(width) => div().w(px(width)).child(column).into_any_element(),
                None => column.into_any_element(),
            };
            div()
                .size_full()
                .debug_selector(|| "probe-root".to_owned())
                .child(column)
        }
    }

    /// Open a band probe over the shell and paint two frames: the
    /// first records each band's laid width, the second fits against it.
    fn draw_band_probe(
        shell: &Entity<Shell>,
        column: Option<f32>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        let probe = cx.update(|cx| {
            cx.new(|_| BandProbe {
                shell: shell.clone(),
                column,
            })
        });
        let window = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(800.), px(80.)),
                    })),
                    ..Default::default()
                },
                |_window, _cx| probe.clone(),
            )
            .expect("the window opens")
        });
        let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
        draw_a_frame(&mut visual);
        draw_a_frame(&mut visual);
        visual
    }

    /// Click a painted element's center.
    fn click_selector(visual: &mut gpui::VisualTestContext, selector: &'static str) {
        let bounds = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"));
        visual.simulate_click(bounds.center(), gpui::Modifiers::default());
        visual.run_until_parked();
    }

    /// Ask the views again through the tick, as the pump would on a
    /// shown surface.
    fn re_ask(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.note_dirty();
                shell.panel_ask_tick();
            });
        });
    }

    /// The view's own account of the chip presses it has seen, read
    /// after the wake `n` behind the re-ask is served.
    fn saw_after(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) -> String {
        re_ask(shell, cx);
        wake_the_host(shell, cx, n);
        assert!(
            drain_until(cx, shell, |shell| channel_stands(
                shell,
                "toolkit",
                &format!("woke-{n}")
            )),
            "the wake behind the ask is served"
        );
        cx.update(|cx| view_text(shell.read(cx), "chips").expect("the view answers"))
    }

    /// A band's chips lay in registration order under their own
    /// selectors, inside the band at its default height (panel-bands).
    #[gpui::test]
    fn a_bands_chips_lay_in_registration_order_under_their_own_selectors(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
        let mut visual = draw_band_probe(&shell, None, cx);
        let band = visual.debug_bounds("band-chips").expect("the band painted");
        assert_eq!(band.size.height, px(28.0), "one row at the default height");
        let chips = [
            "band-chip-chips-cwd",
            "band-chip-chips-jump",
            "band-chip-chips-state",
        ]
        .map(|selector| {
            let bounds = visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} painted"));
            assert!(
                bounds.origin.x >= band.origin.x
                    && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width
                    && bounds.origin.y >= band.origin.y
                    && bounds.origin.y + bounds.size.height <= band.origin.y + band.size.height,
                "{selector} paints inside the band: {bounds:?} in {band:?}"
            );
            bounds
        });
        assert!(
            chips[0].origin.x < chips[1].origin.x && chips[1].origin.x < chips[2].origin.x,
            "registration order, left to right"
        );
    }

    /// A `copy` chip's click writes the clipboard and flashes the
    /// chip; an `action` chip's click copies nothing; neither sends
    /// anything to Lua (panel-bands decision 7).
    #[gpui::test]
    fn a_copy_chip_click_writes_the_clipboard_and_an_action_chip_sends_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
        let mut visual = draw_band_probe(&shell, None, cx);
        click_selector(&mut visual, "band-chip-chips-cwd");
        assert_eq!(
            cx.update(|cx| cx.read_from_clipboard())
                .and_then(|copied| copied.text()),
            Some("/home/u/src".to_owned()),
            "the copy chip wrote its value"
        );
        let flashing = |cx: &mut gpui::TestAppContext| {
            cx.update(|cx| {
                shell
                    .read(cx)
                    .chip_copied
                    .as_ref()
                    .map(|(key, _)| (key.view.clone(), key.chip.clone()))
            })
        };
        assert_eq!(
            flashing(cx),
            Some(("chips".to_owned(), "cwd".to_owned())),
            "the chip flashes"
        );
        // The flashing chip still lays, its `✓` measured in the fit.
        draw_a_frame(&mut visual);
        assert!(visual.debug_bounds("band-chip-chips-cwd").is_some());

        click_selector(&mut visual, "band-chip-chips-jump");
        assert_eq!(
            cx.update(|cx| cx.read_from_clipboard())
                .and_then(|copied| copied.text()),
            Some("/home/u/src".to_owned()),
            "the action chip copied nothing"
        );
        assert_eq!(
            saw_after(&shell, cx, 1),
            "saw ",
            "neither click reached Lua"
        );
        cx.update(|cx| {
            assert!(
                output_seats(shell.read(cx))
                    .iter()
                    .all(|(_, name)| !name.starts_with("neighbor-saw")),
                "the neighbor heard nothing: {:?}",
                output_seats(shell.read(cx))
            );
        });
    }

    /// A chip with neither `copy` nor `action` reaches its view's
    /// owning plugin alone (panel-bands decision 7): the owner's
    /// handler sees `chip:press`, the neighbor hears nothing.
    #[gpui::test]
    fn a_press_chip_click_reaches_the_owner_alone(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
        let mut visual = draw_band_probe(&shell, None, cx);
        click_selector(&mut visual, "band-chip-chips-state");
        assert_eq!(
            saw_after(&shell, cx, 1),
            "saw state",
            "the owner saw the press"
        );
        cx.update(|cx| {
            assert!(
                output_seats(shell.read(cx))
                    .iter()
                    .all(|(_, name)| !name.starts_with("neighbor-saw")),
                "the neighbor heard nothing: {:?}",
                output_seats(shell.read(cx))
            );
        });
    }

    /// With the column narrower than the window, the shape the side
    /// rail gives, the band fits against its own laid width: the chips
    /// past what it holds drop, the last one ends inside the band, and
    /// a click lands on the chip under the pointer (the spec's success
    /// criterion 12).
    #[gpui::test]
    fn a_narrow_column_fits_the_band_to_its_own_width_and_a_click_lands_on_the_chip_under_the_pointer(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, WIDE_PRESS_CHIPS);
        let mut visual = draw_band_probe(&shell, Some(150.0), cx);
        let band = visual.debug_bounds("band-chips").expect("the band painted");
        assert_eq!(
            band.size.width,
            px(150.0),
            "the band is its column's width, not the window's"
        );
        assert!(
            visual.debug_bounds("band-chip-chips-bravo").is_none()
                && visual.debug_bounds("band-chip-chips-charlie").is_none(),
            "the chips past what the column holds dropped"
        );
        let alpha = visual
            .debug_bounds("band-chip-chips-alpha")
            .expect("the first chip elides into the row");
        assert!(
            alpha.origin.x + alpha.size.width <= band.origin.x + band.size.width,
            "the last chip ends inside the band: {alpha:?} in {band:?}"
        );
        click_selector(&mut visual, "band-chip-chips-alpha");
        assert_eq!(
            saw_after(&shell, cx, 1),
            "saw alpha",
            "the click landed on the chip under the pointer"
        );
    }

    // --- the boot in every session (panel-bands, PB7) ---

    /// A plugins dir no test creates.
    fn absent_plugins_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("dropterm-plugins-absent-{}", std::process::id()))
    }

    /// The core chips' selectors, in the script's order. The activity
    /// chip stands only on a missed-activity mark.
    const CORE_CHIP_SELECTORS: [&str; 6] = [
        "band-chip-process-process",
        "band-chip-cwd-cwd",
        "band-chip-branch-branch",
        "band-chip-command-command",
        "band-chip-scrolled-scrolled",
        "band-chip-clock-clock",
    ];

    /// Over the host `boot` builds: the core views report, and the
    /// chips answer one ask carrying a mirror a live pane would
    /// gather (the paneless probe has none).
    fn shell_over_the_reported_core_views(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let shell = shell_over_the_boot_host(absent_plugins_dir(), cx);
        wake_the_host(&shell, cx, 0);
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_views.len() == 7),
            "the core views report"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.status_mirror = serde_json::json!({
                    "shell": "/bin/bash",
                    "home": "/home/u",
                    "hostname": "box",
                    "cwd": "/home/u/src/proj",
                    "branch": "main",
                    "clock": "12:30",
                    "foreground": "cargo",
                    "running_elapsed": 161.0,
                    "scrolled_back": 12,
                    "missed_activity": false,
                });
                shell.panel_ask_tick();
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                ["process", "cwd", "branch", "command", "scrolled", "clock"]
                    .iter()
                    .all(|id| shell.panel_rail.has_content(id))
            }),
            "the chips answer off the mirror"
        );
        shell
    }

    /// Every session stands the bus and merges the embedded plugin
    /// into the boot scan, with no plugins dir at all. Construction
    /// still spawns nothing; the first pump's startup mark is the work
    /// item that loads the core plugin; and hidden, the boot ask lands
    /// its chips (panel-bands rulings 17, 18, and 20).
    #[gpui::test]
    fn every_session_stands_the_bus_sends_the_startup_mark_and_asks_once_while_hidden(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_the_boot_host(absent_plugins_dir(), cx);
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert!(
                shell.lua_bus.is_some(),
                "the bus stands with no plugins dir"
            );
            assert!(!shell.startup_marked, "the mark waits for the first pump");
            let ids: Vec<&str> = shell
                .plugin_manifests
                .iter()
                .map(|plugin| plugin.id.as_str())
                .collect();
            assert_eq!(
                ids,
                ["core-chips"],
                "the boot scan merges the embedded plugin"
            );
            assert!(
                !shell.lua_host.spawned(),
                "still lazy: construction spawns nothing"
            );
        });
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.pump(cx);
            });
        });
        assert!(
            cx.update(|cx| shell.read(cx).startup_marked),
            "the first pump sent the mark"
        );
        assert!(
            cx.update(|cx| shell.read(cx).lua_host.spawned()),
            "the mark is the host's first work item"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_views.len() == 7),
            "the core views report"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_rail.has_content("process")),
            "hidden, the boot ask lands the chips"
        );
    }

    /// A first launch, headless (panel-bands, the spec's success
    /// criterion 2): over the boot host the chips band stands at the
    /// free edge with the core chips under their own selectors in the
    /// script's order, no strip stands at one tab, the activity chip
    /// is absent without a mark, and a fresh tab reads `Terminal 1`.
    #[gpui::test]
    fn the_chips_band_stands_at_the_free_edge_with_the_core_chips(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_the_reported_core_views(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.tabs.spawn(false);
            });
        });
        let standing: Vec<(String, crate::panels::BandEdge)> = cx
            .update(|cx| standing_bands(shell.read(cx), Edge::Top))
            .into_iter()
            .map(|(id, edge, _)| (id, edge))
            .collect();
        assert_eq!(
            standing,
            [("chips".to_owned(), crate::panels::BandEdge::Bottom)],
            "the free edge of a top-anchored drawer, and no strip at one tab"
        );
        assert_eq!(
            cx.update(|cx| { shell.read(cx).tabs.records()[0].title.clone() }),
            "Terminal 1",
            "a tab no plugin has named"
        );
        let mut visual = draw_band_probe(&shell, None, cx);
        for selector in ["band-tab-strip", "strip-plus", "strip-gear"] {
            assert!(
                visual.debug_bounds(selector).is_none(),
                "one tab: no strip band, no `+`, no gear (ruling 23): {selector}"
            );
        }
        let band = visual.debug_bounds("band-chips").expect("the band painted");
        let mut right_edge = band.origin.x;
        for selector in CORE_CHIP_SELECTORS {
            let bounds = visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} painted"));
            assert!(
                bounds.origin.x >= right_edge
                    && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width,
                "{selector} follows the last and ends inside the band: {bounds:?} in {band:?}"
            );
            right_edge = bounds.origin.x + bounds.size.width;
        }
        assert!(
            visual.debug_bounds("band-chip-activity-activity").is_none(),
            "no mark, no activity chip"
        );
    }

    /// `boot` builds the app's host through the embedded constructor,
    /// and nothing else in production does (panel-bands decision 11).
    #[test]
    fn boot_builds_its_host_with_the_embedded_list() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        assert_eq!(
            production.matches("LuaHost::with_embedded(").count(),
            1,
            "one construction, and it is boot's"
        );
        let boot = production
            .split("pub(crate) fn boot(")
            .nth(1)
            .expect("boot stands")
            .split("\n}\n")
            .next()
            .expect("boot's body");
        assert!(
            boot.contains("LuaHost::with_embedded(")
                && boot.contains("config_dir.join(\"plugins\")")
                && boot.contains("dropterm::core::plugins_manifest::core_plugins()"),
            "boot builds the host over the dir and the binary's plugins"
        );
        assert!(!boot.contains("LuaHost::new("), "never over the dir alone");
    }

    /// The tick pumps the band state file's pending write, on the
    /// session save's own apply point: no test calls `boot`, and a
    /// tick without it would leave every change to a band unwritten.
    #[test]
    fn the_tick_pumps_the_band_state_file_s_write() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        let call = "shell.update(cx, |shell, _| shell.pump_bands_save());";
        assert_eq!(
            production.matches(call).count(),
            1,
            "one call, and it is the tick's"
        );
        let boot = production
            .split("pub(crate) fn boot(")
            .nth(1)
            .expect("boot stands")
            .split("\n}\n")
            .next()
            .expect("boot's body");
        let session = "shell.update(cx, Shell::pump_session_save);";
        let session_end = boot.find(session).expect("the session save's pump") + session.len();
        let call_at = boot.find(call).expect("the band state file's");
        let between = &boot[session_end..call_at];
        assert!(
            between
                .lines()
                .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//")),
            "right after the session save's pump, comments alone between: {between:?}"
        );
    }

    // --- a band hides, moves, resizes, and remembers (panel-bands, PB8) ---

    use dropterm::core::plugins_manifest::DeclaredEdge;

    /// A scratch dir with a state dir in it, and the band state
    /// file's path under that.
    fn band_state_scratch(tag: &str) -> (ScratchDir, std::path::PathBuf) {
        let dir = ScratchDir::new(tag);
        let state = dir.0.join("state").join("panels.ron");
        std::fs::create_dir_all(state.parent().expect("the state dir")).expect("the state dir");
        (dir, state)
    }

    /// The chips band's entry as the state file holds it; `None`
    /// when no file stands.
    fn written_chips(state: &std::path::Path) -> Option<crate::panels::BandState> {
        let text = std::fs::read_to_string(state).ok()?;
        let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
        file.bands.remove("chips")
    }

    /// Whether the written entry satisfies `check`; `false` with no
    /// file.
    fn written(
        state: &std::path::Path,
        check: impl FnOnce(&crate::panels::BandState) -> bool,
    ) -> bool {
        written_chips(state).is_some_and(|entry| check(&entry))
    }

    /// The file's last modification, nanoseconds since the epoch.
    fn modified(state: &std::path::Path) -> u128 {
        std::fs::metadata(state)
            .expect("the file stands")
            .modified()
            .expect("a modification time")
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_nanos()
    }

    /// The tick's apply point for the band state file.
    fn pump_bands(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
        cx.update(|cx| shell.update(cx, |shell, _| shell.pump_bands_save()));
    }

    /// The chips band as the shell holds it: `(edge, hidden, height)`.
    /// Read through the set's one accessor by id, which is the
    /// mutable one: nothing in the app reads a band by id alone.
    fn read_chips_band(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> (DeclaredEdge, bool, u32) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let band = shell.bands.get_mut("chips").expect("the band");
                (band.edge, band.hidden, band.height_px)
            })
        })
    }

    /// The column's height as the shell last saw it: the resize
    /// clamp's cap is half of it.
    fn column_height(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, height: f32) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.last_bounds = Some(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(800.), px(height)),
                });
            });
        });
    }

    /// A move of the chips band's handle that asks for `height`.
    fn resize(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, height: f32) {
        cx.update(|cx| shell.update(cx, |shell, cx| shell.band_resized("chips", height, cx)));
    }

    fn pick(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, pick: BandMenuPick) {
        cx.update(|cx| Shell::band_menu_pick(shell, "chips", pick, cx));
    }

    #[gpui::test]
    fn hide_move_and_resize_each_write_the_file_at_the_shells_path(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-writes");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        assert!(!state.exists(), "nothing is written before a change");

        // Resize through the handle's road: the heights its reports
        // ask for, unclamped, land in the clamp. A column 200 px
        // tall: half of it is the cap.
        column_height(&shell, cx, 200.);
        resize(&shell, cx, 172.);
        assert_eq!(
            read_chips_band(&shell, cx).2,
            100,
            "the cap: half the column"
        );
        resize(&shell, cx, -72.);
        assert_eq!(
            read_chips_band(&shell, cx).2,
            20,
            "the floor: a pointer dragged past the far edge"
        );
        column_height(&shell, cx, 2000.);
        resize(&shell, cx, 55.6);
        assert_eq!(read_chips_band(&shell, cx).2, 56, "rounded to the px");
        pump_bands(&shell, cx);
        assert!(!state.exists(), "a drag's moves wait for the debounce");

        // Hide and move: discrete changes, written at the tick's
        // apply point. The hide lands inside the drag's debounce and
        // is written at once anyway, carrying the drag's height: no
        // change waits on a drag's debounce.
        pick(&shell, cx, BandMenuPick::Hide);
        assert!(
            !written(&state, |entry| entry.hidden),
            "the write waits for the tick's apply point"
        );
        pump_bands(&shell, cx);
        assert_eq!(
            written_chips(&state),
            Some(crate::panels::BandState {
                edge: DeclaredEdge::Free,
                hidden: true,
                height_px: 56,
            }),
            "the hide is written at once, and the drag's height with it"
        );
        pick(&shell, cx, BandMenuPick::MoveToTop);
        pump_bands(&shell, cx);
        assert_eq!(
            written_chips(&state),
            Some(crate::panels::BandState {
                edge: DeclaredEdge::Top,
                hidden: true,
                height_px: 56,
            }),
            "the move is written beside the rest"
        );
    }

    #[gpui::test]
    fn a_fresh_shell_over_the_file_stands_the_band_as_it_was_left(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-remember");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let band = shell.bands.get_mut("chips").expect("the band");
                band.resize(44, 800);
                band.move_to(crate::panels::BandEdge::Top);
                shell.bands_changed(Duration::ZERO);
            });
        });
        pump_bands(&shell, cx);
        assert_eq!(
            written_chips(&state),
            Some(crate::panels::BandState {
                edge: DeclaredEdge::Top,
                hidden: false,
                height_px: 44,
            })
        );
        // A fresh shell over the same plugins and the same file.
        let fresh = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        assert_eq!(
            read_chips_band(&fresh, cx),
            (DeclaredEdge::Top, false, 44),
            "moved, taller, and shown: as it was left"
        );
        let standing: Vec<String> = cx
            .update(|cx| standing_bands(fresh.read(cx), Edge::Top))
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        assert_eq!(standing, ["chips"], "a band at the top edge still stands");
    }

    #[gpui::test]
    fn a_drag_of_many_moves_costs_one_write_after_the_debounce(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-debounce");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        // Five moves up the handle, a pump inside the debounce after
        // each: the file stays unwritten, and each move lands in the
        // set.
        let mut heights = Vec::new();
        for asked in [40.0_f32, 48.0, 56.0, 64.0, 72.0] {
            resize(&shell, cx, asked);
            pump_bands(&shell, cx);
            heights.push(read_chips_band(&shell, cx).2);
        }
        assert_eq!(heights, [40, 48, 56, 64, 72], "each move lands in the set");
        assert!(
            !state.exists(),
            "five moves, five pumps inside the debounce: no write"
        );
        std::thread::sleep(BANDS_WRITE_DEBOUNCE * 2);
        pump_bands(&shell, cx);
        assert_eq!(
            written_chips(&state).map(|entry| entry.height_px),
            Some(72),
            "one write after the debounce, the last move's height"
        );
        let first = modified(&state);
        pump_bands(&shell, cx);
        pump_bands(&shell, cx);
        assert_eq!(
            modified(&state),
            first,
            "and nothing pending after it: no second write"
        );
    }

    /// The whole road, end to end: the handle a standing band paints
    /// takes a press, and each move of the drag reaches the shell and
    /// resizes the band there. The move that begins the drag has no
    /// travel, so 60 px of pointer grow the band by the 30 px after it.
    /// No write lands inside the debounce.
    #[gpui::test]
    fn a_drag_on_a_standing_band_s_handle_resizes_it_in_the_shell(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-drag");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        let mut visual = draw_band_probe(&shell, None, cx);
        let band = visual.debug_bounds("band-chips").expect("the band painted");
        let standing = cx.update(|cx| standing_bands(shell.read(cx), Edge::Top));
        let (_, edge, height) = standing[0];
        // The handle hugs the band's pane-facing edge: its top for a
        // band at the column's bottom, its bottom for one at the top,
        // and the pointer grows the band by travelling away from it.
        let at_bottom = edge == crate::panels::BandEdge::Top;
        let y = if at_bottom {
            band.origin.y + band.size.height - px(2.)
        } else {
            band.origin.y + px(2.)
        };
        let press = gpui::Point {
            x: band.origin.x + px(100.),
            y,
        };
        let way = if at_bottom { 1.0_f32 } else { -1.0 };
        visual.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw_a_frame(&mut visual);
        for travel in [30.0_f32, 60.0] {
            let to = gpui::Point {
                x: press.x,
                y: press.y + px(way * travel),
            };
            visual.simulate_mouse_move(
                to,
                Some(gpui::MouseButton::Left),
                gpui::Modifiers::default(),
            );
            draw_a_frame(&mut visual);
        }
        visual.simulate_mouse_up(press, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw_a_frame(&mut visual);
        assert_eq!(
            read_chips_band(&shell, cx).2,
            height + 30,
            "the band's height grown by the travel past the move that began the drag"
        );
        assert!(!state.exists(), "a drag's moves wait for the debounce");
    }
    #[gpui::test]
    fn a_taller_band_wraps_its_chips_onto_a_second_row(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, WIDE_PRESS_CHIPS);
        let mut one_row = draw_band_probe(&shell, Some(150.0), cx);
        assert_eq!(
            one_row
                .debug_bounds("band-chips")
                .expect("band")
                .size
                .height,
            px(28.0)
        );
        assert!(
            one_row.debug_bounds("band-chip-chips-bravo").is_none(),
            "at one row the narrow column drops the last chip"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .bands
                    .get_mut("chips")
                    .expect("the band")
                    .resize(56, 800);
            });
        });
        let mut visual = draw_band_probe(&shell, Some(150.0), cx);
        assert_eq!(
            visual.debug_bounds("band-chips").expect("band").size.height,
            px(56.0)
        );
        let state = visual
            .debug_bounds("band-chip-chips-bravo")
            .expect("the second row seats it");
        assert!(state.origin.y >= px(28.0), "on the second row: {state:?}");
    }

    #[gpui::test]
    fn each_menu_pick_lands_in_its_funnel(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-picks");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        pick(&shell, cx, BandMenuPick::PastedImages);
        assert!(
            cx.update(|cx| shell.read(cx).images_panel.is_open()),
            "Pasted Images… is the images panel's door"
        );
        assert!(!state.exists(), "a strip door writes no band state");
        cx.update(|cx| shell.update(cx, Shell::close_images_panel));

        pick(&shell, cx, BandMenuPick::Settings);
        assert!(
            cx.update(|cx| shell.read(cx).settings_window.is_some()),
            "Settings… is the gear's door"
        );

        assert_eq!(
            read_chips_band(&shell, cx).0,
            DeclaredEdge::Free,
            "the strip doors moved nothing"
        );
        pick(&shell, cx, BandMenuPick::MoveToTop);
        assert_eq!(read_chips_band(&shell, cx).0, DeclaredEdge::Top);
        pick(&shell, cx, BandMenuPick::MoveToBottom);
        assert_eq!(read_chips_band(&shell, cx).0, DeclaredEdge::Bottom);
        assert!(!state.exists(), "the moves wait for the tick");
        pump_bands(&shell, cx);
        assert_eq!(
            written_chips(&state).map(|entry| entry.edge),
            Some(DeclaredEdge::Bottom)
        );
    }

    /// The routing `just check` can hold for the New Tab row, and
    /// only as a source pin: the row takes the strip's own door, the
    /// tab menu's arm, since no headless test can spawn a tab.
    #[test]
    fn the_bands_new_tab_row_takes_the_strip_s_own_door() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        assert!(
            production.contains("TabMenuPick::NewTab => self.new_tab(cx),")
                && production.contains("BandMenuPick::NewTab => self.new_tab(cx),"),
            "the band menu's row and the tab menu's row are one door"
        );
    }

    /// New Tab is the strip's `+` door: the pick spawns a tab, which
    /// boots a real pane. Ignored, as every pin that boots a pane is:
    /// the class `docs/research/pty-test-gate.md` diagnoses, a live
    /// PTY reader's wake landing inside a poll window, which trips the
    /// test scheduler's thread-affinity gate under load. For this pin
    /// that red was not seen: green in isolation and in one parallel
    /// suite run before it was ignored. The gate is a timing flake, so
    /// one run is no proof. Read the stdout, not the exit code
    /// (`just test a_menu_pick_new_tab -- --ignored`).
    #[ignore = "boots a real pane: the class docs/research/pty-test-gate.md diagnoses, a live PTY reader tripping the test scheduler's thread-affinity gate under load, as every pane-booting pin records. Green in isolation and in one parallel suite run before it was ignored, and never seen red: the gate is a timing flake, and one run is no proof — read the stdout, not the exit code (just test a_menu_pick_new_tab -- --ignored)"]
    #[gpui::test]
    fn a_menu_pick_new_tab_spawns_a_tab_through_the_strip_s_door(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-pick-new-tab");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        let tabs = cx.update(|cx| shell.read(cx).tabs.records().len());
        pick(&shell, cx, BandMenuPick::NewTab);
        assert_eq!(
            cx.update(|cx| shell.read(cx).tabs.records().len()),
            tabs + 1,
            "New Tab is the strip's own door"
        );
        assert!(!state.exists(), "a strip door writes no band state");
    }

    #[gpui::test]
    fn a_bands_toggle_flips_its_flag_and_writes_the_state_file_never_the_config(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-toggle");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        let config = cx.update(|cx| shell.read(cx).config.clone());
        cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band("chips", cx)));
        assert!(read_chips_band(&shell, cx).1, "hidden");
        pump_bands(&shell, cx);
        assert!(written(&state, |entry| entry.hidden));
        let mut visual = draw_band_probe(&shell, None, cx);
        assert!(
            visual.debug_bounds("band-chips").is_none(),
            "a hidden band lays nothing"
        );
        cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band("chips", cx)));
        pump_bands(&shell, cx);
        assert!(
            written(&state, |entry| !entry.hidden),
            "shown again, and written"
        );
        assert_eq!(
            cx.update(|cx| shell.read(cx).config.clone()),
            config,
            "config.ron's keys are not touched: the arrangement is host state"
        );
    }

    // --- the palette's `Bands` rows and the chord (panel-bands, PB9) ---

    use dropterm::core::palette::{Command, Section, Verb};
    use dropterm::core::plugins_manifest::CHIPS_BAND_ID;
    use dropterm::core::plugins_manifest::SHELL_BAND_ID;
    // --- the strip band in the shell (panel-bands, PB12) ---

    /// A paneless Shell over no plugin, with `tabs` tab records: the
    /// strip band's own stand rule with nothing docked in it, and no
    /// other band to stand.
    fn shell_with_tabs(cx: &mut gpui::TestAppContext, tag: &str, tabs: usize) -> Entity<Shell> {
        let dir = ScratchDir::new(tag);
        std::fs::create_dir_all(dir.0.join("plugins")).expect("the plugins dir");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                for _ in 0..tabs {
                    shell.tabs.spawn(false);
                }
            });
        });
        shell
    }

    /// A Shell over one plugin that seats in the strip band the view
    /// `docked`, whose answer is one plain press chip: a plugin's
    /// view docked beside the tab rows (panel-bands decision 12).
    /// Drained until the view's answer lands.
    fn shell_with_a_docked_view(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
        let dir = ScratchDir::new(tag);
        let plugin = dir.0.join("plugins").join("toolkit");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            r#"{ "activation": ["on_startup"] }"#,
        )
        .expect("the manifest");
        let script = [
            "local d = require('dropterm')",
            "d.panel_view('docked', { container = 'tab-strip', title = 'Docked' }, function()",
            "  return { rows = { { chip = 'doc', text = 'main.rs', tip = 'The docked view' } } }",
            "end)",
        ]
        .join("\n")
            + &format!("\nd.output('{OUTPUT_SENTINEL}')");
        std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
        let shell =
            shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
        keep_scratch(dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_views.len() == 1),
            "the registry's report lands: the docked view"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_rail.has_content("docked")),
            "the view answers the ask"
        );
        shell
    }

    /// Close a probe window over a shell's bands, so the next one
    /// over the same shell is the only one: two at once fight over a
    /// recorder cell and repaint without end.
    fn close_probe(mut visual: gpui::VisualTestContext) {
        visual.update(|window, _cx| window.remove_window());
    }

    /// A painted selector's bounds.
    fn bounds_of(
        visual: &mut gpui::VisualTestContext,
        selector: &'static str,
    ) -> gpui::Bounds<gpui::Pixels> {
        visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"))
    }

    /// Set the drawer's anchor the column resolves its edges
    /// against.
    fn set_anchor(shell: &Entity<Shell>, anchor: Edge, cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| shell.inputs.geometry.edge = anchor);
        });
    }

    /// The column the shell would lay at `anchor`, top to bottom:
    /// each row's name, `strip` for the strip band, and `pane` where
    /// the pane stands.
    fn column_of(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
        anchor: Edge,
    ) -> Vec<String> {
        cx.update(|cx| {
            let rows = crate::panels::column_rows(&shell.read(cx).standing(anchor));
            let name = |row: &crate::panels::ColumnRow| match row {
                crate::panels::ColumnRow::Strip => "strip".to_owned(),
                crate::panels::ColumnRow::Band(id) => id.clone(),
            };
            let mut names: Vec<String> = rows.top.iter().map(name).collect();
            names.push("pane".to_owned());
            names.extend(rows.bottom.iter().map(name));
            names
        })
    }

    /// The strip band's stand rule in the shell (panel-bands decision
    /// 2 and ruling 23): one tab and nothing docked lays no strip, and
    /// no `+` or gear with it; the second tab stands the band with its
    /// two rows, the `+`, and the gear; closing back to one tab lays
    /// none again.
    #[gpui::test]
    fn a_second_tab_stands_the_strip_band_and_closing_back_to_one_tab_lays_none(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_tabs(cx, "strip-stand", 1);
        let mut visual = draw_band_probe(&shell, None, cx);
        for selector in [
            "band-tab-strip",
            "strip-section",
            "tab-row-0",
            "strip-plus",
            "strip-gear",
        ] {
            assert!(
                visual.debug_bounds(selector).is_none(),
                "one tab: {selector} lays nothing"
            );
        }
        close_probe(visual);
        assert_eq!(
            cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
            Vec::<(String, crate::panels::BandEdge, u32)>::new(),
            "one tab and nothing docked: no band stands"
        );

        // The second tab.
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
        assert_eq!(
            cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
            [("tab-strip".to_owned(), crate::panels::BandEdge::Bottom, 32)],
            "the second tab stands the strip band at the free edge, at its default height"
        );
        let mut visual = draw_band_probe(&shell, None, cx);
        for selector in [
            "band-tab-strip",
            "strip-section",
            "tab-row-0",
            "tab-row-1",
            "strip-plus",
            "strip-gear",
        ] {
            assert!(
                visual.debug_bounds(selector).is_some(),
                "two tabs: {selector} paints"
            );
        }
        close_probe(visual);

        // Back to one tab.
        let first = cx.update(|cx| shell.read(cx).tabs.records()[0].id);
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.close(first)));
        let mut visual = draw_band_probe(&shell, None, cx);
        for selector in [
            "band-tab-strip",
            "strip-section",
            "tab-row-1",
            "strip-plus",
            "strip-gear",
        ] {
            assert!(
                visual.debug_bounds(selector).is_none(),
                "back at one tab: {selector} lays nothing"
            );
        }
    }

    /// One tab and a docked view stands the strip band with the view
    /// alone (panel-bands decision 12 and ruling 23): the view's chip
    /// paints in the band, and no tab row, `+`, or gear does.
    #[gpui::test]
    fn one_tab_and_a_docked_view_stands_the_strip_band_with_the_view_alone(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_docked_view(cx, "strip-docked-one");
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
        assert_eq!(
            cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
            [("tab-strip".to_owned(), crate::panels::BandEdge::Bottom, 32)],
            "a docked view stands the band at one tab"
        );
        let mut visual = draw_band_probe(&shell, None, cx);
        assert!(
            visual.debug_bounds("band-tab-strip").is_some(),
            "the strip band paints"
        );
        assert!(
            visual.debug_bounds("strip-section").is_some(),
            "in the strip's own section, not a chips band under its id"
        );
        assert!(
            visual.debug_bounds("strip-docked").is_some(),
            "the section's slot for the docked views stands"
        );
        assert!(
            visual.debug_bounds("band-chip-docked-doc").is_some(),
            "the docked view's chip stands in the band"
        );
        for selector in ["tab-row-0", "strip-plus", "strip-gear"] {
            assert!(
                visual.debug_bounds(selector).is_none(),
                "the view alone: {selector} lays nothing at one tab"
            );
        }
    }

    /// A docked view's chip lays after the last tab row and before
    /// the `+` beside two tabs (panel-bands open question 14).
    #[gpui::test]
    fn a_docked_view_s_chip_lays_after_the_last_tab_row_and_before_the_plus(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_docked_view(cx, "strip-docked-two");
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
        let mut visual = draw_band_probe(&shell, None, cx);
        let row = bounds_of(&mut visual, "tab-row-1");
        let chip = bounds_of(&mut visual, "band-chip-docked-doc");
        let plus = bounds_of(&mut visual, "strip-plus");
        assert!(
            row.origin.x + row.size.width <= chip.origin.x
                && chip.origin.x + chip.size.width <= plus.origin.x,
            "the last row, then the docked chip, then the `+`: {row:?} {chip:?} {plus:?}"
        );
    }

    /// The shell's column keeps today's order on both anchors and
    /// both band edges (panel-bands decision 4), read through the
    /// shell's own stand rule: at one tab the strip lays no row; from
    /// the second, all free is `(Top, Auto)`, the pane then the strip
    /// then the bands, and its mirror on a bottom anchor; a band the
    /// user moved takes its edge over the anchor's, and a hidden
    /// strip lays no row.
    #[gpui::test]
    fn the_shell_s_column_keeps_today_s_order_on_both_anchors_and_band_edges(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let free = shell_over_a_chipped_band(cx, THREE_CHIPS);
        let (_dir, state) = band_state_scratch("strip-column");
        std::fs::write(
            &state,
            crate::panels::PanelsFile {
                version: crate::panels::PANELS_VERSION,
                bands: std::collections::BTreeMap::from([(
                    "chips".to_owned(),
                    crate::panels::BandState {
                        edge: DeclaredEdge::Top,
                        hidden: false,
                        height_px: 28,
                    },
                )]),
            }
            .encode(),
        )
        .expect("the state file");
        let pinned = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        for shell in [&free, &pinned] {
            cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
        }
        // One tab: the strip lays no row, and the bands keep theirs.
        assert_eq!(
            column_of(&free, cx, Edge::Top),
            ["pane", "chips"],
            "one tab: the pane, then the bands"
        );
        assert_eq!(
            column_of(&pinned, cx, Edge::Top),
            ["chips", "pane"],
            "one tab: a moved band keeps its edge"
        );
        for shell in [&free, &pinned] {
            cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
        }
        // Today's default, the pinned case: all bands free.
        assert_eq!(
            column_of(&free, cx, Edge::Top),
            ["pane", "strip", "chips"],
            "(Top, Auto): the pane, the strip beside it, the bands beyond"
        );
        set_anchor(&free, Edge::Bottom, cx);
        assert_eq!(
            column_of(&free, cx, Edge::Bottom),
            ["chips", "strip", "pane"],
            "(Bottom, Auto): the bands, the strip, the pane"
        );
        // The chips band moved to the top edge: the anchor's flip
        // moves the free strip alone.
        set_anchor(&pinned, Edge::Top, cx);
        assert_eq!(
            column_of(&pinned, cx, Edge::Top),
            ["chips", "pane", "strip"],
            "a moved band keeps its edge over the free one"
        );
        cx.update(|cx| {
            pinned.update(cx, |shell, _| {
                shell
                    .bands
                    .get_mut(SHELL_BAND_ID)
                    .expect("the strip band")
                    .move_to(crate::panels::BandEdge::Top);
            });
        });
        assert_eq!(
            column_of(&pinned, cx, Edge::Top),
            ["chips", "strip", "pane"],
            "the strip moved to the top edge lays nearest the pane, the first declared above it"
        );
        // The strip hidden: no row, and the other band keeps its slot.
        cx.update(|cx| {
            pinned.update(cx, |shell, _| {
                shell
                    .bands
                    .get_mut(SHELL_BAND_ID)
                    .expect("the strip band")
                    .hide();
            });
        });
        assert_eq!(
            column_of(&pinned, cx, Edge::Top),
            ["chips", "pane"],
            "a hidden strip lays no row"
        );
    }

    /// A window root that composes the column around marker rows on
    /// every render: elements are laid once, so a host that kept them
    /// would paint a frame of nothing after the first.
    struct ColumnHost {
        rows: crate::panels::ColumnRows,
    }

    impl gpui::Render for ColumnHost {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            // The elements stand in no row's order: a composer that
            // took the i-th element for the i-th row would lay the
            // wrong bands.
            let marker = |name: &'static str| {
                div()
                    .h(px(10.))
                    .flex_none()
                    .debug_selector(move || name.to_owned())
                    .into_any_element()
            };
            let bands = Vec::from([
                ("build".to_owned(), marker("row-build")),
                ("tab-strip".to_owned(), marker("row-strip")),
                ("chips".to_owned(), marker("row-chips")),
                ("logs".to_owned(), marker("row-logs")),
            ]);
            let pane = div()
                .h(px(100.))
                .debug_selector(|| "pane".to_owned())
                .into_any_element();
            div()
                .size_full()
                .flex()
                .flex_col()
                .children(Shell::column_children(&self.rows, pane, bands))
        }
    }

    /// A band's height and edge as the shell lays it, read through
    /// the shell's own stand rule: `None` when it stands no row.
    fn laid_band(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
        id: &str,
    ) -> Option<(crate::panels::BandEdge, u32)> {
        cx.update(|cx| {
            standing_bands(shell.read(cx), Edge::Top)
                .into_iter()
                .find(|(band, _, _)| band == id)
                .map(|(_, edge, height)| (edge, height))
        })
    }

    /// The strip band's written entry, `None` while no file stands.
    fn written_strip(state: &std::path::Path) -> Option<crate::panels::BandState> {
        let text = std::fs::read_to_string(state).ok()?;
        let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
        file.bands.remove(SHELL_BAND_ID)
    }

    /// Whether `inner` lays inside `band` and clear of the lane the
    /// frame keeps for its handle at the pane-facing edge: under the
    /// lane for a band below the pane, above it for a band above.
    fn clear_of_the_lane(
        band: gpui::Bounds<gpui::Pixels>,
        inner: gpui::Bounds<gpui::Pixels>,
        edge: crate::panels::BandEdge,
    ) -> bool {
        let lane = px(crate::band::HANDLE_ROOM);
        let (top, bottom) = (band.origin.y, band.origin.y + band.size.height);
        let (inner_top, inner_bottom) = (inner.origin.y, inner.origin.y + inner.size.height);
        match edge {
            crate::panels::BandEdge::Bottom => inner_top >= top + lane && inner_bottom <= bottom,
            crate::panels::BandEdge::Top => inner_top >= top && inner_bottom <= bottom - lane,
        }
    }

    /// The strip band's handle is the band's own (panel-bands decision
    /// 15): a drag on it reaches the shell and resizes the strip band
    /// there, and no write lands inside the debounce.
    #[gpui::test]
    fn a_drag_on_the_strip_band_s_handle_resizes_it_in_the_shell(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let state = absent_panels_state();
        let shell = shell_with_tabs(cx, "strip-drag", 2);
        let mut visual = draw_band_probe(&shell, None, cx);
        let band = bounds_of(&mut visual, "band-tab-strip");
        let (edge, height) = laid_band(&shell, cx, SHELL_BAND_ID).expect("the strip stands");
        // The handle hugs the band's pane-facing edge: its top for a
        // band below the pane, its bottom for one above. The handle is
        // the boundary with the pane, so the pointer grows the band by
        // travelling toward the pane's far side.
        let handle_at_bottom = edge == crate::panels::BandEdge::Top;
        let y = if handle_at_bottom {
            band.origin.y + band.size.height - px(2.)
        } else {
            band.origin.y + px(2.)
        };
        let press = gpui::Point {
            x: band.origin.x + px(100.),
            y,
        };
        let way = if handle_at_bottom { 1.0_f32 } else { -1.0 };
        visual.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw_a_frame(&mut visual);
        for travel in [30.0_f32, 60.0] {
            let to = gpui::Point {
                x: press.x,
                y: press.y + px(way * travel),
            };
            visual.simulate_mouse_move(
                to,
                Some(gpui::MouseButton::Left),
                gpui::Modifiers::default(),
            );
            draw_a_frame(&mut visual);
        }
        visual.simulate_mouse_up(press, gpui::MouseButton::Left, gpui::Modifiers::default());
        draw_a_frame(&mut visual);
        assert_eq!(
            laid_band(&shell, cx, SHELL_BAND_ID),
            Some((edge, height + 30)),
            "the strip band's height grown by the travel past the move that began the drag"
        );
        assert!(!state.exists(), "a drag's moves wait for the debounce");
    }

    /// The strip band is under the user's control like every band
    /// (panel-bands decision 5): its menu's move and hide, and its
    /// palette row's toggle, each change the band and reach the state
    /// file, never the config.
    #[gpui::test]
    fn the_strip_band_s_menu_and_palette_row_move_hide_and_show_it_through_the_state_file(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("strip-controls");
        let plugin_dir = ScratchDir::new("strip-controls-plugins");
        std::fs::create_dir_all(plugin_dir.0.join("plugins")).expect("the plugins dir");
        let shell = shell_over_plugins_with_state(plugin_dir.0.join("plugins"), &state, cx);
        keep_scratch(plugin_dir);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.tabs.spawn(false);
                shell.tabs.spawn(false);
            });
        });
        let config = cx.update(|cx| shell.read(cx).config.clone());

        // The menu's move: the strip takes the top edge.
        cx.update(|cx| Shell::band_menu_pick(&shell, SHELL_BAND_ID, BandMenuPick::MoveToTop, cx));
        pump_bands(&shell, cx);
        assert_eq!(
            laid_band(&shell, cx, SHELL_BAND_ID),
            Some((crate::panels::BandEdge::Top, 32)),
            "moved above the pane"
        );
        assert_eq!(
            written_strip(&state),
            Some(crate::panels::BandState {
                edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                hidden: false,
                height_px: 32,
            }),
            "the move is written"
        );

        // The menu's hide: the strip lays no row, and its entry says so.
        cx.update(|cx| Shell::band_menu_pick(&shell, SHELL_BAND_ID, BandMenuPick::Hide, cx));
        pump_bands(&shell, cx);
        assert_eq!(laid_band(&shell, cx, SHELL_BAND_ID), None, "hidden");
        assert_eq!(
            written_strip(&state).map(|entry| entry.hidden),
            Some(true),
            "the hide is written"
        );

        // Its palette row brings it back, as it was left.
        cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band(SHELL_BAND_ID, cx)));
        pump_bands(&shell, cx);
        assert_eq!(
            laid_band(&shell, cx, SHELL_BAND_ID),
            Some((crate::panels::BandEdge::Top, 32)),
            "shown again, where it was left"
        );
        assert_eq!(
            written_strip(&state),
            Some(crate::panels::BandState {
                edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                hidden: false,
                height_px: 32,
            }),
            "the show is written"
        );
        assert_eq!(
            cx.update(|cx| shell.read(cx).config.clone()),
            config,
            "never the config"
        );
    }

    /// No content lays under the handle (panel-bands decision 25): a
    /// band's chips and the strip's tab rows stay clear of the lane
    /// the frame keeps at the pane-facing edge, on both band edges. A
    /// chip or a row under the lane would hand its press to a resize.
    #[gpui::test]
    fn chips_and_tab_rows_lay_clear_of_the_handle_s_lane_on_both_band_edges(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.tabs.spawn(false);
                shell.tabs.spawn(false);
            });
        });
        // Both bands free, a top-anchored drawer: below the pane, the
        // lane at the top of each.
        let mut visual = draw_band_probe(&shell, None, cx);
        let (chips, chip) = (
            bounds_of(&mut visual, "band-chips"),
            bounds_of(&mut visual, "band-chip-chips-cwd"),
        );
        let (strip, row) = (
            bounds_of(&mut visual, "band-tab-strip"),
            bounds_of(&mut visual, "tab-row-0"),
        );
        assert!(
            clear_of_the_lane(chips, chip, crate::panels::BandEdge::Bottom),
            "a chip clear of the lane under it: {chip:?} in {chips:?}"
        );
        assert!(
            clear_of_the_lane(strip, row, crate::panels::BandEdge::Bottom),
            "a tab row clear of the lane under it: {row:?} in {strip:?}"
        );
        close_probe(visual);

        // Both moved to the top edge, the band menu's door: above the
        // pane, the lane at the bottom of each.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                for id in [CHIPS_BAND_ID, SHELL_BAND_ID] {
                    shell
                        .bands
                        .get_mut(id)
                        .expect("the band")
                        .move_to(crate::panels::BandEdge::Top);
                }
            });
        });
        let mut visual = draw_band_probe(&shell, None, cx);
        let (chips, chip) = (
            bounds_of(&mut visual, "band-chips"),
            bounds_of(&mut visual, "band-chip-chips-cwd"),
        );
        let (strip, row) = (
            bounds_of(&mut visual, "band-tab-strip"),
            bounds_of(&mut visual, "tab-row-0"),
        );
        assert!(
            clear_of_the_lane(chips, chip, crate::panels::BandEdge::Top),
            "a chip clear of the lane over it: {chip:?} in {chips:?}"
        );
        assert!(
            clear_of_the_lane(strip, row, crate::panels::BandEdge::Top),
            "a tab row clear of the lane over it: {row:?} in {strip:?}"
        );
    }

    /// The shell's own chip alone stands the chips band (panel-bands
    /// decision 8): with the band declared and no view seated in it,
    /// nothing stands until a progress item or a paste's refusal is
    /// held, and nothing stands again once both are gone. The band's
    /// stand rule reads the state its chips are built from.
    #[gpui::test]
    fn a_native_chip_alone_stands_the_chips_band(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_declared_bands(cx, &["chips"]);
        let standing = |cx: &mut gpui::TestAppContext| -> Vec<String> {
            cx.update(|cx| {
                standing_bands(shell.read(cx), Edge::Top)
                    .into_iter()
                    .map(|(id, _, _)| id)
                    .collect()
            })
        };
        assert_eq!(
            standing(cx),
            Vec::<String>::new(),
            "declared, with no view seated and no chip held: nothing stands"
        );

        // A progress item alone.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.script_progress = Some(dropterm::core::status::ProgressItem {
                    id: "deploy".to_owned(),
                    title: "deploy".to_owned(),
                    total: Some(10),
                    done: 4,
                    cancellable: true,
                });
            });
        });
        assert_eq!(
            standing(cx),
            ["chips"],
            "a progress item alone stands the band"
        );
        let mut visual = draw_band_probe(&shell, None, cx);
        assert!(
            visual.debug_bounds("band-chips").is_some(),
            "the band paints"
        );
        assert!(
            visual.debug_bounds("band-chip-shell-progress").is_some(),
            "with its own chip"
        );
        close_probe(visual);

        // A paste's refusal alone, the progress item gone.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.script_progress = None;
                shell.paste_refusal = Some((
                    dropterm::core::status::PasteRefusal::OverCap,
                    Instant::now() + STATUS_REFUSAL_FLASH,
                ));
            });
        });
        assert_eq!(standing(cx), ["chips"], "a refusal alone stands the band");
        let mut visual = draw_band_probe(&shell, None, cx);
        assert!(
            visual.debug_bounds("band-chip-shell-refusal").is_some(),
            "with its verdict chip"
        );
        close_probe(visual);

        // Both gone.
        cx.update(|cx| shell.update(cx, |shell, _| shell.paste_refusal = None));
        assert_eq!(
            standing(cx),
            Vec::<String>::new(),
            "and nothing stands again"
        );
    }

    /// Every band's element hands the shell its two controls, the
    /// handle's drag and the menu's picks: the strip band's frame and
    /// every other band's view take the same two callbacks, and each
    /// routes into the shell. The Kit's menu is reachable by no
    /// headless pin (PB8), so the tie is held by its source, the way
    /// the New Tab row's is.
    #[test]
    fn every_band_s_element_reports_its_controls_to_the_shell() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        let bands = production
            .split("fn standing_bands(")
            .nth(1)
            .expect("the bands stand")
            .split("\n    }\n")
            .next()
            .expect("standing_bands' body");
        assert_eq!(
            bands.matches(".on_resize(on_resize)").count(),
            2,
            "the strip band's frame and every other band's view report the drag:\n{bands}"
        );
        assert_eq!(
            bands.matches(".on_menu_pick(on_menu_pick)").count(),
            2,
            "and the menu's picks:\n{bands}"
        );
        assert!(
            bands.contains("shell.band_resized(id, height, cx)")
                && bands.contains("Self::band_menu_pick(&shell_for_menu, id, pick, cx)"),
            "and each callback lands in the shell's own door:\n{bands}"
        );
    }

    /// The column composes through the one composer: no headless test
    /// renders the real column, since it needs a live pane, so the tie
    /// from `sliding_band` to the composer is held by its source.
    #[test]
    fn sliding_band_composes_its_column_through_the_one_composer() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        let band = production
            .split("fn sliding_band(")
            .nth(1)
            .expect("the band stands")
            .split("\n    }\n")
            .next()
            .expect("sliding_band's body");
        assert!(
            band.contains("crate::panels::column_rows(&self.standing(self.inputs.geometry.edge))")
                && band.contains("Self::column_children(&rows, pane_area, bands)"),
            "the rows come from the band state, and the composer lays them:\n{band}"
        );
    }

    /// The column composes its rows around the pane (panel-bands
    /// decision 4): the top rows in their order, the pane, then the
    /// bottom rows, each row taking its own band's element and the
    /// strip row the strip's.
    #[gpui::test]
    fn the_column_lays_the_top_rows_then_the_pane_then_the_bottom_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let rows = crate::panels::ColumnRows {
            top: vec![
                crate::panels::ColumnRow::Band("logs".to_owned()),
                crate::panels::ColumnRow::Strip,
            ],
            bottom: vec![
                crate::panels::ColumnRow::Band("chips".to_owned()),
                crate::panels::ColumnRow::Band("build".to_owned()),
            ],
        };
        let (_, cx) = cx.add_window_view(|_window, _cx| ColumnHost { rows });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let mut under = px(0.);
        for selector in ["row-logs", "row-strip", "pane", "row-chips", "row-build"] {
            let bounds = cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} lays"));
            assert!(
                bounds.origin.y >= under,
                "{selector} lays under the row before it: {bounds:?}"
            );
            under = bounds.origin.y + bounds.size.height;
        }
    }

    /// The distinct `(top, bottom)` border widths, in px, of the
    /// quads painted in the hairline's color, and how many quads the
    /// frame painted in all. The probe draws several frames and the
    /// scene keeps a quad for each, so one frame's hairline comes back
    /// more than once.
    fn hairline_widths(
        visual: &mut gpui::VisualTestContext,
        hairline: gpui::Hsla,
    ) -> (Vec<(f32, f32)>, usize) {
        visual.update(|window, _cx| {
            let painted = window.painted_quads();
            let mut widths: Vec<(f32, f32)> = Vec::new();
            for quad in painted.iter().filter(|quad| quad.border_color == hairline) {
                let width = (
                    quad.border_widths.top.as_f32(),
                    quad.border_widths.bottom.as_f32(),
                );
                if !widths.contains(&width) {
                    widths.push(width);
                }
            }
            (widths, painted.len())
        })
    }

    /// The strip band's hairline stands on the edge facing the pane on
    /// both band edges (panel-bands open question 7): on the band's
    /// top when it sits below the pane, on its bottom when moved
    /// above it.
    #[gpui::test]
    fn the_strip_band_s_hairline_stands_on_the_edge_facing_the_pane_on_both_band_edges(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (_, fg) = tab_bar::strip_pair(None);
        let hairline = gpui::Hsla {
            a: tab_bar::BORDER_ALPHA,
            ..fg
        };
        // The free edge of a top-anchored drawer: below the pane.
        let shell = shell_with_tabs(cx, "strip-hairline", 2);
        let mut visual = draw_band_probe(&shell, None, cx);
        let (widths, painted) = hairline_widths(&mut visual, hairline);
        assert!(
            widths.len() == 1 && widths[0].0 > 0. && widths[0].1 == 0.,
            "below the pane the hairline is the band's top edge, and the only one in its color: {widths:?} of {painted} quads"
        );
        close_probe(visual);

        // Moved to the top edge, the band menu's door: above the pane.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .bands
                    .get_mut(SHELL_BAND_ID)
                    .expect("the strip band")
                    .move_to(crate::panels::BandEdge::Top);
            });
        });
        let mut visual = draw_band_probe(&shell, None, cx);
        let (widths, painted) = hairline_widths(&mut visual, hairline);
        assert!(
            widths.len() == 1 && widths[0].0 == 0. && widths[0].1 > 0.,
            "above the pane the hairline is the band's bottom edge, and the only one in its color: {widths:?} of {painted} quads"
        );
    }

    /// A paneless Shell over a plugin dir whose one manifest declares
    /// `bands` and nothing else: no activation, so no script ever
    /// loads, and the bands stand by their declarations alone.
    fn shell_over_declared_bands(cx: &mut gpui::TestAppContext, bands: &[&str]) -> Entity<Shell> {
        let dir = ScratchDir::new("declared-bands");
        let plugin = dir.0.join("plugins").join("toolkit");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        let declared: Vec<String> = bands
            .iter()
            .map(|id| format!(r#"{{ "id": "{id}" }}"#))
            .collect();
        std::fs::write(
            plugin.join("plugin.json"),
            format!(r#"{{ "bands": [{}] }}"#, declared.join(", ")),
        )
        .expect("the manifest");
        let shell =
            shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
        keep_scratch(dir);
        shell
    }

    /// The catalog the palette opens over.
    fn catalog(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<Command> {
        cx.update(|cx| shell.read(cx).palette_catalog())
    }

    /// The catalog's `Bands` rows' ids, in catalog order.
    fn band_row_ids(catalog: &[Command]) -> Vec<&str> {
        catalog
            .iter()
            .filter(|row| row.section == Section::Bands)
            .map(|row| row.id.as_str())
            .collect()
    }

    /// The catalog's `Bands` rows' chord hints, in catalog order.
    fn band_row_chords(catalog: &[Command]) -> Vec<Option<String>> {
        catalog
            .iter()
            .filter(|row| row.section == Section::Bands)
            .map(|row| row.chord.clone())
            .collect()
    }

    /// The `Bands` row at `at`, in catalog order.
    fn band_row(catalog: &[Command], at: usize) -> &Command {
        catalog
            .iter()
            .filter(|row| row.section == Section::Bands)
            .nth(at)
            .unwrap_or_else(|| panic!("no Bands row {at}"))
    }

    /// Run a shell verb through the handoff the keyboard and the
    /// palette's route share, in the probe's window.
    fn verb(
        visual: &mut gpui::VisualTestContext,
        shell: &Entity<Shell>,
        action: &crate::terminal::input::TermAction,
    ) {
        visual.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.shell_verb(action, TabId(0), window, cx);
            });
        });
    }

    /// The catalog lists one `Bands` row per band, in declaration
    /// order, the strip band's first since it is a band too
    /// (panel-bands PB12): the chips band's is the registry's
    /// `toggle_status_bar` row under its chord, the others are
    /// `toggle_band_<id>` and unbound until bound. No id stands twice
    /// in the catalog, and a hidden band keeps its row, since it
    /// needs it to come back.
    #[expect(
        clippy::too_many_lines,
        reason = "the catalog's one walk: ids, chords, labels, verbs, a bound chord, the script rows' order, and a hidden band's row"
    )]
    #[gpui::test]
    fn the_palette_s_catalog_lists_one_row_per_band_under_bands(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_declared_bands(cx, &["chips", "build", "logs"]);
        let unbound = catalog(&shell, cx);
        assert_eq!(
            band_row_ids(&unbound),
            [
                "toggle_band_tab-strip",
                "toggle_status_bar",
                "toggle_band_build",
                "toggle_band_logs",
            ],
            "one row per band, in declaration order"
        );
        assert_eq!(
            band_row_chords(&unbound),
            [None, Some("Ctrl + Shift + B".to_owned()), None, None],
            "the chips band's chord, and no other"
        );
        assert_eq!(band_row(&unbound, 0).label, "Toggle the tab-strip band");
        assert_eq!(band_row(&unbound, 1).label, "Toggle the chips band");
        assert_eq!(
            band_row(&unbound, 0).verb,
            Verb::ToggleBand("tab-strip".to_owned()),
            "the strip's row carries its own id"
        );
        assert_eq!(
            band_row(&unbound, 2).verb,
            Verb::ToggleBand("build".to_owned()),
            "the verb carries the band's own id"
        );
        let mut every: Vec<&str> = unbound.iter().map(|row| row.id.as_str()).collect();
        every.sort_unstable();
        let before = every.len();
        every.dedup();
        assert_eq!(
            before,
            every.len(),
            "no id stands twice: the registry's row took its seat under Bands"
        );

        // A chord the user bound reaches its row through the shell's
        // config, the chips band's on its kept id.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let alt = dropterm::core::keybinds::ModifierName::Alt;
                shell.config.custom_key_binds.insert(
                    "toggle_status_bar".to_owned(),
                    dropterm::core::keybinds::Binding {
                        modifiers: vec![alt],
                        key: "J".to_owned(),
                    },
                );
                shell.config.custom_key_binds.insert(
                    "toggle_band_build".to_owned(),
                    dropterm::core::keybinds::Binding {
                        modifiers: vec![alt],
                        key: "G".to_owned(),
                    },
                );
            });
        });
        assert_eq!(
            band_row_chords(&catalog(&shell, cx)),
            [
                None,
                Some("Alt + J".to_owned()),
                Some("Alt + G".to_owned()),
                None
            ],
            "a customized binding survives on the kept id, and a band's own id is keybindable"
        );

        // The script commands follow the bands: each row searchable
        // from launch, under the script namespace's id.
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.note_script_commands(
                    vec![dropterm::core::keybinds::CommandRow {
                        name: "greet".to_owned(),
                        description: "Say hello".to_owned(),
                    }],
                    cx,
                );
            });
        });
        let with_scripts = catalog(&shell, cx);
        let scripts: Vec<(&str, &str)> = with_scripts
            .iter()
            .filter(|row| row.section == Section::ScriptCommands)
            .map(|row| (row.id.as_str(), row.label.as_str()))
            .collect();
        assert_eq!(
            scripts,
            [("script/greet", "Say hello")],
            "one row per script command"
        );
        let last_band = with_scripts
            .iter()
            .rposition(|row| row.section == Section::Bands)
            .expect("the bands list");
        let first_script = with_scripts
            .iter()
            .position(|row| row.section == Section::ScriptCommands)
            .expect("the script commands list");
        assert!(
            last_band < first_script,
            "the bands' rows stand before the script commands'"
        );

        // A hidden band keeps its row.
        cx.update(|cx| {
            shell.update(cx, |shell, cx| shell.toggle_band("build", cx));
        });
        assert_eq!(
            band_row_ids(&catalog(&shell, cx)).len(),
            4,
            "a hidden band still lists: it needs its row to come back"
        );
    }

    /// The palette opens over the catalog the shell composes: no test
    /// opens it without a pane, so the one line is held by its source.
    #[test]
    fn the_palette_opens_over_the_catalog_the_shell_composes() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        let open = production
            .split("fn toggle_palette(")
            .nth(1)
            .expect("the open stands")
            .split("\n    }\n")
            .next()
            .expect("the open's body");
        assert!(
            open.contains("let catalog = self.palette_catalog();"),
            "the open composes through the one catalog:\n{open}"
        );
        assert_eq!(
            production
                .matches("dropterm::core::palette::compose(")
                .count(),
            1,
            "and that catalog is the one place the catalog is composed"
        );
    }

    /// The chord hides and shows the chips band through the state
    /// file, never the config (panel-bands ruling 32): `Ctrl+Shift+B`
    /// resolves to the status bar's verb, and that verb, the band's
    /// own verb, and a palette pick's verb all land in one funnel.
    #[gpui::test]
    fn the_chord_s_verb_hides_and_shows_the_chips_band_through_the_state_file_never_the_config(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-chord");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        let config = cx.update(|cx| shell.read(cx).config.clone());
        let mut visual = draw_band_probe(&shell, None, cx);

        // The chord's action, as the key map resolves its registry row.
        let chord = crate::terminal::input::action_from_id("toggle_status_bar")
            .expect("the registry row resolves");
        assert_eq!(chord, crate::terminal::input::TermAction::ToggleStatusBar);
        verb(&mut visual, &shell, &chord);
        assert!(read_chips_band(&shell, cx).1, "hidden by the chord");
        assert!(
            !written(&state, |entry| entry.hidden),
            "the write waits for the tick"
        );
        pump_bands(&shell, cx);
        assert!(
            written(&state, |entry| entry.hidden),
            "written to the state file"
        );

        verb(
            &mut visual,
            &shell,
            &crate::terminal::input::TermAction::ToggleBand(CHIPS_BAND_ID.to_owned()),
        );
        pump_bands(&shell, cx);
        assert!(
            !read_chips_band(&shell, cx).1,
            "shown again by the band's own verb, the palette pick's"
        );
        assert!(written(&state, |entry| !entry.hidden));

        assert_eq!(
            cx.update(|cx| shell.read(cx).config.clone()),
            config,
            "config.ron's keys are not touched"
        );
    }

    /// A stale id, a band no plugin declares any more, plans nothing
    /// and costs one line: no flag moves and nothing is written.
    #[gpui::test]
    fn a_stale_band_toggle_plans_nothing_and_costs_one_line(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (_dir, state) = band_state_scratch("band-stale");
        let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
        let mut visual = draw_band_probe(&shell, None, cx);
        verb(
            &mut visual,
            &shell,
            &crate::terminal::input::TermAction::ToggleBand("gone".to_owned()),
        );
        assert_eq!(
            read_chips_band(&shell, cx),
            (DeclaredEdge::Free, false, 28),
            "no flag moves"
        );
        pump_bands(&shell, cx);
        assert!(!state.exists(), "nothing is written");
    }

    /// The drain routes real host events into the band state
    /// (panel-bands): a plugin's view seated in a declared band
    /// answers an ask, the mirror's fact crosses to it, and the chip
    /// paints off the reply that landed through the drain. The
    /// paneless floor never dispatches, so the test seeds the host by
    /// hand, the ask carrying the mirror a pane'd refresh would hold.
    #[gpui::test]
    fn the_drain_routes_real_host_events_into_the_band_state(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("segments");
        let plugin = dir.0.join("plugins").join("net");
        std::fs::create_dir_all(&plugin).expect("plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
        )
        .expect("fixture manifest");
        std::fs::write(
            plugin.join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.panel_view('net', { container = 'chips', title = 'Net' }, function(ctx)\n\
               return { rows = {\n\
                 { chip = 'cwd', text = 'cwd' },\n\
                 { text = 'ctx:' .. tostring(ctx.cwd) },\n\
               } }\n\
             end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        // Phase 1: the registry lands. The first pump's startup mark
        // is the work item that loads the script (declared
        // `on_startup`), and the load reports its view through the
        // drain.
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.pump(cx);
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.panel_views.iter().any(|view| view.id == "net")
            }),
            "the load's view sync must land through the drain"
        );
        // Phase 2: the ask carries the mirror the shell holds, under
        // the token the rail armed, and the reply lands in the state
        // through the drain.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.status_mirror = serde_json::json!({ "cwd": "/home/u/src" });
                shell.panel_ask_tick();
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| shell.panel_rail.has_content("net")),
            "the drain must route the ask's reply into the state"
        );
        assert_eq!(
            cx.update(|cx| view_text(shell.read(cx), "net").expect("the view's answer landed")),
            "ctx:/home/u/src",
            "the ctx crossed: the view answered with the mirrored cwd"
        );
        // Phase 2: the band paints the chip off the landed reply.
        let mut visual = draw_band_probe(&shell, None, cx);
        assert!(
            visual.debug_bounds("band-chip-net-cwd").is_some(),
            "a real reply lands in the band through the drain"
        );
    }

    /// The reserved emit's surviving half (panel-bands): a script's
    /// `emit('status-refresh')` lands as a dirty request, and the
    /// drain's arm marks the rail dirty, so the next ask is due at
    /// once, with no interval past.
    #[gpui::test]
    fn a_scripted_status_refresh_pulls_the_rail_s_ask(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("refresh-pull");
        let plugin = dir.0.join("plugins").join("net");
        std::fs::create_dir_all(&plugin).expect("plugin dir");
        std::fs::write(
            plugin.join("plugin.json"),
            r#"{ "activation": ["on_startup"] }"#,
        )
        .expect("fixture manifest");
        std::fs::write(
            plugin.join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.panel_view('net', { container = 'right-rail', title = 'Net' }, function()\n\
               return { rows = { { text = 'x' } } }\n\
             end)\n\
             d.on('wake', function() d.emit('status-refresh', {}) end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.pump(cx);
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.panel_views.iter().any(|view| view.id == "net")
            }),
            "the load's view sync lands through the drain"
        );
        // The sync arms the boot ask. With it spent, and no interval
        // past (every decision reads the same instant), nothing is due.
        let asked_at = Instant::now();
        let due = |cx: &mut gpui::TestAppContext| {
            cx.update(|cx| {
                shell.update(cx, |shell, _| {
                    shell.panel_rail.requery_due(asked_at, true, None).is_some()
                })
            })
        };
        assert!(due(cx), "the sync arms the boot ask");
        assert!(
            !due(cx),
            "the boot ask spent, and no pull yet: nothing is due with no interval past"
        );
        // The scripted refresh: the host translates the reserved emit
        // into the dirty request, and the drain's arm marks the rail.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let pulled = loop {
            let pulled = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.panel_rail.requery_due(asked_at, true, None).is_some()
                })
            });
            if pulled || Instant::now() >= deadline {
                break pulled;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(
            pulled,
            "the dirty pull makes the rail's next ask due at once"
        );
    }

    /// The drain stores the script progress item (progress-slot spec)
    /// and the chips band carries it (panel-bands decision 8): the
    /// shell's own progress chip paints while an item stands, with no
    /// plugin chip beside it, and leaves when the script finishes it.
    /// The fixture declares the chips band and seats no view in it, so
    /// the band stands on the shell's own chip or not at all.
    #[gpui::test]
    fn the_drain_stores_the_script_progress_item_and_the_band_carries_it(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("progress");
        std::fs::create_dir_all(dir.0.join("plugins").join("deploy")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("deploy").join("plugin.json"),
            r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
        )
        .expect("fixture manifest");
        std::fs::write(
            dir.0.join("plugins").join("deploy").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.on('go', function() d.progress.open('deploy', { title = 'Deploying', total = 10 }) end)\n\
             d.on('stop', function() d.progress.finish('deploy') end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        let send = |event: &str, cx: &mut gpui::TestAppContext| {
            cx.update(|cx| {
                shell.update(cx, |shell, _| {
                    shell
                        .lua_host
                        .send(dropterm::core::lua_host::HostCommand::Emit {
                            event: event.to_owned(),
                            payload: serde_json::json!({}),
                        });
                });
            });
        };
        // Drain until the stored item answers a predicate, or the
        // deadline passes: the host thread works off its own clock.
        let settle = |want: fn(Option<&dropterm::core::status::ProgressItem>) -> bool,
                      cx: &mut gpui::TestAppContext| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let stored = cx.update(|cx| {
                    shell.update(cx, |shell, cx| {
                        shell.drain_lua_host(cx);
                        shell.script_progress.clone()
                    })
                });
                if want(stored.as_ref()) || Instant::now() >= deadline {
                    return stored;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let item = dropterm::core::status::ProgressItem {
            id: "deploy".to_owned(),
            title: "Deploying".to_owned(),
            total: Some(10),
            done: 0,
            cancellable: false,
        };

        // Before any item: no chip, and no band.
        let mut visual = draw_band_probe(&shell, None, cx);
        assert!(
            visual.debug_bounds("band-chips").is_none(),
            "no item, no chip, no band"
        );

        // Open: the drain stores the whole item, and the chips band
        // stands on its own chip.
        send("go", cx);
        assert_eq!(
            settle(|item| item.is_some_and(|item| item.id == "deploy"), cx),
            Some(item.clone()),
            "the drain must store the host's whole item"
        );
        draw_a_frame(&mut visual);
        assert!(
            visual.debug_bounds("band-chips").is_some(),
            "the chips band stands on the progress chip alone"
        );
        assert!(
            visual.debug_bounds("band-chip-shell-progress").is_some(),
            "the chips band carries the progress chip"
        );

        // Finish empties the seat, and the chip leaves with it.
        send("stop", cx);
        assert_eq!(
            settle(|item| item.is_none(), cx),
            None,
            "finish empties the seat"
        );
        draw_a_frame(&mut visual);
        assert!(
            visual.debug_bounds("band-chip-shell-progress").is_none(),
            "no item, no chip"
        );
        assert!(
            visual.debug_bounds("band-chips").is_none(),
            "and no band: nothing else stands in it"
        );
    }
    /// The shell's progress chip's address: the shell's own view,
    /// the chip `progress`.
    fn progress_chip_key() -> ChipKey {
        ChipKey {
            view: SHELL_CHIPS.to_owned(),
            chip: "progress".to_owned(),
        }
    }

    /// Click the chips band's progress chip, the item standing: the
    /// band reports the click as the shell's own, and the shell forks
    /// on the item.
    fn click_progress_chip(
        shell: &mut Shell,
        item: dropterm::core::status::ProgressItem,
        cx: &mut Context<Shell>,
    ) {
        shell.script_progress = Some(item);
        shell.band_chip_pressed(&progress_chip_key(), &ChipClick::Progress, cx);
    }

    #[gpui::test]
    fn a_cancellable_chip_click_emits_the_four_key_cancel_and_a_plain_one_copies(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("progress-click");
        let plugins = dir.0.join("plugins");
        std::fs::create_dir_all(plugins.join("listener")).expect("the plugin dir");
        std::fs::write(plugins.join("listener").join("plugin.lua"), SLOT_ECHO)
            .expect("the fixture writes");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        // The startup mark, as the dialog harness sends it (see
        // `mount_dialog_in_shell`): the listener loads behind it, and
        // no pump sends a second.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.pending_startup = None;
                shell.startup_marked = true;
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
            });
        });
        let item = |cancellable: bool| dropterm::core::status::ProgressItem {
            id: "deploy".to_owned(),
            title: "Deploying".to_owned(),
            total: Some(10),
            done: 3,
            cancellable,
        };
        // The listener's echo, read once it lands: the shell drains
        // until the dialog the handler opens is pending.
        let echo = |cx: &mut gpui::TestAppContext| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let pending = cx.update(|cx| {
                    shell.update(cx, |shell, cx| {
                        shell.drain_lua_host(cx);
                        shell.pending_dialog.clone()
                    })
                });
                if pending.is_some() || Instant::now() >= deadline {
                    return pending;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        };

        // A cancellable chip: the click is the cancel and nothing
        // else. No copy flashes, the chip stays for the script to
        // finish, and the listener hears exactly the four keys.
        cx.update(|cx| shell.update(cx, |shell, cx| click_progress_chip(shell, item(true), cx)));
        assert_eq!(
            cx.update(|cx| {
                shell
                    .read(cx)
                    .chip_copied
                    .as_ref()
                    .map(|(key, _)| key.clone())
            }),
            None,
            "the cancel click copies nothing"
        );
        assert!(
            cx.update(|cx| shell.read(cx).script_progress.is_some()),
            "the chip stays until the script finishes it"
        );
        let spec = echo(cx).expect("the listener heard the cancel");
        assert_eq!(
            spec.title, "element_id kind slot surface | cancel | deploy | - | -",
            "exactly the contract's four keys: surface, slot, element_id, kind"
        );

        // A plain chip: the click is the band's copy, and nothing
        // rides the bus. The echo above is the positive control.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.pending_dialog = None;
                shell.chip_copied = None;
            });
        });
        cx.update(|cx| shell.update(cx, |shell, cx| click_progress_chip(shell, item(false), cx)));
        assert_eq!(
            cx.update(|cx| {
                shell
                    .read(cx)
                    .chip_copied
                    .as_ref()
                    .map(|(key, _)| key.clone())
            }),
            Some(progress_chip_key()),
            "the copy verb ran: its flash stands on the progress chip"
        );
        assert_eq!(
            cx.update(|cx| cx.read_from_clipboard())
                .and_then(|copied| copied.text()),
            Some("Deploying 30%".to_owned()),
            "the display without the glyph, the copy segments' payload"
        );
        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            let heard = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.pending_dialog.is_some()
                })
            });
            assert!(!heard, "a plain chip's click emits nothing");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The shell's own progress chip leads the chips band, and gives
    /// its seat first when the band overflows (panel-bands decision
    /// 8): a column with room for the plugin chips and none for it
    /// beside them keeps the plugin chips and drops it. The widths
    /// are read off a wide frame, and that window closes before the
    /// narrow one opens: two probe windows painting one shell's bands
    /// would fight over one recorder cell and never settle.
    #[gpui::test]
    fn the_progress_chip_leads_the_chips_band_and_drops_first(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(
            cx,
            "    { chip = 'a', text = 'a' },\n    { chip = 'b', text = 'b' },",
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.script_progress = Some(dropterm::core::status::ProgressItem {
                    id: "deploy".to_owned(),
                    title: "deploy".to_owned(),
                    total: Some(10),
                    done: 4,
                    cancellable: true,
                });
            });
        });
        // Wide: the progress chip leads, left of the first plugin chip.
        let mut wide = draw_band_probe(&shell, Some(2000.0), cx);
        let progress = wide
            .debug_bounds("band-chip-shell-progress")
            .expect("the progress chip paints");
        let a = wide
            .debug_bounds("band-chip-chips-a")
            .expect("the first plugin chip");
        let band = wide.debug_bounds("band-chips").expect("the band");
        assert!(
            progress.origin.x + progress.size.width <= a.origin.x,
            "the progress chip leads: {progress:?} before {a:?}"
        );
        // The band's own padding at each end is read off the wide frame.
        let pad = progress.origin.x - band.origin.x;
        wide.update(|window, _| window.remove_window());
        cx.run_until_parked();
        // A column with room for the progress chip alone, and for the
        // two plugin chips together, but not for all three: beside the
        // whole progress chip no plugin chip seats, the elision remedy
        // seats the first beside an elided one and drops the second, and
        // only the progress chip giving its seat first leaves the two
        // plugin chips standing.
        let narrow = progress.size.width + 2.0 * pad + gpui::px(2.0);
        let mut narrow_view = draw_band_probe(&shell, Some(f32::from(narrow)), cx);
        assert!(
            narrow_view
                .debug_bounds("band-chip-shell-progress")
                .is_none(),
            "the progress chip gives its seat first"
        );
        assert!(
            narrow_view.debug_bounds("band-chip-chips-a").is_some()
                && narrow_view.debug_bounds("band-chip-chips-b").is_some(),
            "and the plugin chips stand"
        );
    }
    /// The paste-refusal verdict is the shell's own chip (panel-bands
    /// decision 8, this plan's default 1): it stands on the chips band
    /// while its window stands, behind the progress chip and before
    /// the plugin chips, and one refresh past its window retires it.
    #[gpui::test]
    fn the_refusal_chip_stands_on_the_chips_band_for_its_window(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.script_progress = Some(dropterm::core::status::ProgressItem {
                    id: "deploy".to_owned(),
                    title: "deploy".to_owned(),
                    total: Some(10),
                    done: 4,
                    cancellable: true,
                });
                shell.paste_refusal = Some((
                    dropterm::core::status::PasteRefusal::OverCap,
                    Instant::now() + STATUS_REFUSAL_FLASH,
                ));
            });
        });
        let mut visual = draw_band_probe(&shell, Some(2000.0), cx);
        let progress = visual
            .debug_bounds("band-chip-shell-progress")
            .expect("the progress chip paints");
        let refusal = visual
            .debug_bounds("band-chip-shell-refusal")
            .expect("the refusal chip paints");
        let first = visual
            .debug_bounds("band-chip-chips-cwd")
            .expect("the first plugin chip");
        assert!(
            progress.origin.x + progress.size.width <= refusal.origin.x
                && refusal.origin.x + refusal.size.width <= first.origin.x,
            "the shell's chips lead, the progress chip first: {progress:?} {refusal:?} {first:?}"
        );
        // The window passes: one refresh retires the chip, and the
        // progress chip stays.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                if let Some((_, until)) = shell.paste_refusal.as_mut() {
                    *until = Instant::now()
                        .checked_sub(Duration::from_secs(1))
                        .expect("a second ago stands");
                }
            });
        });
        cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
        draw_a_frame(&mut visual);
        assert!(
            visual.debug_bounds("band-chip-shell-refusal").is_none(),
            "past its window the chip is gone"
        );
        assert!(
            visual.debug_bounds("band-chip-shell-progress").is_some(),
            "and the progress chip stays"
        );
    }

    /// The old status band's selector stands in no source file
    /// (panel-bands ruling 2). A real frame needs a live pane, so the
    /// painted half of the clause is a walk row.
    #[test]
    fn no_status_band_selector_stands_in_the_source() {
        fn visit(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("the source dir reads") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && std::fs::read_to_string(&path)
                        .expect("a source file reads")
                        .contains("\"status-band\"")
                {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(
            found.is_empty(),
            "the old status band's selector stands in: {found:?}"
        );
    }

    /// The tab-title round trip, end to end over the real host
    /// (panel-bands ruling 33 and ruling 14): out of the box no
    /// program renames a tab; the pump's startup mark wakes the host,
    /// its load delivers the provider, the provider's arrival asks
    /// every tab once, and the answers land on the records. No mode
    /// is set anywhere: there is none.
    #[gpui::test]
    fn the_tab_title_round_trip_lands_script_answers_on_the_records(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("tabtitles");
        std::fs::create_dir_all(dir.0.join("plugins").join("titles")).expect("plugin dir");
        // The spec's own success criterion as the fixture: an OSC
        // title shows through the provider, an empty one reads 'shell'.
        std::fs::write(
            dir.0.join("plugins").join("titles").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.tab_title(function(p)\n\
               return (p.title ~= '' and p.title) or 'shell'\n\
             end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        // Two tab records (the paneless floor carries no panes; the
        // records and the drain are the session's own), the second
        // carrying an OSC report landed through the poll's own write
        // path.
        let (first, second) = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let first = shell.tabs.spawn(false);
                let second = shell.tabs.spawn(false);
                assert!(
                    shell
                        .tabs
                        .sync_title(second, Some("vim main.rs".to_owned()), None)
                );
                Shell::sync_tab_titles(shell, cx);
                (first, second)
            })
        });
        let title_of = |id: TabId| {
            cx.update(|cx| {
                shell
                    .read(cx)
                    .tabs
                    .records()
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| (tab.title.clone(), tab.script_title.clone()))
            })
        };
        // No provider is known: nobody is asked, and the tab whose
        // shell reported a title still reads `Terminal N`.
        assert_eq!(
            title_of(second),
            Some(("Terminal 2".to_owned(), None)),
            "out of the box no program renames a tab"
        );
        assert_eq!(title_of(first), Some(("Terminal 1".to_owned(), None)));

        // The pump's startup mark is the host's first work item
        // (panel-bands decision 11): its load delivers the provider
        // sync, whose arrival asks both tabs in one batched dispatch.
        cx.update(|cx| shell.update(cx, Shell::pump));
        let deadline = Instant::now() + Duration::from_secs(5);
        let answered = loop {
            cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    Shell::sync_tab_titles(shell, cx);
                });
            });
            let landed = title_of(first).is_some_and(|(_, answer)| answer.is_some())
                && title_of(second).is_some_and(|(_, answer)| answer.is_some());
            if landed || Instant::now() >= deadline {
                break landed;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(answered, "the arrival asks both tabs and the answers land");
        assert_eq!(
            title_of(first),
            Some(("shell".to_owned(), Some("shell".to_owned()))),
            "the reportless tab renders the provider's fallback, its answer latched"
        );
        assert_eq!(
            title_of(second),
            Some(("vim main.rs".to_owned(), Some("vim main.rs".to_owned()))),
            "the OSC title shows through the provider, its answer latched"
        );
        // The rename stays authoritative against the landed answers:
        // a commit after the answers keeps winning (core-pinned in
        // the unit suite; here the live write path agrees).
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(shell.tabs.commit_rename(first, "work"));
            });
        });
        assert_eq!(
            title_of(first).map(|(title, _)| title),
            Some("work".to_owned()),
            "a manual rename after an answer still wins"
        );
    }

    /// The title ask rows carry each tab's folder and profile name
    /// (panel-bands decision 14): a provider reads both in its ctx,
    /// and a tab with neither reads nil for both.
    #[gpui::test]
    fn the_title_ask_rows_carry_each_tab_s_folder_and_profile_name(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("titlerows");
        std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("rows").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.tab_title(function(p)\n\
               return (p.profile or 'none') .. '@' .. (p.cwd or 'none')\n\
             end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        let (plain, profiled) = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let plain = shell.tabs.spawn(false);
                let profiled = shell.tabs.spawn(false);
                assert!(shell.tabs.sync_title(
                    profiled,
                    None,
                    Some(std::path::PathBuf::from("/tmp/rows"))
                ));
                shell
                    .tabs
                    .note_spawn_facts(profiled, Some("work".to_owned()), false);
                Shell::sync_tab_titles(shell, cx);
                (plain, profiled)
            })
        });
        let title_of = |id: TabId| {
            cx.update(|cx| {
                shell
                    .read(cx)
                    .tabs
                    .records()
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| (tab.title.clone(), tab.script_title.clone()))
            })
        };
        cx.update(|cx| shell.update(cx, Shell::pump));
        let deadline = Instant::now() + Duration::from_secs(5);
        let answered = loop {
            cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    Shell::sync_tab_titles(shell, cx);
                });
            });
            let landed = title_of(plain).is_some_and(|(_, answer)| answer.is_some())
                && title_of(profiled).is_some_and(|(_, answer)| answer.is_some());
            if landed || Instant::now() >= deadline {
                break landed;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(
            answered,
            "the provider's arrival asks both tabs and the answers land"
        );
        assert_eq!(
            title_of(plain),
            Some(("none@none".to_owned(), Some("none@none".to_owned()))),
            "a plain tab carries neither, and the provider reads nil for both"
        );
        assert_eq!(
            title_of(profiled),
            Some((
                "work@/tmp/rows".to_owned(),
                Some("work@/tmp/rows".to_owned())
            )),
            "the folder and the profile name ride the tab's row"
        );
    }

    /// One tab's state as the records hold it: the display title and
    /// the decoration.
    fn tab_state(
        cx: &gpui::TestAppContext,
        shell: &Entity<Shell>,
        id: TabId,
    ) -> Option<(String, Option<dropterm::core::tabs::TabDecoration>)> {
        cx.update(|cx| {
            shell
                .read(cx)
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| (tab.title.clone(), tab.decoration.clone()))
        })
    }

    /// Drain the host and re-ask until `until` holds or its deadline
    /// passes, the pump's startup mark waking the host first.
    fn settle_tab_asks(
        cx: &gpui::TestAppContext,
        shell: &Entity<Shell>,
        until: impl Fn() -> bool,
        what: &str,
    ) {
        cx.update(|cx| shell.update(cx, Shell::pump));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !until() && Instant::now() < deadline {
            cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    Shell::sync_tab_titles(shell, cx);
                });
            });
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(until(), "{what}");
    }

    /// A Shell over one strip decoration source on a real host
    /// (panel-bands decision 13), with no title provider standing.
    /// The fixture answers a `remote` decoration for a tab whose
    /// report starts `ssh `, and a malformed `text` entry for one that
    /// starts `bad`. Three tabs stand when it returns, in order: the
    /// plain one (no report), `ssh web-prod`, and `ssh once`, the two
    /// named ones decorated by the source's first answer.
    fn shell_over_a_tab_chips_source(
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<Shell>, ScratchDir, [TabId; 3]) {
        let dir = ScratchDir::new("tabchips");
        std::fs::create_dir_all(dir.0.join("plugins").join("chips")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("chips").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.tab_chips(function(tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { badge = 'remote', class = 'ssh', tip = 'A remote shell' }\n\
                 elseif tab.title:match('^bad') then\n\
                   out[tab.id] = { text = 'HACKED' }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        let tabs = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let plain = shell.tabs.spawn(false);
                let remote = shell.tabs.spawn(false);
                let flips = shell.tabs.spawn(false);
                assert!(
                    shell
                        .tabs
                        .sync_title(remote, Some("ssh web-prod".to_owned()), None)
                );
                assert!(
                    shell
                        .tabs
                        .sync_title(flips, Some("ssh once".to_owned()), None)
                );
                Shell::sync_tab_titles(shell, cx);
                [plain, remote, flips]
            })
        });
        assert_eq!(
            tab_state(cx, &shell, tabs[1]),
            Some(("Terminal 2".to_owned(), None)),
            "no source is known yet: nothing is decorated"
        );
        let flips = tabs[2];
        settle_tab_asks(
            cx,
            &shell,
            || tab_state(cx, &shell, flips).is_some_and(|(_, decoration)| decoration.is_some()),
            "the source's arrival asks every tab and its answers land",
        );
        (shell, dir, tabs)
    }

    /// The strip's decoration round trip (panel-bands decision 13):
    /// the pump's startup mark wakes the host, its load delivers the
    /// source, the arrival asks every tab, and the answer lands on the
    /// tabs it names alone. No title provider stands: the two seats
    /// gate apart. The label is the record's title whatever the source
    /// returned.
    #[gpui::test]
    fn the_tab_chips_round_trip_decorates_the_named_tab_and_never_a_label(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (shell, _dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
        let decoration = dropterm::core::tabs::TabDecoration {
            badge: Some("remote".to_owned()),
            class: Some("ssh".to_owned()),
            tip: Some("A remote shell".to_owned()),
        };
        assert_eq!(
            tab_state(cx, &shell, remote),
            Some(("Terminal 2".to_owned(), Some(decoration.clone()))),
            "the named tab wears its decoration, and its label is the record's title"
        );
        assert_eq!(
            tab_state(cx, &shell, flips),
            Some(("Terminal 3".to_owned(), Some(decoration.clone()))),
            "a second named tab wears the same"
        );
        assert_eq!(
            tab_state(cx, &shell, plain),
            Some(("Terminal 1".to_owned(), None)),
            "a tab the answer leaves out has none"
        );
    }

    /// A later answer rewrites what it covers (panel-bands decision
    /// 13): a moved report re-asks, a tab the new answer leaves out
    /// loses its decoration, a refused entry keeps the prior one, and
    /// no label moves whatever the source returned.
    #[gpui::test]
    fn a_later_tab_chips_answer_clears_a_left_out_tab_and_a_refused_entry_keeps_its_prior(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (shell, _dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
        let decoration = dropterm::core::tabs::TabDecoration {
            badge: Some("remote".to_owned()),
            class: Some("ssh".to_owned()),
            tip: Some("A remote shell".to_owned()),
        };
        // The reports move: one tab stops matching, so the answer
        // leaves it out; the other's entry turns malformed, which is
        // refused.
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                assert!(
                    shell
                        .tabs
                        .sync_title(remote, Some("vim main.rs".to_owned()), None)
                );
                assert!(
                    shell
                        .tabs
                        .sync_title(flips, Some("bad news".to_owned()), None)
                );
                Shell::sync_tab_titles(shell, cx);
            });
        });
        settle_tab_asks(
            cx,
            &shell,
            || tab_state(cx, &shell, remote).is_some_and(|(_, decoration)| decoration.is_none()),
            "a moved report re-asks, and the new answer lands",
        );
        assert_eq!(
            tab_state(cx, &shell, remote),
            Some(("Terminal 2".to_owned(), None)),
            "a tab the new answer leaves out loses its decoration"
        );
        assert_eq!(
            tab_state(cx, &shell, flips),
            Some(("Terminal 3".to_owned(), Some(decoration))),
            "a refused entry keeps the prior decoration"
        );
        for (id, title) in [
            (plain, "Terminal 1"),
            (remote, "Terminal 2"),
            (flips, "Terminal 3"),
        ] {
            assert_eq!(
                tab_state(cx, &shell, id).map(|(title, _)| title),
                Some(title.to_owned()),
                "the label is the record's title whatever the source returned"
            );
        }
    }

    // --- the tab verbs through the shell (panel-bands decision 16) ---

    /// A Shell over one plugin whose `go` handler runs `body`, with
    /// the pump's startup mark sent: the host's load delivers the
    /// handler.
    fn shell_over_a_tab_verbs_plugin(
        cx: &mut gpui::TestAppContext,
        tag: &str,
        body: &str,
    ) -> (Entity<Shell>, ScratchDir) {
        let dir = ScratchDir::new(tag);
        std::fs::create_dir_all(dir.0.join("plugins").join("tabs")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("tabs").join("plugin.lua"),
            format!("local d = require('dropterm')\nd.on('go', function() {body} end)"),
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| shell.update(cx, Shell::pump));
        (shell, dir)
    }

    /// Three tabs on the shell, then the mirror's push: the tick's own
    /// order, by hand.
    fn three_tabs_and_the_mirror(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> [TabId; 3] {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let tabs = [
                    shell.tabs.spawn(false),
                    shell.tabs.spawn(false),
                    shell.tabs.spawn(false),
                ];
                Shell::push_tabs_mirror(shell);
                tabs
            })
        })
    }

    /// The plugin's `go` event over the real host.
    fn run_go(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "go".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
    }

    /// The ids of the shell's tabs, in strip order.
    fn tab_ids(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<TabId> {
        cx.update(|cx| {
            shell
                .read(cx)
                .tabs
                .records()
                .iter()
                .map(|tab| tab.id)
                .collect()
        })
    }

    /// The tab verbs leave the list as the strip's own callbacks do
    /// (panel-bands decision 16): select, rename, move, and pin over
    /// a real host land the same records as `select_tab`, the rename
    /// commit, `tab_moved`, and the pin toggle called by hand.
    #[gpui::test]
    fn the_tab_verbs_leave_the_list_as_the_strip_s_callbacks_do(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (verbs, _dir) = shell_over_a_tab_verbs_plugin(
            cx,
            "tab-verbs",
            "d.tabs.select(1); d.tabs.rename(0, 'work'); d.tabs.move(1, 1); d.tabs.pin(2)",
        );
        three_tabs_and_the_mirror(&verbs, cx);
        run_go(&verbs, cx);
        assert!(
            drain_until(cx, &verbs, |shell| {
                shell.tabs.records().iter().any(|tab| tab.pinned)
            }),
            "the verbs land, the pin among them"
        );
        let by_verb = cx.update(|cx| verbs.read(cx).tabs.records().to_vec());

        let (plain, _plain_dir) = shell_over_a_tab_verbs_plugin(cx, "tab-callbacks", "unused");
        cx.update(|cx| {
            plain.update(cx, |shell, cx| {
                for _ in 0..3 {
                    shell.tabs.spawn(false);
                }
                shell.select_tab(TabId(1), cx);
                assert!(shell.tabs.commit_rename(TabId(0), "work"));
                shell.tab_moved(TabId(1), 0, cx);
                assert!(shell.tabs.toggle_pin(TabId(2)));
            });
        });
        let by_hand = cx.update(|cx| plain.read(cx).tabs.records().to_vec());
        assert_eq!(
            by_verb, by_hand,
            "the verbs and the callbacks leave one list"
        );
        assert_eq!(
            by_verb.iter().map(|tab| tab.id).collect::<Vec<_>>(),
            vec![TabId(1), TabId(0), TabId(2)],
            "tab 1 moved to the first row, as the 1-based index 1 says"
        );
        assert_eq!(by_verb[1].title, "work", "the rename is the user rename");
        assert!(by_verb[2].pinned, "the pin toggled");
        assert_eq!(
            cx.update(|cx| verbs.read(cx).tabs.active_id()),
            Some(TabId(1)),
            "the select landed"
        );
    }

    /// A pinned tab's move costs one line and moves nothing, and a
    /// verb for a tab that closed since the mirror's last push costs
    /// one line and nothing else: the order and the active tab stand.
    /// The handler's last verb is the sentinel that the two before it
    /// were judged.
    #[gpui::test]
    fn a_pinned_tab_s_move_and_a_closed_tab_s_verb_move_nothing(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _dir) = shell_over_a_tab_verbs_plugin(
            cx,
            "tab-refused",
            "d.tabs.pin(1); d.tabs.move(1, 0); d.tabs.select(2); d.tabs.pin(0)",
        );
        three_tabs_and_the_mirror(&shell, cx);
        // The tab closes with no push behind it: the mirror still
        // holds it.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(shell.tabs.close(TabId(2)).is_some());
            });
        });
        // The active tab as the verbs find it: the select that lands
        // nowhere must leave it standing.
        let active = cx.update(|cx| shell.read(cx).tabs.active_id());
        run_go(&shell, cx);
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .tabs
                    .records()
                    .iter()
                    .any(|tab| tab.id == TabId(0) && tab.pinned)
            }),
            "the handler ran through: its last verb landed"
        );
        let state = cx.update(|cx| {
            let shell = shell.read(cx);
            (
                shell
                    .tabs
                    .records()
                    .iter()
                    .map(|tab| tab.id)
                    .collect::<Vec<_>>(),
                shell.tabs.active_id(),
                shell.tabs.records()[1].pinned,
            )
        });
        assert_eq!(
            state,
            (vec![TabId(0), TabId(1)], active, true),
            "the pinned tab did not move and the closed tab's select landed nowhere"
        );
    }

    /// `close` rides the close gate (panel-bands decision 16), as the
    /// strip's own close glyph does: an unpinned tab closes, and a
    /// pinned one is refused.
    #[gpui::test]
    fn a_tab_verb_s_close_rides_the_close_gate(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _dir) = shell_over_a_tab_verbs_plugin(
            cx,
            "tab-close",
            "d.tabs.close(2); d.tabs.pin(1); d.tabs.close(1)",
        );
        three_tabs_and_the_mirror(&shell, cx);
        run_go(&shell, cx);
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.tabs.records().iter().any(|tab| tab.pinned)
            }),
            "the handler ran through: its pin landed"
        );
        assert_eq!(
            tab_ids(&shell, cx),
            vec![TabId(0), TabId(1)],
            "the unpinned tab closed and the pinned one was refused"
        );
    }

    /// The routing `just check` can hold for the two verbs that boot
    /// a pane, and only as a source pin: `new` takes the `+`'s door
    /// and `duplicate` the menu row's, since no headless test can
    /// spawn a tab.
    #[test]
    fn the_new_and_duplicate_verb_arms_take_the_strip_s_own_doors() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        assert!(
            production.contains("None => self.new_tab(cx),")
                && production.contains("Some(index) => self.open_profile_tab(index, cx),")
                && production.contains("self.duplicate_tab(id, cx);"),
            "the verbs and the strip's rows are one door"
        );
    }

    /// The refusals only the shell can know are each said, at one line
    /// (panel-bands decision 16): a tab gone since the mirror's last
    /// push, a pinned tab's move, and a profile name the config does
    /// not carry. The lines go to stdout, so the pin reads the source.
    #[test]
    fn the_shell_s_tab_verb_refusals_are_each_said_at_one_line() {
        let source = include_str!("app_shell.rs");
        let production = source
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .expect("the production half");
        assert!(
            production.contains("dropterm: plugins: tabs {verb} dropped: tab {tab} is gone")
                && production.contains("dropterm: plugins: tabs move dropped: tab {tab} is pinned")
                && production
                    .contains("dropterm: plugins: tabs new dropped: no profile named {name}"),
            "each shell-side refusal is one line"
        );
    }

    /// `new` is the `+`'s door: the verb spawns a tab, which boots a
    /// real pane. Ignored, as every pin that boots a pane is: the
    /// class docs/research/pty-test-gate.md diagnoses, a live PTY
    /// reader tripping the test scheduler's thread-affinity gate under
    /// load. Read the stdout, not the exit code.
    #[ignore = "boots a real pane: the class docs/research/pty-test-gate.md diagnoses, a live PTY reader tripping the test scheduler's thread-affinity gate under load, as every pane-booting pin records — read the stdout, not the exit code (just test a_tab_verb_new -- --ignored)"]
    #[gpui::test]
    fn a_tab_verb_new_spawns_a_tab_through_the_plus_s_door(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _dir) = shell_over_a_tab_verbs_plugin(cx, "tab-new", "d.tabs.new()");
        run_go(&shell, cx);
        assert!(
            drain_until(cx, &shell, |shell| !shell.tabs.records().is_empty()),
            "the verb spawns a tab"
        );
    }

    /// `duplicate` is the menu row's door: the verb spawns a copy of
    /// its tab after the active one. Ignored as the pin above is.
    #[ignore = "boots a real pane: the class docs/research/pty-test-gate.md diagnoses, a live PTY reader tripping the test scheduler's thread-affinity gate under load, as every pane-booting pin records — read the stdout, not the exit code (just test a_tab_verb_duplicate -- --ignored)"]
    #[gpui::test]
    fn a_tab_verb_duplicate_spawns_a_copy_after_the_active_tab(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _dir) = shell_over_a_tab_verbs_plugin(
            cx,
            "tab-duplicate",
            "d.tabs.select(0); d.tabs.duplicate(0)",
        );
        three_tabs_and_the_mirror(&shell, cx);
        run_go(&shell, cx);
        assert!(
            drain_until(cx, &shell, |shell| shell.tabs.records().len() == 4),
            "the verb spawns the copy"
        );
        assert_eq!(
            tab_ids(&shell, cx),
            vec![TabId(0), TabId(3), TabId(1), TabId(2)],
            "the copy lands after the active tab"
        );
    }

    #[gpui::test]
    fn the_drain_drops_send_text_on_a_dead_tab_and_keeps_serving(cx: &mut gpui::TestAppContext) {
        // The send_text drain's dead-tab half (script-commands spec):
        // a real command dispatch through the real host — the handler
        // send_texts to its ctx tab — over the paneless floor, where
        // every tab is dead. The outbound request rides ahead of the
        // handler's own log line on the same channel, so the line's
        // arrival proves the SendText event was drained through the
        // drop arm; the second dispatch proves the drain survived
        // it. (The write-lands half is the pane-surface walk, SC-w1
        // — the pane-booting gpui class is the parked pty-test-gate.)
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("sendtext");
        std::fs::create_dir_all(dir.0.join("plugins").join("cmd")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("cmd").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.command('ping', 'Ping the pane', function(p)\n\
               d.send_text('ping\\n')\n\
               print('ping ran on tab ' .. tostring(p.tab))\n\
             end)",
        )
        .expect("fixture script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        let dispatch = |tab: u32| {
            cx.update(|cx| {
                shell.update(cx, |shell, _| {
                    shell
                        .lua_host
                        .send(dropterm::core::lua_host::HostCommand::RunCommand {
                            name: "ping".to_owned(),
                            tab,
                        });
                });
            });
        };
        dispatch(42);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let ran = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    !shell.script_commands.is_empty()
                })
            });
            if ran || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            cx.update(|cx| shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.script_commands.clone()
            })),
            vec![dropterm::core::keybinds::CommandRow {
                name: "ping".to_owned(),
                description: "Ping the pane".to_owned(),
            }],
            "the load's registry landed through a drain that also walked the SendText drop"
        );
        // The drain survived the drop: a second dispatch answers, its
        // registry report and handler line draining clean.
        dispatch(43);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let drained = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.lua_host.spawned()
                })
            });
            if drained || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            cx.update(|cx| shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.panes.is_empty() && !shell.script_commands.is_empty()
            })),
            "the drain keeps serving after the dead-tab drops (the paneless floor stays paneless)"
        );
    }

    /// The host wakes in every session, dir or no dir (panel-bands
    /// decision 11): construction spawns nothing, and the first pump's
    /// startup mark is the work item that loads the dir.
    #[gpui::test]
    fn the_pump_s_mark_wakes_the_host_whether_or_not_the_plugins_dir_stood(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        for stood in [false, true] {
            let dir = ScratchDir::new("boot");
            let plugins = dir.0.join("plugins");
            if stood {
                std::fs::create_dir_all(&plugins).expect("plugins dir");
            }
            let shell = shell_over_plugins(plugins, cx);
            assert!(
                !cx.update(|cx| shell.read(cx).lua_host.spawned()),
                "construction arms nothing: the first pump sends the mark"
            );
            cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.pump(cx);
                });
            });
            assert!(
                cx.update(|cx| shell.read(cx).lua_host.spawned()),
                "one pump sends the mark: the first work item wakes the host, dir or no dir"
            );
            // The wake loads the (here empty) dir and reports its
            // registries; drain to quiet, no crash and no spam.
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let quiet = cx.update(|cx| {
                    shell.update(cx, |shell, cx| {
                        shell.drain_lua_host(cx);
                        shell.lua_host.try_event().is_none()
                    })
                });
                if quiet || Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    // --- event-hooks Task EH2: the focus pair off the poll transition ---

    /// A scratch plugins dir holding one probe script (the view tests'
    /// own `PluginsDir` shape).
    struct FocusPluginsDir(std::path::PathBuf);

    impl FocusPluginsDir {
        fn new(tag: &str, script: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = format!(
                "dropterm-eh2-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(path.join("probe")).expect("create scratch plugin dir");
            std::fs::write(path.join("probe").join("plugin.lua"), script)
                .expect("write probe script");
            Self(path)
        }
    }

    impl Drop for FocusPluginsDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The event-hooks EH2 scaffold: a shell whose Lua host stands
    /// over the given plugins dir (a real dir opens the gate and
    /// loads its script; a missing one is the closed-gate norm), one
    /// tab in the list, no panes — the focus pair reads only the tab
    /// id. The windowed context rides home with the shell (updates
    /// need the visual context).
    fn shell_over_lua_plugins(
        cx: &mut gpui::TestAppContext,
        plugins_dir: std::path::PathBuf,
    ) -> (Entity<Shell>, TabId, &mut gpui::VisualTestContext) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let config = DropTermConfig::default();
        let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
        let (signals_tx, signals_rx) = std::sync::mpsc::channel();
        let (_config_tx, config_rx) = std::sync::mpsc::channel();
        let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
        let mut tabs = tab_bar::TabList::default();
        let tab = tabs.spawn(false);
        let shell = cx.update(|_window, cx| {
            let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
            cx.new(|_| {
                Shell::new(
                    Instant::now(),
                    Verdict::LayerShell,
                    SurfaceInputs::from_config(&config),
                    Arc::new(Mutex::new(SurfacePhase::Hidden)),
                    Arc::new(Mutex::new(0u32)),
                    verbs_rx,
                    cli::Action::default(),
                    tabs,
                    HashMap::new(),
                    config.clone(),
                    signals_tx.clone(),
                    signals_rx,
                    (
                        "cosmic-dark".to_string(),
                        true,
                        [None; alacritty_terminal::term::color::COUNT],
                    ),
                    Vec::new(),
                    None,
                    config_rx,
                    modal_focus,
                    None,
                    gpui::Font::default(),
                    settings_focus,
                    SpecsWatch {
                        table: None,
                        tx: specs_tx,
                        rx: specs_rx,
                    },
                    std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                    dropterm::core::lua_host::LuaHost::new(plugins_dir),
                    std::sync::mpsc::channel::<()>().1,
                    &absent_panels_state(),
                )
            })
        });
        (shell, tab, cx)
    }

    /// Drain the shell's Lua log lines until one matches `wanted`
    /// (everything seen, the match included) or five seconds pass —
    /// the same poll-and-sleep the view tests use, through the
    /// windowed context the shell reads need.
    fn shell_lua_lines_until(
        shell: &Entity<Shell>,
        cx: &mut gpui::VisualTestContext,
        wanted: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut lines = Vec::new();
        while Instant::now() < deadline {
            let mut batch = Vec::new();
            cx.update(|_window, cx| {
                let shell = shell.read(cx);
                while let Some(event) = shell.lua_host.try_event() {
                    if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                        batch.push(line);
                    }
                }
            });
            let hit = batch.iter().any(|line| wanted(line));
            lines.extend(batch);
            if hit {
                return lines;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        lines
    }

    #[gpui::test]
    fn focus_transitions_forward_once_per_flip(cx: &mut gpui::TestAppContext) {
        // EH2's pin: the poll's transitions deliver exactly one bus
        // event per real flip — focus-gained with the newly active
        // tab, focus-lost with the one that lost — and steady polling
        // delivers nothing. A first-ever LOST (the seatless rest
        // state's read) is no flip of anything gained and forwards
        // nothing, mirroring the focus-loss wiring's own guard.
        let script = r"
local d = require('dropterm')
d.on('focus-gained', function(p) print('EH focus-gained tab=' .. tostring(p.tab)) end)
d.on('focus-lost', function(p) print('EH focus-lost tab=' .. tostring(p.tab)) end)
";
        let dir = FocusPluginsDir::new("flips", script);
        let (shell, tab, cx) = shell_over_lua_plugins(cx, dir.0.clone());
        let expected_tab = tab.0;
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.note_activation(false); // first-ever LOST: no flip
                shell.note_activation(true); // gained
                shell.note_activation(false); // lost
                shell.note_activation(false); // steady poll: no flip
                shell.note_activation(true); // gained again
                shell.forward_lua_focus_flips(); // the tick's apply point
            });
        });
        let through_lost = shell_lua_lines_until(&shell, cx, |line| {
            line.contains(&format!("EH focus-lost tab={expected_tab}"))
        });
        let after_lost = shell_lua_lines_until(&shell, cx, |line| {
            line.contains(&format!("EH focus-gained tab={expected_tab}"))
        });
        let seq: Vec<String> = through_lost
            .iter()
            .chain(after_lost.iter())
            .filter_map(|line| line.split("EH ").nth(1))
            .map(str::to_owned)
            .collect();
        assert_eq!(
            seq,
            [
                format!("focus-gained tab={expected_tab}"),
                format!("focus-lost tab={expected_tab}"),
                format!("focus-gained tab={expected_tab}"),
            ],
            "one event per real flip, the transitioning tab each way — saw \
             {through_lost:?} {after_lost:?}"
        );
    }

    #[gpui::test]
    fn focus_flips_reach_the_channel_in_every_session(cx: &mut gpui::TestAppContext) {
        // The bus stands in every session (panel-bands decision 11):
        // with no plugins dir at all a focus flip still reaches the
        // channel, and the flip is a work item that wakes the host.
        // The pin was `focus_flips_without_plugins_never_reach_the_
        // channel`, the closed-gate norm, reshaped on purpose.
        let absent =
            std::env::temp_dir().join(format!("dropterm-eh2-absent-{}-never", std::process::id()));
        let (shell, _tab, cx) = shell_over_lua_plugins(cx, absent);
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.note_activation(true);
                shell.note_activation(false);
                shell.forward_lua_focus_flips();
            });
            let spawned = shell.read(cx).lua_host.spawned();
            assert!(
                spawned,
                "a focus flip on the standing bus reaches the channel and wakes the host"
            );
        });
    }
    // --- the advertising rows (plugin-manifest PM3) ---

    fn write_manifest(plugins: &std::path::Path, id: &str, json: &str) {
        std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
        std::fs::write(plugins.join(id).join("plugin.json"), json).expect("write manifest");
    }

    fn write_script(plugins: &std::path::Path, id: &str, text: &str) {
        std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
        std::fs::write(plugins.join(id).join("plugin.lua"), text).expect("write script");
    }

    #[gpui::test]
    fn declared_commands_advertise_at_launch_before_the_host_wakes(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("advertise");
        // A one-command manifest and nothing else: the row stands from
        // boot, and construction wakes nothing. (The pin was
        // `..._without_a_host_thread`; since panel-bands decision 11
        // the host wakes at the first pump in every session, so the
        // row standing before that is the fact.)
        write_manifest(
            &dir.0.join("plugins"),
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go places" } ] }"#,
        );
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(
                    !shell.lua_host.spawned(),
                    "the boot scan never wakes the host"
                );
                assert_eq!(
                    shell.script_commands,
                    vec![dropterm::core::keybinds::CommandRow {
                        name: "go".to_owned(),
                        description: "Go places".to_owned(),
                    }],
                    "the declared row renders from launch"
                );
            });
        });
    }

    #[gpui::test]
    fn a_manifest_style_rule_stands_at_launch_before_the_host_wakes(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("styled-launch");
        // One styles rule and nothing else: the rule stands in the
        // engine from boot, and construction wakes nothing. (The pin
        // was `..._without_a_host_thread`; since panel-bands decision
        // 11 the host wakes at the first pump in every session.)
        write_manifest(
            &dir.0.join("plugins"),
            "tabber",
            r#"{ "styles": [ { "selector": "tab.active",
                "declarations": { "color": "accent", "font-weight": "bold" } } ] }"#,
        );
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(
                    !shell.lua_host.spawned(),
                    "the boot scan never wakes the host"
                );
                // The engine's manifest layer carries the rule: a
                // resolve on the focused tab answers the manifest's
                // declarations (the tab strip's own consume is the
                // tab_bar suite's pin).
                let engine = shell.style_engine.borrow();
                let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                    element: "tab",
                    classes: &["active"],
                    id: None,
                    inline: &[],
                });
                assert_eq!(
                    resolved.color,
                    Some(dropterm::core::slots::SlotColor::Token("accent".to_owned())),
                    "the manifest rule resolves from launch"
                );
                assert_eq!(
                    resolved.weight,
                    Some(dropterm::core::style_engine::FontWeight::Bold)
                );
            });
        });
    }

    #[gpui::test]
    fn an_open_settings_window_picks_up_a_reloaded_rule_by_the_re_theme_pass(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("styled-settings");
        write_manifest(
            &dir.0.join("plugins"),
            "styler",
            r#"{ "styles": [ { "selector": "settings-page.plugins",
                "declarations": { "background": "accent" } } ] }"#,
        );
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                // The seam the page root consumes (SE4): the resolve
                // answers the rule from launch...
                let resolved =
                    shell
                        .style_engine
                        .borrow()
                        .resolve(&dropterm::core::style_engine::StyleNode {
                            element: "settings-page",
                            classes: &["plugins"],
                            id: None,
                            inline: &[],
                        });
                assert_eq!(
                    resolved.background,
                    Some(dropterm::core::slots::SlotColor::Token("accent".to_owned())),
                    "the page rule resolves from launch"
                );
                // ...and the re-theme pass IS a fresh resolve per
                // frame: an edited manifest + the rescan's fresh scan
                // changes the next frame's answer — the window
                // repainting by the standing notify, headless at the
                // seam.
                write_manifest(
                    &dir.0.join("plugins"),
                    "styler",
                    r#"{ "styles": [ { "selector": "settings-page.plugins",
                        "declarations": { "background": "green" } } ] }"#,
                );
                shell.rescan_manifests(cx);
                let resolved =
                    shell
                        .style_engine
                        .borrow()
                        .resolve(&dropterm::core::style_engine::StyleNode {
                            element: "settings-page",
                            classes: &["plugins"],
                            id: None,
                            inline: &[],
                        });
                assert_eq!(
                    resolved.background,
                    Some(dropterm::core::slots::SlotColor::Token("green".to_owned())),
                    "the re-theme pass re-resolves the fresh sheets"
                );
            });
        });
    }

    #[gpui::test]
    fn a_dropped_manifest_drops_its_rules_at_the_next_rescan(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("styled-drop");
        let plugins = dir.0.join("plugins");
        write_manifest(
            &plugins,
            "tabber",
            r#"{ "styles": [ { "selector": "tab.active",
                "declarations": { "color": "accent" } } ] }"#,
        );
        let shell = shell_over_plugins(plugins.clone(), cx);
        // The manifest leaves: the next rescan rebuilds the sheets
        // and the rule is gone.
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let path = plugins.join("tabber").join("plugin.json");
                std::fs::remove_file(&path).expect("drop the manifest");
                shell.rescan_manifests(cx);
                let engine = shell.style_engine.borrow();
                let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                    element: "tab",
                    classes: &["active"],
                    id: None,
                    inline: &[],
                });
                assert_eq!(
                    resolved.color, None,
                    "a dropped manifest drops its rules at the next reload"
                );
            });
        });
    }

    #[gpui::test]
    fn the_declared_and_runtime_merge_is_one_seat_per_slug(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("merge");
        // The both-seats case: the manifest declares "go", an eager
        // script also registers it — the manifest wins the row.
        // The eager activation: the script must load so its runtime
        // registrations land for the merge.
        write_manifest(
            &dir.0.join("plugins"),
            "declared",
            r#"{ "commands": [ { "id": "go", "description": "manifest one" } ],
                "activation": ["on_startup"] }"#,
        );
        write_script(
            &dir.0.join("plugins"),
            "declared",
            "local d = require('dropterm')\n\
             d.command('go', 'runtime one', function() end)\n\
             d.command('other', 'runtime only', function() end)",
        );
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        // The mark seeds the host (the pump's own boot anchor): the
        // eager plugin loads, reports its registrations; the drain
        // merges them with the declared set.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 10 });
            });
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let done = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.script_commands.len() == 2
                })
            });
            if done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            cx.update(|cx| shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.script_commands.clone()
            })),
            vec![
                dropterm::core::keybinds::CommandRow {
                    name: "go".to_owned(),
                    description: "manifest one".to_owned(),
                },
                dropterm::core::keybinds::CommandRow {
                    name: "other".to_owned(),
                    description: "runtime only".to_owned(),
                },
            ],
            "declared rows lead, runtime-only seats follow, the both-seat slug reads the manifest"
        );
    }

    #[gpui::test]
    fn a_manifest_removal_drops_its_rows_on_the_next_rescan(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("removal");
        write_manifest(
            &dir.0.join("plugins"),
            "lazy",
            r#"{ "commands": [ { "id": "go", "description": "Go places" } ] }"#,
        );
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(shell.script_commands.len(), 1);
            });
        });
        // The watcher's wake shape: the dir edit lands, the shell-side
        // rescan re-runs the scan and re-merges.
        std::fs::remove_dir_all(dir.0.join("plugins").join("lazy")).expect("remove the plugin");
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.rescan_manifests(cx);
                assert!(
                    shell.script_commands.is_empty(),
                    "the dropped manifest drops its rows"
                );
            });
        });
    }
    #[gpui::test]
    fn a_settings_push_reaches_the_next_dispatch_ctx(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("carry-save");
        // The eager plugin's command opens a dialog whose title names
        // the ctx carry — the shell-observable half of the SettingsSync
        // path (plugin-manifest PM4).
        std::fs::create_dir_all(dir.0.join("plugins").join("save")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("save").join("plugin.json"),
            r#"{ "commands": [ { "id": "show", "description": "Show" } ],
                "settings": [
                    { "key": "prefix", "type": "string", "label": "P", "default": "" }
                ],
                "activation": ["on_startup"] }"#,
        )
        .expect("write manifest");
        std::fs::write(
            dir.0.join("plugins").join("save").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.command('show', 'Show', function(p)\n\
               d.dialog({ title = 'prefix=' .. tostring(p.settings.prefix),\n\
                          buttons = { { id = 'ok', label = 'OK' } } })\n\
             end)",
        )
        .expect("write script");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        // The boot arm: the push rides the mark's guard. Drive it the
        // way the pump does, then dispatch.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 10 });
            });
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let loaded = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    !shell.script_commands.is_empty()
                })
            });
            if loaded || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // The save path: the shell's values update, the push crosses,
        // the next dispatch's ctx carries them.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.plugin_settings_values.insert(
                    "save".to_owned(),
                    std::collections::BTreeMap::from([(
                        "prefix".to_owned(),
                        serde_json::json!("saved"),
                    )]),
                );
                shell.push_plugin_settings();
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: "show".to_owned(),
                        tab: 1,
                    });
            });
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut title = String::new();
        loop {
            let opened = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    if let Some(dialog) = &shell.pending_dialog {
                        title.clone_from(&dialog.title);
                        true
                    } else {
                        false
                    }
                })
            });
            if opened || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(title, "prefix=saved", "the push reached the ctx");
    }

    // --- the dialog's outcomes through the shell (input-slot, IS2) ---

    /// The slot-event listener fixture: the handler opens a dialog
    /// whose title is the event's sorted key list, kind, element,
    /// `request_id` and value. A script's only road back to the shell
    /// is a host event, and the pending spec is one the test can
    /// read after a drain (the plugin-settings test's own channel).
    const SLOT_ECHO: &str = "local d = require('dropterm')\n\
d.on('slot-event', function(p)\n\
  local keys = {}\n\
  for key in pairs(p) do keys[#keys + 1] = key end\n\
  table.sort(keys)\n\
  d.dialog({ title = table.concat(keys, ' ') .. ' | ' .. p.kind .. ' | ' .. p.element_id .. ' | ' .. (p.request_id or '-') .. ' | ' .. (p.value or '-'),\n\
             buttons = { { id = 'echo', label = 'echo' } } })\n\
end)";

    /// A Shell over a plugins dir holding the slot-event listener,
    /// with the given dialog mounted as a probe window's root: the
    /// shell's own `mount_dialog` built the dialog and its sink, the
    /// real bus carries what the sink emits, and the listener's
    /// dialog comes back as the shell's pending spec.
    fn mount_dialog_in_shell(
        cx: &mut gpui::TestAppContext,
        spec: dropterm::core::slots::DialogSpec,
    ) -> (
        gpui::VisualTestContext,
        Entity<Shell>,
        Entity<crate::dialog_slot::DialogSlot>,
    ) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("dialog-outcome");
        let plugins = dir.0.join("plugins");
        std::fs::create_dir_all(plugins.join("listener")).expect("the plugin dir");
        std::fs::write(plugins.join("listener").join("plugin.lua"), SLOT_ECHO)
            .expect("the fixture writes");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        // The startup mark, as the pump sends it: the interpreter
        // holds its startup window for it before it takes work. The
        // shell is then marked as having sent it, so a pumped test's
        // pump sends no second mark: on a host whose scripts are
        // already scanned, a mark requests an interpreter reload
        // (`lua_host.rs`), which is not what these pins test. The
        // scaffold's startup Toggle comes out for the same reason: it
        // would close a standing dialog on the first pump, while in
        // production the startup action fires once at boot, before
        // any dialog exists.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.pending_startup = None;
                shell.startup_marked = true;
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
            });
        });
        let window = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_dialog(spec, window, cx));
                    shell
                        .read(cx)
                        .dialog
                        .clone()
                        .expect("the dialog took the seat")
                },
            )
            .expect("the window opens")
        });
        let dialog = cx.update(|cx| window.root(cx).expect("the dialog is its window's root"));
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        // The harness binds the dialog's own Escape chord, as the
        // shell's boot does.
        cx.update(|_window, cx| {
            cx.bind_keys([gpui::KeyBinding::new(
                "escape",
                DismissDialog,
                Some("dialog"),
            )]);
        });
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        (cx, shell, dialog)
    }

    /// Drain the shell's host the way the pump does until the
    /// listener's echo dialog lands as the shell's pending spec, or
    /// the deadline passes (the lua-host tests' own wait-for-the-reply
    /// rule: no silence heuristic). The shell's boot asks are round
    /// trips only the drain answers, so a test that never drains
    /// parks the interpreter behind them.
    fn echoed_dialog_title(
        cx: &mut gpui::VisualTestContext,
        shell: &Entity<Shell>,
    ) -> Option<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let pending = cx.update(|_window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.pending_dialog.as_ref().map(|spec| spec.title.clone())
                })
            });
            if pending.is_some() || Instant::now() >= deadline {
                return pending;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// An input dialog spec carrying a `request_id`.
    fn input_dialog_spec() -> dropterm::core::slots::DialogSpec {
        dropterm::core::slots::DialogSpec {
            title: "New branch".to_owned(),
            body: Vec::new(),
            request_id: Some("new-branch".to_owned()),
            kind: dropterm::core::slots::DialogKind::Input {
                placeholder: None,
                value: None,
            },
        }
    }

    #[gpui::test]
    fn a_submit_reaches_the_bus_as_input_submit_with_its_value_and_request_id(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        cx.simulate_input("feature/x");
        cx.simulate_keystrokes("enter");
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some("element_id kind request_id slot surface value | input:submit |  | new-branch | feature/x".to_owned()),
            "one Enter is one input:submit, six keys, the typed text and the request_id"
        );
        cx.update(|_window, cx| {
            assert!(
                shell.read(cx).dialog.is_none(),
                "the outcome closed the seat"
            );
        });
    }

    #[gpui::test]
    fn an_escape_reaches_the_bus_as_input_dismiss_and_nothing_else(cx: &mut gpui::TestAppContext) {
        let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        cx.simulate_input("draft");
        cx.simulate_keystrokes("escape");
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some(
                "element_id kind request_id slot surface | input:dismiss |  | new-branch | -"
                    .to_owned()
            ),
            "Escape is one input:dismiss, five keys, and no value"
        );
    }

    #[gpui::test]
    fn a_button_dialog_through_the_shell_keeps_its_four_keys(cx: &mut gpui::TestAppContext) {
        use dropterm::core::slots::{DialogButton, DialogKind};
        // The shipped payload, byte for byte, through the one sink:
        // no request_id given, so neither additive key rides.
        let spec = dropterm::core::slots::DialogSpec {
            title: "Ping".to_owned(),
            body: Vec::new(),
            request_id: None,
            kind: DialogKind::Buttons(vec![DialogButton {
                id: "ok".to_owned(),
                label: "OK".to_owned(),
                class: None,
                style: Vec::new(),
            }]),
        };
        let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, spec);
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some("element_id kind slot surface | press | ok | - | -".to_owned()),
            "the button dialog's press carries exactly four keys"
        );
    }
    /// A pick dialog spec carrying a `request_id`, the spec's example.
    fn pick_dialog_spec() -> dropterm::core::slots::DialogSpec {
        use dropterm::core::slots::{DialogItem, DialogKind};
        dropterm::core::slots::DialogSpec {
            title: "Deploy where?".to_owned(),
            body: Vec::new(),
            request_id: Some("pick-target".to_owned()),
            kind: DialogKind::Pick {
                items: vec![
                    DialogItem {
                        id: "staging".to_owned(),
                        label: "Staging".to_owned(),
                        class: None,
                        style: Vec::new(),
                    },
                    DialogItem {
                        id: "prod".to_owned(),
                        label: "Production".to_owned(),
                        class: Some("danger".to_owned()),
                        style: Vec::new(),
                    },
                ],
            },
        }
    }

    #[gpui::test]
    fn a_select_reaches_the_bus_as_pick_select_with_its_id_and_request_id(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
        cx.simulate_keystrokes("down enter");
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some(
                "element_id kind request_id slot surface | pick:select | prod | pick-target | -"
                    .to_owned()
            ),
            "Down and Enter are one pick:select, five keys, the row's id and the request_id"
        );
        repair_slot_after_close(&mut cx, &shell, &dialog, "a pick");
    }

    #[gpui::test]
    fn an_escape_on_a_pick_dialog_reaches_the_bus_as_pick_dismiss(cx: &mut gpui::TestAppContext) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
        cx.simulate_keystrokes("escape");
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some(
                "element_id kind request_id slot surface | pick:dismiss |  | pick-target | -"
                    .to_owned()
            ),
            "Escape on a pick is one pick:dismiss, five keys, and no value"
        );
        repair_slot_after_close(&mut cx, &shell, &dialog, "a pick's Escape");
    }

    // --- the keyboard's return (input-slot, IS2) ---

    /// The slot a close seeds, read after the close: the repair slot
    /// must hold exactly the handles the dialog could hold, and the
    /// live capture must be empty.
    fn repair_slot_after_close(
        cx: &mut gpui::VisualTestContext,
        shell: &Entity<Shell>,
        dialog: &Entity<crate::dialog_slot::DialogSlot>,
        path: &str,
    ) {
        let holds = cx.update(|_window, cx| dialog.read(cx).keyboard_holds());
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            assert!(
                shell.dialog.is_none(),
                "{path}: the close must leave the seat empty"
            );
            assert!(
                shell.dialog_focus.is_empty(),
                "{path}: the live capture must be spent"
            );
            assert_eq!(
                shell.dialog_focus_repair, holds,
                "{path}: the repair slot must hold every handle the dialog could hold"
            );
        });
    }

    #[gpui::test]
    fn mounting_an_input_dialog_captures_the_field_and_the_container(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        let (captured, holds) = cx.update(|_window, cx| {
            (
                shell.read(cx).dialog_focus.clone(),
                dialog.read(cx).keyboard_holds(),
            )
        });
        assert_eq!(holds.len(), 2, "the input kind holds two handles");
        assert_eq!(
            captured, holds,
            "the shell captures every handle at open, so the repair can start from the field"
        );
    }

    #[gpui::test]
    fn mounting_a_button_dialog_captures_the_container_alone(cx: &mut gpui::TestAppContext) {
        use dropterm::core::slots::{DialogButton, DialogKind};
        let spec = dropterm::core::slots::DialogSpec {
            title: "Ping".to_owned(),
            body: Vec::new(),
            request_id: None,
            kind: DialogKind::Buttons(vec![DialogButton {
                id: "ok".to_owned(),
                label: "OK".to_owned(),
                class: None,
                style: Vec::new(),
            }]),
        };
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, spec);
        let (captured, holds) = cx.update(|_window, cx| {
            (
                shell.read(cx).dialog_focus.clone(),
                dialog.read(cx).keyboard_holds(),
            )
        });
        assert_eq!(
            holds.len(),
            1,
            "the button kind holds one handle, as shipped"
        );
        assert_eq!(captured, holds);
    }

    #[gpui::test]
    fn the_enter_close_seeds_the_repair_with_the_field_and_the_container(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        cx.simulate_input("feature/x");
        cx.simulate_keystrokes("enter");
        repair_slot_after_close(&mut cx, &shell, &dialog, "Enter");
    }

    #[gpui::test]
    fn the_escape_close_seeds_the_repair_with_the_field_and_the_container(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        cx.simulate_keystrokes("escape");
        repair_slot_after_close(&mut cx, &shell, &dialog, "Escape");
    }

    #[gpui::test]
    fn the_scrim_close_seeds_the_repair_with_the_field_and_the_container(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        // Bare scrim: below the top-centered panel (48px down, the
        // 1000px window's left edge).
        cx.simulate_click(gpui::point(px(20.), px(700.)), gpui::Modifiers::default());
        repair_slot_after_close(&mut cx, &shell, &dialog, "the scrim's press");
    }

    #[gpui::test]
    fn the_focus_escape_close_seeds_the_repair_with_the_field_and_the_container(
        cx: &mut gpui::TestAppContext,
    ) {
        // The fourth close is the pump's: the dialog's own render
        // latches the escape, and the pump closes the seat.
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        focus_escape_through_the_pump(&mut cx, &shell, &dialog);
        repair_slot_after_close(&mut cx, &shell, &dialog, "the focus escape");
    }

    #[gpui::test]
    fn the_repair_hands_the_keyboard_to_the_pane_from_whichever_handle_holds_it(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        // The pane's own handle, and a dialog's two.
        let pane = cx.update(|_window, cx| cx.focus_handle());
        let field = cx.update(|_window, cx| cx.focus_handle());
        let container = cx.update(|_window, cx| cx.focus_handle());
        for departed in [&field, &container] {
            cx.update(|window, cx| departed.focus(window, cx));
            let mut repair = vec![field.clone(), container.clone()];
            cx.update(|window, cx| {
                Shell::repair_modal_focus_many(&mut repair, Some(&pane), window, cx);
                assert!(
                    pane.is_focused(window),
                    "the keyboard on {:?} returns to the pane",
                    std::ptr::from_ref(departed)
                );
                assert!(
                    repair.is_empty(),
                    "nothing holds either handle any more, so both drop"
                );
            });
        }
        // A departed handle nothing holds needs no repair: the
        // keyboard stays where it is.
        let elsewhere = cx.update(|_window, cx| cx.focus_handle());
        cx.update(|window, cx| {
            elsewhere.focus(window, cx);
            let mut repair = vec![field.clone(), container.clone()];
            Shell::repair_modal_focus_many(&mut repair, Some(&pane), window, cx);
            assert!(
                elsewhere.is_focused(window),
                "a handle nothing holds steals nothing"
            );
            assert!(repair.is_empty());
        });
    }

    #[gpui::test]
    fn with_no_pane_a_still_held_departed_handle_keeps_waiting(cx: &mut gpui::TestAppContext) {
        // The repair's watching rule, for a shell with no active
        // pane: a departed handle that still holds the keyboard stays
        // in the slot until something else takes the keyboard.
        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let field = cx.update(|_window, cx| cx.focus_handle());
        let container = cx.update(|_window, cx| cx.focus_handle());
        cx.update(|window, cx| {
            field.focus(window, cx);
            let mut repair = vec![field.clone(), container.clone()];
            Shell::repair_modal_focus_many(&mut repair, None, window, cx);
            assert_eq!(
                repair,
                vec![field.clone()],
                "the unheld container drops; the held field keeps waiting"
            );
        });
    }

    /// A paneless Shell as a window's root under the Kit Root, the
    /// production wrap, with the given dialog mounted: the shell's
    /// own render composes it.
    fn mount_shell_rooted(
        cx: &mut gpui::TestAppContext,
        spec: dropterm::core::slots::DialogSpec,
    ) -> (gpui::VisualTestContext, Entity<Shell>) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("dialog-frame");
        let plugins = dir.0.join("plugins");
        std::fs::create_dir_all(&plugins).expect("the plugins dir");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
            });
        });
        let window = cx.update(|cx| {
            cx.bind_keys([gpui::KeyBinding::new(
                "escape",
                DismissDialog,
                Some("dialog"),
            )]);
            crate::dialog_slot::bind_dialog_keys(cx);
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_dialog(spec, window, cx));
                    cx.new(|cx| gpui_component::Root::new(shell.clone(), window, cx))
                },
            )
            .expect("the window opens")
        });
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        (cx, shell)
    }

    #[gpui::test]
    fn a_shell_frame_walks_a_closed_dialogs_handles_through_the_repair(
        cx: &mut gpui::TestAppContext,
    ) {
        // The render's own glue: the dialog's repair slot reaches the
        // repair on the next frame. With no pane to receive the
        // keyboard, the watching rule shows: the handle still holding
        // it keeps waiting, the other drops, and the first one drops
        // once the keyboard moves on.
        let (mut cx, shell) = mount_shell_rooted(cx, input_dialog_spec());
        let (field, container) = cx.update(|_window, cx| {
            let dialog = shell
                .read(cx)
                .dialog
                .clone()
                .expect("the dialog is mounted");
            let mut holds = dialog.read(cx).keyboard_holds().into_iter();
            (
                holds.next().expect("the field"),
                holds.next().expect("the container"),
            )
        });
        cx.simulate_input("feature/x");
        cx.simulate_keystrokes("enter");
        // The shell's frame after the close sends both handles through
        // the repair.
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let (slot, field_holds) = cx.update(|window, cx| {
            (
                shell.read(cx).dialog_focus_repair.clone(),
                field.is_focused(window),
            )
        });
        assert!(field_holds, "the keyboard is still on the departed field");
        assert_eq!(
            slot,
            vec![field.clone()],
            "the frame sent both handles through the repair: the unheld container dropped, the held field keeps waiting with no pane to take it"
        );
        let onwards = cx.update(|_window, cx| cx.focus_handle());
        assert!(
            !slot.contains(&container),
            "a handle nothing holds drops on the first frame"
        );
        cx.update(|window, cx| {
            onwards.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        cx.update(|_window, cx| {
            assert!(
                shell.read(cx).dialog_focus_repair.is_empty(),
                "the keyboard moved on, so the last departed handle dropped"
            );
        });
    }

    /// Drive a focus escape to its end on a mounted dialog: the
    /// keyboard leaves for a foreign handle, the dialog's own frame
    /// latches it, and the pump acts on the latch. The pump's window
    /// intents are not applied: the escape arm runs inside the pump,
    /// and applying them opens a real window whose render would take
    /// the echo this harness reads.
    fn focus_escape_through_the_pump(
        cx: &mut gpui::VisualTestContext,
        shell: &Entity<Shell>,
        dialog: &Entity<crate::dialog_slot::DialogSlot>,
    ) {
        let outside = cx.update(|_window, cx| cx.focus_handle());
        cx.update(|window, cx| {
            outside.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        assert!(
            cx.update(|_window, cx| dialog.read(cx).focus_escaped()),
            "the keyboard leaving the dialog's handles latches the escape"
        );
        let _ = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    }

    #[gpui::test]
    fn a_focus_escape_on_an_input_dialog_reaches_the_bus_as_input_dismiss(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
        focus_escape_through_the_pump(&mut cx, &shell, &dialog);
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some(
                "element_id kind request_id slot surface | input:dismiss |  | new-branch | -"
                    .to_owned()
            ),
            "a focus escape on an input dialog is one input:dismiss"
        );
    }

    #[gpui::test]
    fn a_focus_escape_on_a_pick_dialog_reaches_the_bus_as_pick_dismiss(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
        focus_escape_through_the_pump(&mut cx, &shell, &dialog);
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some(
                "element_id kind request_id slot surface | pick:dismiss |  | pick-target | -"
                    .to_owned()
            ),
            "a focus escape on a pick dialog is one pick:dismiss"
        );
    }

    #[gpui::test]
    fn a_focus_escape_on_a_button_dialog_reaches_the_bus_as_dismiss(cx: &mut gpui::TestAppContext) {
        use dropterm::core::slots::{DialogButton, DialogKind};
        // The shipped page's promise for the button dialog: "Escape,
        // the scrim's press, and a focus escape each emit `dismiss`".
        let spec = dropterm::core::slots::DialogSpec {
            title: "Ping".to_owned(),
            body: Vec::new(),
            request_id: None,
            kind: DialogKind::Buttons(vec![DialogButton {
                id: "ok".to_owned(),
                label: "OK".to_owned(),
                class: None,
                style: Vec::new(),
            }]),
        };
        let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, spec);
        focus_escape_through_the_pump(&mut cx, &shell, &dialog);
        assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some("element_id kind slot surface | dismiss |  | - | -".to_owned()),
            "a focus escape on a button dialog is one dismiss"
        );
    }

    // --- the Plugins page's write path (plugin-manifest PM5) ---

    #[gpui::test]
    fn a_valid_plugin_setting_write_persists_and_pushes(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("pm-write");
        std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("p").join("plugin.json"),
            r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
        )
        .expect("write manifest");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.plugin_setting_write("p", "enabled", serde_json::json!(true), cx);
                assert!(shell.plugin_setting_error("p", "enabled").is_none());
                assert_eq!(
                    shell.plugin_settings_values["p"]["enabled"],
                    serde_json::json!(true)
                );
            });
        });
        // The store file holds the write, atomically.
        let path = dir.0.join("plugins-settings.json");
        let (values, _) = dropterm::core::plugins_manifest::read_store(&path);
        assert_eq!(values["p"]["enabled"], serde_json::json!(true));
    }

    #[gpui::test]
    fn a_wrong_typed_plugin_setting_write_keeps_the_prior_value_with_an_error(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("pm-wrong");
        std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("p").join("plugin.json"),
            r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
        )
        .expect("write manifest");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                // The prior value lands first.
                shell.plugin_setting_write("p", "enabled", serde_json::json!(true), cx);
                // The wrong-typed write: the error sets, the prior stands.
                shell.plugin_setting_write("p", "enabled", serde_json::json!("yes"), cx);
                let error = shell
                    .plugin_setting_error("p", "enabled")
                    .expect("the inline error")
                    .clone();
                assert!(error.contains("boolean"), "{error}");
                assert_eq!(
                    shell.plugin_settings_values["p"]["enabled"],
                    serde_json::json!(true),
                    "the prior value stands"
                );
            });
        });
        let (values, _) =
            dropterm::core::plugins_manifest::read_store(&dir.0.join("plugins-settings.json"));
        assert_eq!(values["p"]["enabled"], serde_json::json!(true));
    }

    #[gpui::test]
    fn an_unknown_plugin_setting_row_writes_nothing(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("pm-unknown");
        std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
        std::fs::write(
            dir.0.join("plugins").join("p").join("plugin.json"),
            r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
        )
        .expect("write manifest");
        let shell = shell_over_plugins(dir.0.join("plugins"), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.plugin_setting_write("p", "ghost", serde_json::json!(true), cx);
                assert!(
                    shell
                        .plugin_setting_error("p", "ghost")
                        .is_some_and(|e| e.contains("no declared row"))
                );
                assert!(shell.plugin_settings_values.is_empty());
            });
        });
        assert!(
            !dir.0.join("plugins-settings.json").exists(),
            "no store file without an accepted write"
        );
    }

    // --- the one-time ask about the GNOME Shell extension (gnome-extension Task 8) ---

    use dropterm::core::shell_extension::Seen;

    /// The held-look gate's ends: the signal the look fires once run,
    /// and the facts the test answers it with.
    type HeldLookEnds = (
        std::sync::mpsc::Sender<()>,
        std::sync::mpsc::Receiver<(Seen, Option<bool>)>,
    );

    /// A shell whose two calls for the page are doubles, and whose
    /// settings writes land in a directory of the test's own: the look
    /// answers `seen`, and the switch-on records its uuids.
    struct AskRig {
        shell: Entity<Shell>,
        store: ScratchDir,
        switched_on: Arc<Mutex<Vec<String>>>,
        /// The held-look gate's look-side ends, moved into `held` by
        /// [`AskRig::hold_the_next_look`]: the shell's next look then
        /// signals and waits for the facts the test chooses.
        held_ends: Mutex<Option<HeldLookEnds>>,
        /// Fires, once, when the shell ran a held look.
        look_started: std::sync::mpsc::Receiver<()>,
        /// Releases a held look with the facts it answers.
        answer_the_held: std::sync::mpsc::Sender<(Seen, Option<bool>)>,
        /// The gate the seam consults, `None` while no hold is armed.
        held: Arc<Mutex<Option<HeldLookEnds>>>,
    }

    impl AskRig {
        /// What the store says about the key: `None` while nothing was
        /// written to it.
        fn asked_in_the_store(&self) -> Option<bool> {
            let path = self
                .store
                .0
                .join(dropterm::core::config::store::SETTINGS_FILE);
            dropterm::core::config::store::load::<DropTermConfig>(&path)
                .map(|config| config.gnome_extension_asked)
        }

        /// Releases a held look with the facts it answers.
        fn release_the_held_look(&self, facts: (Seen, Option<bool>)) {
            self.answer_the_held
                .send(facts)
                .expect("the held look waits");
        }

        /// Arms the gate: the shell's next look is held mid-flight —
        /// it fires [`Self::started_look`] and then waits for
        /// [`Self::release_the_held_look`].
        fn hold_the_next_look(&self) {
            let ends = self
                .held_ends
                .lock()
                .expect("held-ends lock")
                .take()
                .expect("the hold is armed once");
            *self.held.lock().expect("held-look lock") = Some(ends);
        }

        /// Fires, bounded, once the shell ran the held look: an error
        /// here is a look the open never started.
        fn started_look(&self, bounded: Duration) -> Result<(), std::sync::mpsc::RecvTimeoutError> {
            self.look_started.recv_timeout(bounded)
        }

        /// The uuids the switch-on was asked for.
        fn switched_on(&self) -> Vec<String> {
            self.switched_on.lock().expect("switched-on lock").clone()
        }

        /// What one tick of the pump queues about the extension: the
        /// page's offer (the old ask is gone).
        fn queued_extension_action(&self, cx: &mut gpui::VisualTestContext) -> Option<Action> {
            let pumped = cx.update(|_window, cx| self.shell.update(cx, Shell::pump));
            pumped
                .actions
                .into_iter()
                .find(|action| matches!(action, Action::OfferExtensionPage))
        }

        /// Whether one tick of the pump queues the page's offer.
        fn queues_the_offer(&self, cx: &mut gpui::VisualTestContext) -> bool {
            self.queued_extension_action(cx).is_some()
        }

        /// The next consultation, as the boot and the replay open see
        /// it: `Some` while the purpose still needs the Shell.
        fn next_look(
            &self,
            cx: &mut gpui::VisualTestContext,
            purpose: LookPurpose,
        ) -> Option<impl FnOnce() + Send + use<>> {
            cx.update(|_window, cx| {
                self.shell
                    .update(cx, |shell, _| shell.shell_extension_look_to_run(purpose))
            })
        }
    }

    fn ask_rig(
        cx: &mut gpui::TestAppContext,
        mode: Verdict,
        asked: bool,
        summon_settled: bool,
        seen: Seen,
        version_matches: Option<bool>,
    ) -> (AskRig, &mut gpui::VisualTestContext) {
        let config = DropTermConfig {
            session_persistence_enabled: false,
            gnome_extension_asked: asked,
            onboarding_dismissed: summon_settled,
            ..DropTermConfig::default()
        };
        let ((shell, _verbs, _tray, _phase), cx) = shell_with_verb_wire_in_mode(cx, config, mode);
        let store = ScratchDir::new("extension-ask");
        let switched_on = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&switched_on);
        let store_dir = store.0.clone();
        let (started_tx, look_started) = std::sync::mpsc::channel();
        let (answer_the_held, answer_rx) = std::sync::mpsc::channel::<(Seen, Option<bool>)>();
        let held: Arc<Mutex<Option<HeldLookEnds>>> = Arc::new(Mutex::new(None));
        let held_for_seam = Arc::clone(&held);
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.settings_dir = Some(store_dir);
                shell.extension_page = ShellExtensionSeams {
                    look: Arc::new(move || {
                        // The held-look gate: when a test armed it, the
                        // look signals and waits for the facts the test
                        // chose, so the look's own thread is pinned,
                        // not raced.
                        if let Some((started, answer)) =
                            held_for_seam.lock().expect("held-look lock").take()
                        {
                            let _ = started.send(());
                            let facts = answer.recv().expect("the test answers the held look");
                            return facts;
                        }
                        (seen, version_matches)
                    }),
                    switch_on: Arc::new(move |uuid| {
                        recording
                            .lock()
                            .expect("switched-on lock")
                            .push(uuid.to_string());
                    }),
                };
            });
            register_settings_close_watcher(cx, &shell);
        });
        (
            AskRig {
                shell,
                store,
                switched_on,
                held_ends: Mutex::new(Some((started_tx, answer_rx))),
                look_started,
                answer_the_held,
                held,
            },
            cx,
        )
    }

    /// A shell whose settings writes land in a directory of the test's
    /// own, with the close watcher registered: the wizard's write-path
    /// pin and the Setup card's own scaffold (the ask rig's shape; the
    /// close watcher the settings tests register themselves).
    struct WizardRig {
        shell: Entity<Shell>,
        store: ScratchDir,
    }

    impl WizardRig {
        /// What the store says about the wizard's flag: `None` while
        /// nothing was written to it.
        fn dismissed_in_the_store(&self) -> Option<bool> {
            let path = self
                .store
                .0
                .join(dropterm::core::config::store::SETTINGS_FILE);
            dropterm::core::config::store::load::<DropTermConfig>(&path)
                .map(|config| config.onboarding_dismissed)
        }
    }

    fn wizard_rig(
        cx: &mut gpui::TestAppContext,
        config: DropTermConfig,
    ) -> (WizardRig, &mut gpui::VisualTestContext) {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, config, Verdict::PlainWindow);
        let store = ScratchDir::new("wizard");
        cx.update(|_, cx| {
            shell.update(cx, |shell, _| {
                shell.settings_dir = Some(store.0.clone());
            });
            register_settings_close_watcher(cx, &shell);
        });
        (WizardRig { shell, store }, cx)
    }

    #[gpui::test]
    fn a_first_run_onboarding_skip_persists_the_flag_through_the_shell(
        cx: &mut gpui::TestAppContext,
    ) {
        // The end-to-end pin task 3 deferred (PW2): a real shell, a
        // real wizard, Skip, and the flag in a store of the test's
        // own. The production report maps the press's write through
        // `Shell::write_settings` into `settings_dir`.
        let (rig, cx) = wizard_rig(cx, DropTermConfig::default());
        let handle = cx.update(|_, cx| {
            crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
                .expect("the wizard opens over the shell")
                .0
                .into()
        });
        let mut wizard = gpui::VisualTestContext::from_window(handle, cx);
        let forward = wizard
            .debug_bounds("onboarding-forward")
            .expect("Skip rendered");
        wizard.simulate_click(forward.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            rig.dismissed_in_the_store(),
            Some(true),
            "Skip's write landed in the store"
        );
    }

    #[gpui::test]
    fn the_advanced_page_offers_run_setup_again_on_no_other_page(cx: &mut gpui::TestAppContext) {
        let (rig, cx) = wizard_rig(cx, DropTermConfig::default());
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &rig.shell,
                dropterm::core::settings::SettingsPage::Advanced,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| rig.shell.read(cx).settings_window);
        let mut settings = gpui::VisualTestContext::from_window(handle.expect("the window"), cx);
        assert!(
            settings.debug_bounds("settings-run-setup-again").is_some(),
            "the Advanced page carries the Run setup again button"
        );
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &rig.shell,
                dropterm::core::settings::SettingsPage::Appearance,
                cx,
            );
        });
        cx.run_until_parked();
        assert!(
            settings.debug_bounds("settings-run-setup-again").is_none(),
            "no other page carries the card"
        );
    }

    #[gpui::test]
    fn run_setup_again_opens_the_wizard_with_back_next_and_close_over_a_settled_page(
        cx: &mut gpui::TestAppContext,
    ) {
        // R11 over a settled summon page: every askable page, settled
        // or not, with Back, Next, and Close — Back absent on the
        // first page, and the summon page's answer button standing.
        let config = DropTermConfig {
            onboarding_dismissed: true,
            ..DropTermConfig::default()
        };
        let (rig, cx) = wizard_rig(cx, config);
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &rig.shell,
                dropterm::core::settings::SettingsPage::Advanced,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| rig.shell.read(cx).settings_window);
        let mut settings = gpui::VisualTestContext::from_window(handle.expect("the window"), cx);
        let before = cx.update(|_, cx| cx.windows().len());
        let button = settings
            .debug_bounds("settings-run-setup-again")
            .expect("the Run setup again button rendered");
        settings.simulate_click(button.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        let wizard_handle = cx.update(|_, cx| {
            assert_eq!(
                cx.windows().len(),
                before + 1,
                "the click opened one more window"
            );
            cx.windows()
                .iter()
                .find_map(gpui::AnyWindowHandle::downcast::<crate::onboarding::WizardView>)
                .expect("the new window is the wizard")
        });
        let mut wizard = gpui::VisualTestContext::from_window(wizard_handle.into(), cx);
        assert!(
            wizard.debug_bounds("onboarding-close").is_some(),
            "Close renders in replay"
        );
        assert!(
            wizard.debug_bounds("onboarding-forward").is_some(),
            "Next renders over the settled page"
        );
        assert!(
            wizard.debug_bounds("onboarding-back").is_none(),
            "no Back on the first page"
        );
        assert!(
            wizard.debug_bounds("onboarding-set-key").is_some(),
            "the summon page shows while the flag is true"
        );
    }

    /// The boot's consultation under cheap facts that settle it: no
    /// look for a thread to run, no window action, nothing written.
    fn assert_boot_settled_without_a_look(
        cx: &mut gpui::TestAppContext,
        mode: Verdict,
        asked: bool,
    ) {
        let (rig, cx) = ask_rig(cx, mode, asked, false, Seen::State(2), Some(true));
        assert!(
            rig.next_look(cx, LookPurpose::Boot).is_none(),
            "the cheap facts settle the boot"
        );

        cx.update(|_window, cx| start_shell_extension_look(cx, &rig.shell, LookPurpose::Boot));

        assert!(!rig.queues_the_offer(cx), "no offer is queued");
        assert_eq!(rig.asked_in_the_store(), None, "nothing is written");
    }

    #[gpui::test]
    fn extension_ask_an_x11_boot_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
        assert_boot_settled_without_a_look(cx, Verdict::X11Window, false);
    }

    #[gpui::test]
    fn extension_ask_a_layer_shell_boot_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
        assert_boot_settled_without_a_look(cx, Verdict::LayerShell, false);
    }

    #[gpui::test]
    fn extension_ask_an_asked_key_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
        assert_boot_settled_without_a_look(cx, Verdict::PlainWindow, true);
    }

    #[gpui::test]
    fn extension_page_an_unanswered_summon_page_still_looks_at_the_shell(
        cx: &mut gpui::TestAppContext,
    ) {
        // The guide gate is gone (onboarding-extension R3): the summon
        // page's flag no longer decides whether the Shell is asked.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        assert!(
            rig.next_look(cx, LookPurpose::Boot).is_some(),
            "an unanswered summon page still consults the Shell"
        );
    }

    #[gpui::test]
    fn extension_page_no_boot_opens_a_standalone_ask(cx: &mut gpui::TestAppContext) {
        // R1: the wizard is the only surface that asks. The boot's
        // offer, with no wizard standing, is the page's offer — the
        // action opens the wizard on it, never a second window of its
        // own.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let before = cx.update(|_window, cx| cx.windows().len());
        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot needs the Shell's answer")();

        let action = rig
            .queued_extension_action(cx)
            .expect("the boot queues the page's offer");
        assert!(
            matches!(action, Action::OfferExtensionPage),
            "the boot offers the page, never the old ask"
        );

        cx.update(|_window, cx| apply_action(cx, &rig.shell, action));
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_window, cx| cx.windows().len()),
            before + 1,
            "the offer opens one window, the wizard's"
        );
        assert_eq!(rig.asked_in_the_store(), None, "the offer writes nothing");
        assert_eq!(rig.switched_on(), Vec::<String>::new());
    }

    #[gpui::test]
    fn extension_ask_a_shell_that_did_not_answer_skips_the_ask(cx: &mut gpui::TestAppContext) {
        let (rig, cx) = ask_rig(cx, Verdict::PlainWindow, false, false, Seen::Absent, None);
        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot asks the Shell")();

        assert!(!rig.queues_the_offer(cx), "no Shell, no offer");
        assert_eq!(rig.asked_in_the_store(), None, "and nothing is set");
    }

    #[gpui::test]
    fn extension_ask_an_unscanned_extension_skips_the_offer(cx: &mut gpui::TestAppContext) {
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::Unscanned,
            None,
        );
        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot asks the Shell")();

        assert!(
            !rig.queues_the_offer(cx),
            "an unscanned extension offers no page"
        );
        assert_eq!(rig.asked_in_the_store(), None, "and nothing is set");
    }

    #[gpui::test]
    fn extension_ask_an_active_extension_retires_the_key_without_asking(
        cx: &mut gpui::TestAppContext,
    ) {
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(1),
            Some(true),
        );
        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot asks the Shell")();

        assert!(
            !rig.queues_the_offer(cx),
            "an extension that is on is not offered the page"
        );
        assert_eq!(rig.asked_in_the_store(), Some(true), "but the key is set");
    }

    #[gpui::test]
    fn extension_page_the_action_opens_the_wizard_at_app_level(cx: &mut gpui::TestAppContext) {
        // The boot's open arm (R6): the summon page settled on an
        // earlier run, so the extension page is the landing. The flow
        // is the production one — the look runs, the drain records the
        // Shell's word and queues the action, the tick applies it.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            true,
            Seen::State(2),
            Some(true),
        );
        let before = cx.update(|_window, cx| cx.windows().len());
        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot needs the Shell's answer")();
        let action = rig
            .queued_extension_action(cx)
            .expect("the boot queues the page's offer");

        cx.update(|_window, cx| apply_action(cx, &rig.shell, action));
        cx.run_until_parked();

        assert_eq!(
            cx.update(|_window, cx| cx.windows().len()),
            before + 1,
            "the action opens one window, the wizard's"
        );
        let wizard_handle = cx
            .update(|_, cx| {
                cx.windows()
                    .iter()
                    .find_map(gpui::AnyWindowHandle::downcast::<crate::onboarding::WizardView>)
            })
            .expect("the opened window is the wizard");
        let mut wizard = gpui::VisualTestContext::from_window(wizard_handle.into(), cx);
        assert!(
            wizard
                .debug_bounds("onboarding-extension-turn-on")
                .is_some(),
            "the wizard opened on the extension page"
        );
    }

    #[gpui::test]
    fn extension_page_run_setup_again_starts_a_look_and_its_offer_joins_the_wizard(
        cx: &mut gpui::TestAppContext,
    ) {
        // R7: the replay open starts a look of its own. The pin holds
        // that look mid-flight and reads its purpose off the answer it
        // lands, so the auto-start itself is pinned — not a look the
        // test armed by hand. The flag is set here and the Shell says
        // off (PE1), and the offer joins the standing wizard under the
        // cursor rule (behind the summon page, where the cursor
        // stands).
        const LOOK_TEST_TIMEOUT: Duration = Duration::from_secs(30);
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            true,
            false,
            Seen::State(2),
            Some(true),
        );
        rig.hold_the_next_look();
        let (wizard, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::Replay,
                )
            })
            .expect("the wizard opens over the shell");
        let mut wizard = gpui::VisualTestContext::from_window(wizard.into(), cx);

        rig.started_look(LOOK_TEST_TIMEOUT)
            .expect("the replay open started a look");
        rig.release_the_held_look((Seen::State(2), Some(true)));
        // The decision lands on the shell's own channel; reading it
        // here, bounded, is deterministic where pumping would race the
        // look's thread. The drain's (replay, wizard standing) →
        // offer mapping pumps for real in the sibling pin
        // (`…_run_setup_again_shows_the_page_after_a_skip`).
        let (purpose, _decision) = cx.update(|_, cx| {
            rig.shell.update(cx, |shell, _| {
                shell
                    .extension_page_decisions
                    .recv_timeout(LOOK_TEST_TIMEOUT)
                    .expect("the held look's answer landed")
            })
        });
        assert_eq!(purpose, LookPurpose::Replay);

        cx.update(|_window, cx| apply_action(cx, &rig.shell, Action::OfferExtensionPage));
        cx.run_until_parked();

        // The page joined behind the cursor; Skip brings the wizard to
        // it.
        let bounds = wizard
            .debug_bounds("onboarding-forward")
            .expect("Next rendered");
        wizard.simulate_click(bounds.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            wizard
                .debug_bounds("onboarding-extension-turn-on")
                .is_some(),
            "the joined page stands after the summon page"
        );
        assert_eq!(rig.switched_on(), Vec::<String>::new());
    }

    #[gpui::test]
    fn extension_page_the_summon_only_opener_starts_no_look(cx: &mut gpui::TestAppContext) {
        // R7's other half: "Set up the summon key…" never consults the
        // Shell. No look is started at the open, so nothing ever
        // signals.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            true,
            false,
            Seen::State(2),
            Some(true),
        );
        cx.update(|_, cx| {
            crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::SummonKey)
        })
        .expect("the summon page alone opens over the shell");
        cx.run_until_parked();

        assert!(
            rig.started_look(Duration::from_secs(1)).is_err(),
            "the summon-only open starts no look"
        );
    }

    #[gpui::test]
    fn extension_page_a_replay_look_whose_wizard_is_gone_opens_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        // R6, assumption 2: a closed wizard does not reopen by itself.
        // Only the boot's look may open one.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            true,
            false,
            Seen::State(2),
            Some(true),
        );
        let (wizard, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::Replay,
                )
            })
            .expect("the wizard opens over the shell");
        cx.update(|_, cx| {
            let _ = wizard.update(cx, |_, window, _| window.remove_window());
        });
        cx.run_until_parked();
        let after_close = cx.update(|_window, cx| cx.windows().len());

        rig.next_look(cx, LookPurpose::Replay)
            .expect("the replay look is armed")();
        assert!(
            rig.queued_extension_action(cx).is_none(),
            "the replay look's answer queues nothing for a wizard that is gone"
        );
        assert_eq!(
            cx.update(|_window, cx| cx.windows().len()),
            after_close,
            "nothing opens"
        );
    }

    #[gpui::test]
    fn extension_page_run_setup_again_shows_the_page_after_a_skip(cx: &mut gpui::TestAppContext) {
        // OE-w2, headless: the flag is true and the Shell says off, so
        // the replay look runs (PE1) and its offer joins the page as
        // settled — Skip on the summon page meets it, and Turn on
        // renders there.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            true,
            true,
            Seen::State(2),
            Some(true),
        );
        let (wizard, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::Replay,
                )
            })
            .expect("the wizard opens over the shell");
        let mut wizard = gpui::VisualTestContext::from_window(wizard.into(), cx);

        rig.next_look(cx, LookPurpose::Replay)
            .expect("the replay look consults the Shell despite the flag")();
        let action = rig
            .queued_extension_action(cx)
            .expect("the offer is queued for the standing wizard");
        cx.update(|_window, cx| apply_action(cx, &rig.shell, action));
        cx.run_until_parked();

        let bounds = wizard
            .debug_bounds("onboarding-forward")
            .expect("Next rendered");
        wizard.simulate_click(bounds.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            wizard
                .debug_bounds("onboarding-extension-turn-on")
                .is_some(),
            "the page shows as settled after a Skip"
        );
        // Settled earlier: skipping it writes nothing — an open page's
        // Skip would write the flag, so an untouched store is the
        // settled join's evidence.
        let second = wizard
            .debug_bounds("onboarding-forward")
            .expect("Next rendered on the settled page");
        wizard.simulate_click(second.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            rig.asked_in_the_store(),
            None,
            "the page joined settled, so its Skip wrote nothing"
        );
    }

    #[gpui::test]
    fn extension_page_a_replay_look_retires_as_the_boots_does(cx: &mut gpui::TestAppContext) {
        // The Shell says the extension is already on: the replay look's
        // Retire writes the flag as the boot's does (R5).
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(1),
            Some(true),
        );
        cx.update(|_, cx| {
            crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay)
        })
        .expect("the wizard opens over the shell");
        cx.run_until_parked();

        rig.next_look(cx, LookPurpose::Replay)
            .expect("the replay look consults the Shell")();
        cx.update(|_window, cx| rig.shell.update(cx, Shell::pump));
        cx.run_until_parked();

        assert_eq!(
            rig.asked_in_the_store(),
            Some(true),
            "the replay look's retire wrote the key"
        );
    }

    #[gpui::test]
    fn extension_page_an_offer_reaches_a_standing_wizard_and_opens_no_second_window(
        cx: &mut gpui::TestAppContext,
    ) {
        // R6: the answer that lands while the wizard stands joins the
        // page into that session and opens no second window. The
        // wizard stands on the final page, so the joined page shows —
        // from the summon page the same offer joins ahead of the
        // cursor without moving it (the model's pin).
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let (wizard, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::FirstRun,
                )
            })
            .expect("the wizard opens over the shell");
        let mut wizard = gpui::VisualTestContext::from_window(wizard.into(), cx);
        // Skip through the walk's two question pages, so the wizard
        // stands on the final page when the answer lands: once a later
        // question page is current the offer inserts nothing (the
        // model's pin), and the page would wait for a later cold start.
        for _ in 0..2 {
            let bounds = wizard
                .debug_bounds("onboarding-forward")
                .expect("Skip rendered");
            wizard.simulate_click(bounds.center(), gpui::Modifiers::default());
            cx.run_until_parked();
        }
        let before = cx.update(|_window, cx| cx.windows().len());

        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot needs the Shell's answer")();
        let action = rig
            .queued_extension_action(cx)
            .expect("the offer is queued for the standing wizard");
        cx.update(|_window, cx| apply_action(cx, &rig.shell, action));
        cx.run_until_parked();

        assert_eq!(
            cx.update(|_window, cx| cx.windows().len()),
            before,
            "no second window opens"
        );
        assert!(
            wizard
                .debug_bounds("onboarding-extension-turn-on")
                .is_some(),
            "the extension page shows in the standing wizard"
        );
    }

    #[gpui::test]
    fn extension_page_one_wizard_stands_a_settings_opener_closes_the_standing_one(
        cx: &mut gpui::TestAppContext,
    ) {
        // PE2: a second opener closes the standing wizard before
        // opening its own; one wizard stands, and the record names it.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let (first, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::FirstRun,
                )
            })
            .expect("the first wizard opens");
        cx.run_until_parked();
        let (second, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::Replay,
                )
            })
            .expect("the second opener opens its own");
        cx.run_until_parked();

        assert!(
            cx.update(|_, cx| first.update(cx, |_, _, _| ()).is_err()),
            "the standing wizard closed"
        );
        assert!(
            cx.update(|_, cx| second.update(cx, |_, _, _| ()).is_ok()),
            "one wizard stands"
        );
        assert!(
            cx.update(|_, cx| rig.shell.read(cx).wizard.is_some()),
            "the record names the standing one"
        );
    }

    #[gpui::test]
    fn extension_page_closing_the_wizard_clears_the_standing_record(cx: &mut gpui::TestAppContext) {
        // PE2: the record clears through the one close dispatcher, so
        // the drain never offers to a window that is gone.
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let (wizard, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::FirstRun,
                )
            })
            .expect("the wizard opens over the shell");
        cx.run_until_parked();
        assert!(
            cx.update(|_, cx| rig.shell.read(cx).wizard.is_some()),
            "the wizard stands"
        );

        cx.update(|_, cx| {
            let _ = wizard.update(cx, |_, window, _| window.remove_window());
        });
        cx.run_until_parked();

        assert!(
            cx.update(|_, cx| rig.shell.read(cx).wizard.is_none()),
            "the record cleared"
        );
    }

    /// Opens the wizard on the summon page, skips the summon and
    /// suggestions pages, and joins the extension page into the
    /// standing wizard the way a Shell answer lands: the answer lands
    /// on the final page, which joins the page before it and shows it
    /// (extension criterion 7's first sentence; once a later question
    /// page is current the offer inserts nothing — the model's pin —
    /// so the walk must stand at the tail when it lands). The wizard
    /// stands on the extension page when this answers.
    fn wizard_with_the_extension_page(
        rig: &AskRig,
        cx: &mut gpui::VisualTestContext,
    ) -> gpui::WindowHandle<crate::onboarding::WizardView> {
        let (wizard, _view) = cx
            .update(|_, cx| {
                crate::onboarding::open_onboarding(
                    cx,
                    &rig.shell,
                    crate::onboarding::Origin::FirstRun,
                )
            })
            .expect("the wizard opens over the shell");
        let mut view = gpui::VisualTestContext::from_window(wizard.into(), cx);
        for _ in 0..2 {
            let bounds = view
                .debug_bounds("onboarding-forward")
                .expect("Skip rendered");
            view.simulate_click(bounds.center(), gpui::Modifiers::default());
            cx.run_until_parked();
        }
        rig.next_look(cx, LookPurpose::Boot)
            .expect("the boot needs the Shell's answer")();
        let action = rig
            .queued_extension_action(cx)
            .expect("the offer is queued for the standing wizard");
        cx.update(|_window, cx| apply_action(cx, &rig.shell, action));
        cx.run_until_parked();
        // The wizard stands on the final page, so the joined page
        // shows.
        assert!(
            view.debug_bounds("onboarding-extension-turn-on").is_some(),
            "the extension page stands"
        );
        wizard
    }

    fn click_in(
        window: gpui::WindowHandle<crate::onboarding::WizardView>,
        button: &'static str,
        cx: &mut gpui::VisualTestContext,
    ) {
        let mut wizard = gpui::VisualTestContext::from_window(window.into(), cx);
        let bounds = wizard
            .debug_bounds(button)
            .unwrap_or_else(|| panic!("{button} rendered no button"));
        wizard.simulate_click(bounds.center(), gpui::Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn extension_page_turn_on_writes_the_key_and_switches_the_extension_on(
        cx: &mut gpui::TestAppContext,
    ) {
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let wizard = wizard_with_the_extension_page(&rig, cx);

        click_in(wizard, "onboarding-extension-turn-on", cx);

        assert_eq!(rig.asked_in_the_store(), Some(true), "the key is true");
        assert_eq!(
            rig.switched_on(),
            vec![dropterm::core::shell_extension::uuid().to_string()],
            "the switch-on ran once, with the uuid"
        );
    }

    #[gpui::test]
    fn extension_page_skip_writes_the_key_and_switches_nothing_on(cx: &mut gpui::TestAppContext) {
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let wizard = wizard_with_the_extension_page(&rig, cx);

        // Skip on the extension page: the footer's forward press
        // settles it and calls nothing.
        click_in(wizard, "onboarding-forward", cx);

        assert_eq!(rig.asked_in_the_store(), Some(true), "the key is true");
        assert_eq!(
            rig.switched_on(),
            Vec::<String>::new(),
            "nothing is switched on"
        );
    }

    #[gpui::test]
    fn extension_page_the_compositors_close_gesture_sets_nothing(cx: &mut gpui::TestAppContext) {
        let (rig, cx) = ask_rig(
            cx,
            Verdict::PlainWindow,
            false,
            false,
            Seen::State(2),
            Some(true),
        );
        let wizard = wizard_with_the_extension_page(&rig, cx);

        // The test platform's `simulate_close` runs a window's
        // should-close hook and nothing else: `false` means the view
        // arms none, so nothing in it answers the close, and the
        // compositor's own close simply removes the window.
        let hooked = gpui::VisualTestContext::from_window(wizard.into(), cx).simulate_close();

        assert!(!hooked, "the wizard arms no close hook");
        assert_ne!(
            rig.asked_in_the_store(),
            Some(true),
            "the close writes no key — the store's false, if any, is the summon Skip's whole-config write"
        );
        assert_eq!(
            rig.switched_on(),
            Vec::<String>::new(),
            "nothing is switched on"
        );
    // --- the output channels through the shell (output-channels, OC2) ---

    /// The seats the shell's channel store holds, in creation order.
    fn output_seats(shell: &Shell) -> Vec<(String, String)> {
        shell
            .output_channels
            .sections()
            .map(|section| (section.plugin.to_owned(), section.name.to_owned()))
            .collect()
    }

    /// Drain the shell's host the way the pump does until `settled`
    /// holds, or the deadline passes (returns whether it held). A
    /// channel event has no reply to wait for, so each fixture ends
    /// by opening a sentinel channel: the host is serial and the drain
    /// reads in arrival order, so once the sentinel stands every
    /// earlier event has landed.
    fn drain_until(
        cx: &mut gpui::TestAppContext,
        shell: &Entity<Shell>,
        mut settled: impl FnMut(&Shell) -> bool,
    ) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let held = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    settled(shell)
                })
            });
            if held || Instant::now() >= deadline {
                return held;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A Shell over a plugins dir holding the given plugins — each an
    /// (id, script) pair, the script the port line plus its body —
    /// with the host's first work item sent: the loads run on the
    /// host's own thread from here, in id order. The plugins dir comes
    /// back for the pins that edit it.
    fn shell_over_output_plugins(
        plugins: &[(&str, &str)],
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<Shell>, std::path::PathBuf) {
        let dir = ScratchDir::new("output-channels");
        let root = dir.0.join("plugins");
        for (id, script) in plugins {
            std::fs::create_dir_all(root.join(id)).expect("the plugin dir");
            std::fs::write(
                root.join(id).join("plugin.lua"),
                format!("local d = require('dropterm')\n{script}"),
            )
            .expect("the fixture writes");
        }
        keep_scratch(dir);
        let shell = shell_over_plugins(root.clone(), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        (shell, root)
    }

    // --- plugin rows in the terminal's menu (context-menu-rows, CM4) ---

    use dropterm::core::context_menu::{Item, MenuEntry, MenuSite, Row};

    /// A plugins dir with one plugin, `ops`, loaded at startup: it
    /// declares the commands `upper` and `lower`, puts `upper` on the
    /// menu always and `lower` on it with a selection, and each
    /// handler writes the ctx it saw to a channel.
    fn menu_plugins(tag: &str) -> std::path::PathBuf {
        let dir = ScratchDir::new(tag);
        let root = dir.0.join("plugins");
        let ops = root.join("ops");
        std::fs::create_dir_all(&ops).expect("the plugin dir");
        std::fs::write(
            ops.join("plugin.json"),
            r#"{ "activation": ["on_startup"], "commands": [
                { "id": "upper", "description": "Upper case" },
                { "id": "lower", "description": "Lower case" }
            ], "menu": [
                { "label": "Upper case", "command": "upper" },
                { "label": "Lower case", "command": "lower", "when": "selection" }
            ] }"#,
        )
        .expect("the manifest");
        std::fs::write(
            ops.join("plugin.lua"),
            "local d = require('dropterm')\n\
             local function show(p)\n\
             d.output('ctx'):line(tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
             end\n\
             d.command('upper', 'Upper case', show)\n\
             d.command('lower', 'Lower case', show)\n\
             d.output('zz-sentinel')",
        )
        .expect("the script");
        keep_scratch(dir);
        root
    }

    /// The `(plugin, label)` of every plugin row in a composed menu.
    fn menu_plugin_rows(menu: &[MenuEntry]) -> Vec<(String, String)> {
        menu.iter()
            .filter_map(|entry| match entry {
                MenuEntry::Plugin(row) => Some((row.plugin.clone(), row.row.label.clone())),
                MenuEntry::Host(_) => None,
            })
            .collect()
    }

    /// A site with a selection and nothing else.
    fn selected_site() -> MenuSite {
        MenuSite {
            selection: Some("git status".to_owned()),
            ..MenuSite::default()
        }
    }

    /// A menu row's pick of `ops/upper` over a site with all three
    /// values set.
    fn upper_pick() -> crate::context_menu::Pick {
        crate::context_menu::Pick::Command(crate::context_menu::CommandPick {
            plugin: "ops".to_owned(),
            command: "upper".to_owned(),
            site: MenuSite {
                selection: Some("git status".to_owned()),
                word: Some("status".to_owned()),
                cwd: Some("/tmp/menu".to_owned()),
            },
        })
    }

    /// Send the host its first work item, so the thread boots and the
    /// startup plugins load.
    fn wake_host(cx: &mut App, shell: &Entity<Shell>) {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    }

    #[gpui::test]
    fn the_menu_composes_from_the_live_scan_and_the_configured_list(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let root = menu_plugins("menu-compose");
        let shell = shell_over_plugins(root.clone(), cx);
        // The shell's own scan fills the live list the menu composes
        // from.
        cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
        let compose = |cx: &mut gpui::TestAppContext, site: &MenuSite| {
            cx.update(|cx| shell.read(cx).menu_entries(site))
        };
        // Unset: every row whose `when` holds, around the host rows.
        let (menu, undeclared) = compose(cx, &MenuSite::default());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            menu_plugin_rows(&menu),
            [("ops".to_owned(), "Upper case".to_owned())]
        );
        assert!(
            matches!(menu.first(), Some(MenuEntry::Host(Row::Item(Item::NewTab)))),
            "the host rows lead: {menu:?}"
        );
        assert!(
            matches!(
                menu.last(),
                Some(MenuEntry::Host(Row::Item(Item::Settings)))
            ),
            "Settings stays last: {menu:?}"
        );
        let (menu, undeclared) = compose(cx, &selected_site());
        assert!(undeclared.is_empty(), "{undeclared:?}");
        assert_eq!(
            menu_plugin_rows(&menu),
            [
                ("ops".to_owned(), "Upper case".to_owned()),
                ("ops".to_owned(), "Lower case".to_owned())
            ]
        );
        // Set: the list's order, exactly.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.context_menu_rows = Some(vec![
                    "ops/lower".to_owned(),
                    "ops/upper".to_owned(),
                    "ghost/x".to_owned(),
                ]);
            });
        });
        let (menu, undeclared) = compose(cx, &selected_site());
        assert_eq!(
            menu_plugin_rows(&menu),
            [
                ("ops".to_owned(), "Lower case".to_owned()),
                ("ops".to_owned(), "Upper case".to_owned())
            ]
        );
        assert_eq!(undeclared, ["ghost/x".to_owned()]);
        // A listed row whose `when` does not hold is absent, and its
        // address is not one "nothing declares".
        let (menu, undeclared) = compose(cx, &MenuSite::default());
        assert_eq!(
            menu_plugin_rows(&menu),
            [("ops".to_owned(), "Upper case".to_owned())]
        );
        assert_eq!(undeclared, ["ghost/x".to_owned()]);
        // A rescan over a manifest that stopped declaring a listed
        // address leaves the address in the second item.
        cx.update(|cx| {
            std::fs::write(
                root.join("ops").join("plugin.json"),
                r#"{ "activation": ["on_startup"], "commands": [
                    { "id": "upper", "description": "Upper case" }
                ], "menu": [ { "label": "Upper case", "command": "upper" } ] }"#,
            )
            .expect("the manifest without the lower row");
            shell.update(cx, Shell::rescan_manifests);
        });
        let (menu, undeclared) = compose(cx, &selected_site());
        assert_eq!(
            menu_plugin_rows(&menu),
            [("ops".to_owned(), "Upper case".to_owned())]
        );
        assert_eq!(undeclared, ["ops/lower".to_owned(), "ghost/x".to_owned()]);
    }

    #[gpui::test]
    fn a_menu_row_pick_reaches_the_host_with_its_site(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let root = menu_plugins("menu-pick");
        let (shell, _signals, tab, cx) = shell_with_standing_panel(cx);
        // The one-tab shell over a live host, `shell_over_plugins`'
        // own: the dormant host the scaffold builds is swapped out.
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| {
                shell.lua_host = dropterm::core::lua_host::LuaHost::new(root);
            });
        });
        cx.update(|_window, cx| {
            wake_host(cx, &shell);
        });
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.context_menu_pick(upper_pick(), window, cx);
            });
        });
        let landed =
            |shell: &Shell| output_lines(shell, "ops", "ctx").is_some_and(|lines| lines.len() == 1);
        assert!(
            drain_until(cx, &shell, landed),
            "the pick's run lands one line on the live host"
        );
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            assert_eq!(
                output_lines(shell, "ops", "ctx"),
                Some(vec![format!("{}|git status|status|/tmp/menu", tab.0)]),
                "the handler saw the pick's site beside the active tab"
            );
        });
    }

    #[gpui::test]
    fn a_menu_row_pick_with_no_tab_is_dropped(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let root = menu_plugins("menu-pick-no-tab");
        let shell = shell_over_plugins(root, cx);
        let cx = cx.add_empty_window();
        cx.update(|_window, cx| {
            wake_host(cx, &shell);
        });
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the host is up and the plugin loaded"
        );
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.context_menu_pick(upper_pick(), window, cx);
            });
        });
        // A bounded quiet window: nothing lands.
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            cx.update(|_window, cx| shell.update(cx, Shell::drain_lua_host));
            std::thread::sleep(Duration::from_millis(20));
        }
        cx.update(|_window, cx| {
            assert_eq!(
                output_lines(shell.read(cx), "ops", "ctx"),
                None,
                "a paneless session hands the pick to nobody"
            );
        });
    }

    /// The sentinel every channel fixture opens last.
    const OUTPUT_SENTINEL: &str = "zz-sentinel";

    fn sentinel_stands(shell: &Shell) -> bool {
        output_seats(shell)
            .iter()
            .any(|(_, name)| name == OUTPUT_SENTINEL)
    }

    #[gpui::test]
    fn the_drain_gives_a_channel_one_seat_however_often_the_script_reaches_for_it(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_plugins(
            &[(
                "toolkit",
                "d.output('build')\n\
                 d.output('build')\n\
                 d.output('deploy')\n\
                 d.output('zz-sentinel')",
            )],
            cx,
        );
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the sentinel's open lands once the load ran"
        );
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert_eq!(
                output_seats(shell),
                vec![
                    ("toolkit".to_owned(), "build".to_owned()),
                    ("toolkit".to_owned(), "deploy".to_owned()),
                    ("toolkit".to_owned(), OUTPUT_SENTINEL.to_owned())
                ],
                "one seat per channel the script reached for, in creation order"
            );
            assert!(
                !shell.config.panel_rail_enabled,
                "the rail's gate stands off by default: the seats are the host's whatever the rail shows"
            );
        });
    }

    /// The open's one log line rides the first creation only.
    #[gpui::test]
    fn an_open_costs_its_creation_line_only_on_the_first_creation(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("output-open-lines");
        let plugins = dir.0.join("plugins");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                // The gate stands on: the lines an open costs here are
                // the creation's alone — the gate-off notice has its
                // own pin.
                shell.config.panel_rail_enabled = true;
                assert_eq!(
                    shell.open_output_channel("toolkit", "build"),
                    vec![
                        "dropterm: plugins: output channel 'build' opened by 'toolkit'".to_owned()
                    ],
                    "the first open says so"
                );
                assert!(
                    shell.open_output_channel("toolkit", "build").is_empty(),
                    "a standing seat costs no second line"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy").len(),
                    1,
                    "another channel is another creation"
                );
            });
        });
    }

    /// One channel's lines as the store holds them — `None` when no
    /// such channel stands.
    fn output_lines(shell: &Shell, plugin: &str, name: &str) -> Option<Vec<String>> {
        shell
            .output_channels
            .sections()
            .find(|section| section.plugin == plugin && section.name == name)
            .map(|section| section.lines.to_vec())
    }

    /// Lines and clears cross the drain into the store, under the
    /// identities fixed at the open — the docs' first example, a
    /// second handle, a number, and a cleared channel that writes on.
    #[gpui::test]
    fn lines_and_clears_reach_the_channel_store_through_the_drain(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_plugins(
            &[(
                "toolkit",
                "local build = d.output('build')\n\
                 build:line('compile started')\n\
                 build:line('compile done in 12.4s')\n\
                 d.output('build'):line('via a second handle')\n\
                 local deploy = d.output('deploy')\n\
                 deploy:line(42)\n\
                 deploy:clear()\n\
                 deploy:line('after the clear')\n\
                 local cleared = d.output('cleared')\n\
                 cleared:line('goes away')\n\
                 cleared:clear()\n\
                 d.output('zz-sentinel')",
            )],
            cx,
        );
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the sentinel's open lands once the load ran"
        );
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert_eq!(
                output_seats(shell),
                vec![
                    ("toolkit".to_owned(), "build".to_owned()),
                    ("toolkit".to_owned(), "deploy".to_owned()),
                    ("toolkit".to_owned(), "cleared".to_owned()),
                    ("toolkit".to_owned(), OUTPUT_SENTINEL.to_owned())
                ],
                "one seat per channel, however many handles reached for it"
            );
            assert_eq!(
                output_lines(shell, "toolkit", "build"),
                Some(vec![
                    "compile started".to_owned(),
                    "compile done in 12.4s".to_owned(),
                    "via a second handle".to_owned()
                ]),
                "a second handle writes into the same channel"
            );
            assert_eq!(
                output_lines(shell, "toolkit", "deploy"),
                Some(vec!["after the clear".to_owned()]),
                "the clear emptied the channel — the 42 is gone — and the seat took a line again"
            );
            assert_eq!(
                output_lines(shell, "toolkit", "cleared"),
                Some(Vec::new()),
                "clear empties; the seat stands"
            );
            assert!(
                !shell.config.panel_rail_enabled,
                "the rail's gate stands off: the lines accumulate host-side anyway"
            );
        });
    }

    // --- the rail's channel sections (output-channels, OC3) ---

    /// A window root that paints one Shell's rail column around an
    /// empty column — the rail's headless render proof, since a real
    /// Shell render needs a live pane and every pane carries a PTY
    /// reader thread. The root and the column carry the selectors the
    /// pins read the column's bounds from.
    struct RailProbe {
        shell: Entity<Shell>,
    }

    impl gpui::Render for RailProbe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let column = div()
                .size_full()
                .debug_selector(|| "probe-column".to_string());
            let rail_column = self.shell.update(cx, |shell, cx| {
                // The shell's own head step (panel-controls): the
                // fields follow the content before the rail paints.
                shell.mount_panel_fields(window, cx);
                shell.rail_column(column, cx)
            });
            div()
                .size_full()
                .debug_selector(|| "probe-root".to_string())
                .child(rail_column)
        }
    }

    /// Paint the probe window once, so the selectors' bounds are the
    /// frame's.
    fn draw_a_frame(visual: &mut gpui::VisualTestContext) {
        visual.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    /// Open a probe window over the shell and paint one frame.
    fn draw_rail_probe(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        let probe = cx.update(|cx| {
            cx.new(|_| RailProbe {
                shell: shell.clone(),
            })
        });
        let window = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |_window, _cx| probe.clone(),
            )
            .expect("the window opens")
        });
        let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
        draw_a_frame(&mut visual);
        visual
    }

    /// A Shell over one plugin that docks a view and opens a channel
    /// of two lines, drained until both stand — the rail's two tenants
    /// for the render pins.
    fn shell_with_a_view_and_a_channel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let (shell, _plugins) = shell_over_output_plugins(
            &[(
                "toolkit",
                "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 build:line('compile done in 12.4s')\n\
                 d.output('zz-sentinel')",
            )],
            cx,
        );
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the channel's events land once the load ran"
        );
        // The view's content comes from the host's ask, which the
        // paneless shell has no pump to send: the registry's report
        // arms the boot ask, and this is the tick that sends it.
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.panel_views.iter().any(|view| view.id == "tasks")
            }),
            "the registry's report lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .any(|section| section.id == "tasks")
            }),
            "the view's answer lands"
        );
        shell
    }

    /// The surface pin (output-channels spec): with the gate on, one
    /// registered view and one channel, the channel's section lays
    /// out below the view's, both in the rail beside the column.
    #[gpui::test]
    fn the_channel_section_lays_out_below_the_view_section(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        let mut visual = draw_rail_probe(&shell, cx);
        let root = visual
            .debug_bounds("probe-root")
            .expect("the probe painted");
        let column = visual
            .debug_bounds("probe-column")
            .expect("the column painted");
        let view = visual
            .debug_bounds("panel-view-tasks")
            .expect("the view section painted");
        let channel = visual
            .debug_bounds("output-channel-build")
            .expect("the channel section painted");
        assert!(
            column.size.width < root.size.width,
            "the rail takes its width from the column: {column:?} inside {root:?}"
        );
        let rail_left = column.origin.x + column.size.width;
        assert!(
            view.origin.x >= rail_left && channel.origin.x >= rail_left,
            "both sections stand in the rail, right of the column: {view:?} {channel:?} {column:?}"
        );
        assert!(
            channel.origin.y >= view.origin.y + view.size.height,
            "the channel section lays out below the view section: {channel:?} under {view:?}"
        );
    }

    /// Each line is one row of plain wrapping text, in order, inside
    /// its section: a line longer than the rail is wide wraps to a
    /// taller row instead of running past the rail.
    #[gpui::test]
    fn a_channel_line_wraps_inside_the_rail(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_plugins(
            &[(
                "toolkit",
                "local wide = d.output('wide')\n\
                 wide:line('short')\n\
                 wide:line(string.rep('w', 300))\n\
                 d.output('zz-sentinel')",
            )],
            cx,
        );
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the channel's events land once the load ran"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        let mut visual = draw_rail_probe(&shell, cx);
        let section = visual
            .debug_bounds("output-channel-wide")
            .expect("the section painted");
        let short = visual
            .debug_bounds("output-line-wide-0")
            .expect("the first line painted");
        let long = visual
            .debug_bounds("output-line-wide-1")
            .expect("the second line painted");
        assert!(
            long.origin.y >= short.origin.y + short.size.height,
            "the lines lay out in order, one row each: {long:?} under {short:?}"
        );
        assert!(
            long.size.height > short.size.height,
            "a line past the rail's width wraps to a taller row: {long:?} vs {short:?}"
        );
        for row in [short, long] {
            assert!(
                row.origin.x >= section.origin.x
                    && row.origin.x + row.size.width <= section.origin.x + section.size.width,
                "a row stays inside its section: {row:?} in {section:?}"
            );
        }
    }

    /// With the gate off (output-channels spec), `rail_column`
    /// returns the column unchanged — the early return — so no
    /// section paints, while the channels keep accumulating
    /// host-side.
    #[gpui::test]
    fn with_the_rail_off_the_column_passes_through_unchanged(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        let mut visual = draw_rail_probe(&shell, cx);
        let root = visual
            .debug_bounds("probe-root")
            .expect("the probe painted");
        let column = visual
            .debug_bounds("probe-column")
            .expect("the column painted");
        assert_eq!(
            column, root,
            "gate off: the column comes back as the whole root"
        );
        assert!(
            visual.debug_bounds("panel-view-tasks").is_none(),
            "no view section paints"
        );
        assert!(
            visual.debug_bounds("output-channel-build").is_none(),
            "no channel section paints"
        );
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert!(!shell.config.panel_rail_enabled, "the gate stands off");
            assert_eq!(
                output_lines(shell, "toolkit", "build"),
                Some(vec![
                    "compile started".to_owned(),
                    "compile done in 12.4s".to_owned()
                ]),
                "the lines accumulated host-side anyway"
            );
        });
    }

    // --- the rail's fields (panel-controls, CTL1) ---

    /// A view's answer holding two fields between two text rows: the
    /// rail's field fixtures, the walk fixture's shape.
    const FIELD_VIEW: &str = "return { rows = {\n\
         { field = 'q', placeholder = 'Filter…' },\n\
         { text = 'alpha' },\n\
         { field = 'go', placeholder = 'Jump to a number' },\n\
         { text = 'bravo' },\n\
       } }";

    /// A Shell over one plugin whose `search` view answers `view`
    /// (the body of its handler), drained until the answer lands in
    /// the rail: the registry's report, the ask, the reply.
    fn shell_with_a_view(cx: &mut gpui::TestAppContext, view: &str) -> Entity<Shell> {
        let script = format!(
            "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             {view}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
        );
        let (shell, _plugins) = shell_over_output_plugins(&[("toolkit", &script)], cx);
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell
                .panel_views
                .iter()
                .any(|view| view.id == "search")),
            "the registry's report lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .any(|section| section.id == "search")
            }),
            "the view's answer lands"
        );
        shell
    }

    /// A field paints its own frame in the rail, in row order
    /// (panel-controls): under its own selector, inside its section.
    /// The lay gives a field no press id (the rail's own pin), so no
    /// `panel-row-` target stands for it.
    #[gpui::test]
    fn a_field_paints_its_frame_inside_the_rail_in_row_order(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        let mut visual = draw_rail_probe(&shell, cx);
        let section = visual
            .debug_bounds("panel-view-search")
            .expect("the view section painted");
        let first = visual
            .debug_bounds("panel-input-search-q")
            .expect("the first field painted");
        let second = visual
            .debug_bounds("panel-input-search-go")
            .expect("the second field painted");
        for frame in [first, second] {
            assert!(
                frame.size.width > px(0.),
                "a field takes the rail's width: {frame:?}"
            );
            assert!(
                frame.origin.x >= section.origin.x
                    && frame.origin.x + frame.size.width <= section.origin.x + section.size.width,
                "a field paints inside its section: {frame:?} in {section:?}"
            );
        }
        assert!(
            second.origin.y >= first.origin.y + first.size.height,
            "the fields lay in row order: {second:?} after {first:?}"
        );
    }

    /// A Shell over the `toolkit` plugin, whose `search` view answers
    /// a chip and a text row, and the `neighbor` plugin, which opens
    /// a channel naming every `press` it hears and one more on each
    /// `wake`; drained until the view's answer lands.
    fn shell_with_a_chipped_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let toolkit = format!(
            "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             return {{ rows = {{ {{ chip = 'clock', text = '◷ 12:30' }}, {{ text = 'after' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
        );
        let neighbor = "d.on('slot-event', function(p)\n\
             if p.kind == 'press' then d.output('saw-press-' .. p.element_id) end\n\
             end)\n\
             d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)";
        let (shell, _plugins) =
            shell_over_output_plugins(&[("toolkit", &toolkit), ("neighbor", neighbor)], cx);
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell
                .panel_views
                .iter()
                .any(|view| view.id == "search")),
            "the registry's report lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "search")),
            "the view's answer lands"
        );
        shell
    }

    /// Queue a wake behind whatever the test just did. The host is
    /// serial and the drain reads in arrival order, so once the wake's
    /// channel stands everything queued before it was served.
    fn wake_the_host(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({ "n": n }),
                    });
            });
        });
    }

    /// A chip in a rail view paints as a text row and is no press
    /// target (panel-bands): its text stands inside its section, a
    /// click on it emits no `press`, the text row after it numbers as
    /// the entry it is, and the render-head pass builds no input for
    /// it.
    #[gpui::test]
    fn a_chip_in_the_rail_paints_as_text_and_is_no_press_target(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_chipped_view(cx);
        let mut visual = rail_on(&shell, cx);
        let section = visual
            .debug_bounds("panel-view-search")
            .expect("the view section painted");
        let chip = visual
            .debug_bounds("panel-chip-search-clock")
            .expect("the chip painted as text");
        assert!(
            chip.size.width > px(0.) && chip.size.height > px(0.),
            "the chip takes room: {chip:?}"
        );
        assert!(
            chip.origin.x >= section.origin.x
                && chip.origin.x + chip.size.width <= section.origin.x + section.size.width,
            "the chip paints inside its section: {chip:?} in {section:?}"
        );
        assert!(
            cx.update(|cx| shell.read(cx).panel_inputs.is_empty()),
            "the render-head pass builds no input for a chip"
        );

        visual.simulate_click(
            gpui::point(
                chip.origin.x + chip.size.width / 2.,
                chip.origin.y + chip.size.height / 2.,
            ),
            gpui::Modifiers::default(),
        );
        visual.run_until_parked();
        wake_the_host(&shell, cx, 1);
        assert!(
            drain_until(&mut visual, &shell, |shell| channel_stands(
                shell, "neighbor", "woke-1"
            )),
            "the wake behind the click is served"
        );
        let heard: Vec<String> = cx.update(|cx| {
            output_seats(shell.read(cx))
                .into_iter()
                .map(|(_, name)| name)
                .filter(|name| name.starts_with("saw-press"))
                .collect()
        });
        assert_eq!(
            heard,
            Vec::<String>::new(),
            "a click on a chip emits no press"
        );

        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_row_pressed("search", "1")));
        wake_the_host(&shell, cx, 2);
        assert!(
            drain_until(&mut visual, &shell, |shell| channel_stands(
                shell,
                "neighbor",
                "saw-press-1"
            )),
            "the text row after the chip is the press target 1: the chip took the first place"
        );
    }

    // --- the field's store (panel-controls, CTL2) ---

    /// The same view with its field carrying a constant `value` and
    /// `set`, and a text row counting the asks: the row's text says
    /// when a reply landed, which an unchanged field cannot.
    const ASKING_VIEW: &str = "asks = (asks or 0) + 1\n\
         local query, set = '', 0\n\
         return { rows = {\n\
           { field = 'q', placeholder = 'Filter…', value = query, set = set },\n\
           { text = 'ask ' .. asks },\n\
         } }";

    /// The fixtures' one field.
    fn field_key() -> FieldKey {
        FieldKey {
            view: "search".to_owned(),
            field: "q".to_owned(),
        }
    }

    /// The field's text as its input holds it; `None` when no input
    /// stands.
    fn field_text(shell: &Shell, cx: &gpui::App, key: &FieldKey) -> Option<String> {
        shell
            .panel_inputs
            .get(key)
            .map(|input| input.state.read(cx).value().to_string())
    }

    /// The last text row the `search` view paints: the ask counter,
    /// or `bravo`.
    fn last_text_row(shell: &Shell) -> Option<String> {
        let laid = shell
            .panel_rail
            .sections_laid(&dropterm::core::style_engine::StyleSet::default());
        let section = laid.iter().find(|section| section.id == "search")?;
        let text = laid_text_row(section.rows.last()?).runs[0].text.clone();
        Some(text)
    }

    /// The shell's rail, gated on and painted once.
    fn rail_on(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> gpui::VisualTestContext {
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        draw_rail_probe(shell, cx)
    }

    /// Click the field's frame: the pointer gives it the keyboard by
    /// the toolkit's own rule.
    fn click_the_field(visual: &mut gpui::VisualTestContext) {
        let frame = visual
            .debug_bounds("panel-input-search-q")
            .expect("the field painted");
        visual.simulate_click(
            gpui::point(
                frame.origin.x + frame.size.width / 2.,
                frame.origin.y + frame.size.height / 2.,
            ),
            gpui::Modifiers::default(),
        );
        visual.run_until_parked();
    }

    /// Press Enter as the Wayland backend delivers it: the named
    /// key with no `key_char`, since a control character never carries
    /// one (gpui-pre-linux, `keystroke_from_xkb`). `simulate_keystrokes`
    /// would parse one, and the window feeds a `key_char` to the
    /// focused input once the key propagates: a newline the single-line
    /// field normalizes away and still reports as a change.
    fn press_enter(visual: &mut gpui::VisualTestContext) {
        let mut keystroke = gpui::Keystroke::parse("enter").expect("'enter' parses");
        keystroke.key_char = None;
        visual.simulate_event(gpui::KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        });
        visual.run_until_parked();
    }

    /// Whether the field's input holds the keyboard.
    fn field_holds(
        visual: &mut gpui::VisualTestContext,
        shell: &Entity<Shell>,
        key: &FieldKey,
    ) -> bool {
        visual.update(|window, cx| {
            shell
                .read(cx)
                .panel_inputs
                .get(key)
                .is_some_and(|input| input.state.read(cx).focus_handle(cx).is_focused(window))
        })
    }

    /// Apply a reply for the `search` view by hand: the call the
    /// drain makes after a fresh ask.
    fn apply_view_reply(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
        rows: Vec<dropterm::core::slots::PanelItem>,
    ) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.note_dirty();
                let token = shell
                    .panel_rail
                    .requery_due(Instant::now(), true, None)
                    .expect("a dirty rail asks");
                shell.panel_rail.apply_reply(
                    token,
                    false,
                    vec![dropterm::core::lua_host::PanelAnswerRow {
                        id: "search".to_owned(),
                        content: Some(dropterm::core::slots::PanelContent::Rows { rows }),
                    }],
                );
            });
        });
    }

    /// A field row: `q`, hinted, with `value` and `set` together or
    /// neither.
    fn seeded_field(value: Option<&str>, set: Option<u64>) -> dropterm::core::slots::PanelItem {
        dropterm::core::slots::PanelItem::Field(dropterm::core::slots::PanelField {
            field: "q".to_owned(),
            placeholder: Some("Filter…".to_owned()),
            value: value.map(str::to_owned),
            set,
        })
    }

    /// The field takes the Kit's input, seeded and hinted, and typed
    /// text stands across an applied reply carrying the same `value`
    /// and `set` (panel-controls).
    #[gpui::test]
    fn typed_text_stands_across_an_applied_reply_carrying_the_same_value_and_set(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, ASKING_VIEW);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        let frame = visual
            .debug_bounds("panel-input-search-q")
            .expect("the field painted");
        assert!(
            frame.size.height > px(0.),
            "the Kit input gives the frame its height: {frame:?}"
        );
        let (value, placeholder) = cx.update(|cx| {
            let state = &shell.read(cx).panel_inputs[&key].state;
            (
                state.read(cx).value().to_string(),
                state.read(cx).presentation().placeholder().to_string(),
            )
        });
        assert_eq!(value, "", "the input is seeded from the script's value");
        assert_eq!(placeholder, "Filter…", "and hinted");

        click_the_field(&mut visual);
        assert!(
            field_holds(&mut visual, &shell, &key),
            "the click gives the field the keyboard"
        );
        visual.simulate_input("bra");
        visual.run_until_parked();
        cx.update(|cx| {
            assert_eq!(
                field_text(shell.read(cx), cx, &key).as_deref(),
                Some("bra"),
                "the input holds the typed text"
            );
        });

        // An applied reply carrying the same `value` and `set`: the
        // ask counter row says it landed. The surface is shown first,
        // as a re-ask needs it (panel-bands ruling 20).
        show_the_surface(&shell, cx);
        for ask in 2..=3 {
            cx.update(|cx| {
                shell.update(cx, |shell, _| {
                    shell.panel_rail.note_dirty();
                    shell.panel_ask_tick();
                });
            });
            assert!(
                drain_until(&mut visual, &shell, |shell| last_text_row(shell).as_deref()
                    == Some(format!("ask {ask}").as_str())),
                "reply {ask} landed; the last row reads {:?}",
                cx.update(|cx| last_text_row(shell.read(cx)))
            );
            draw_a_frame(&mut visual);
            assert_eq!(
                cx.update(|cx| field_text(shell.read(cx), cx, &key)),
                Some("bra".to_owned()),
                "the typed text stands across applied reply {ask}"
            );
        }
    }

    /// A reply with a changed `set` replaces the text and the ledger
    /// takes the script's; the same `set` again leaves what was typed
    /// since (panel-controls).
    #[gpui::test]
    fn a_reply_with_a_changed_set_replaces_the_text_and_the_same_set_again_leaves_it(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        click_the_field(&mut visual);
        visual.simulate_input("bra");
        visual.run_until_parked();

        apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
        draw_a_frame(&mut visual);
        cx.update(|cx| {
            assert_eq!(
                field_text(shell.read(cx), cx, &key),
                Some("cha".to_owned()),
                "a changed set replaces the text"
            );
        });

        visual.simulate_input("r");
        visual.run_until_parked();
        apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
        draw_a_frame(&mut visual);
        cx.update(|cx| {
            assert_eq!(
                field_text(shell.read(cx), cx, &key),
                Some("char".to_owned()),
                "the same set again leaves what was typed since"
            );
        });
    }

    /// A dropped field leaves the store, and one that held the
    /// keyboard no longer holds it (panel-controls). No code hands the
    /// keyboard on here: the input's handle dies with the input, and
    /// the toolkit blurs the window itself (gpui-pre 0.3.12,
    /// `Window::focused` reads a dropped handle as no holder). The pin
    /// holds the outcome, so a repair added here would have to earn it.
    #[gpui::test]
    fn a_dropped_field_leaves_the_store_and_no_longer_holds_the_keyboard(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        click_the_field(&mut visual);
        assert!(
            field_holds(&mut visual, &shell, &key),
            "the field holds the keyboard before the drop"
        );

        // The script's answer no longer carries the field.
        apply_view_reply(
            &shell,
            cx,
            vec![dropterm::core::slots::PanelItem::Row(
                dropterm::core::slots::PanelRow {
                    spans: vec![dropterm::core::slots::Span {
                        text: "alpha".to_owned(),
                        class: None,
                        id: None,
                        style: Vec::new(),
                    }],
                    id: None,
                    class: None,
                    style: Vec::new(),
                },
            )],
        );
        draw_a_frame(&mut visual);
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert!(!shell.panel_inputs.contains_key(&key), "the input is gone");
        });
        // The ledger forgot the field too: answering with it again is
        // a first sight, seeded from the script, not the typed text.
        apply_view_reply(&shell, cx, vec![seeded_field(None, None)]);
        draw_a_frame(&mut visual);
        cx.update(|cx| {
            assert_eq!(
                field_text(shell.read(cx), cx, &key),
                Some(String::new()),
                "the field is back empty: its typed text died with the entry"
            );
        });
        assert!(
            visual.update(|window, cx| window.focused(cx).is_none()),
            "no handle holds the keyboard: the dropped field's blurred"
        );
    }

    /// The show's reset parks the inputs; the next frame builds the
    /// window its own, from the text the ledger kept (panel-controls).
    #[gpui::test]
    fn a_parked_field_rebuilds_with_its_text(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        click_the_field(&mut visual);
        visual.simulate_input("bra");
        visual.run_until_parked();
        let before = cx.update(|cx| {
            shell.read(cx).panel_inputs[&key]
                .state
                .read(cx)
                .value()
                .to_string()
        });
        assert_eq!(before, "bra");
        let before = cx.update(|cx| shell.read(cx).panel_inputs[&key].state.entity_id());

        cx.update(|cx| reset_show_watch(cx, &shell));
        cx.update(|cx| {
            assert!(
                shell.read(cx).panel_inputs.is_empty(),
                "the show's reset parks the inputs"
            );
        });
        draw_a_frame(&mut visual);
        cx.update(|cx| {
            let shell = shell.read(cx);
            let after = shell.panel_inputs[&key].state.entity_id();
            assert_ne!(
                before, after,
                "the next frame builds the window its own input"
            );
            assert_eq!(
                shell.panel_inputs[&key].state.read(cx).value().to_string(),
                "bra",
                "from the text the ledger kept"
            );
        });
    }

    // --- the field's events through the shell (panel-controls, CTL3) ---

    /// The neighbor every field pin watches: a plugin with no view,
    /// opening one channel per `slot-event` kind it hears.
    const NEIGHBOR: &str = "d.on('slot-event', function(p)\n\
         if p.kind == 'press' then d.output('neighbor-saw-press')\n\
         elseif p.kind == 'input:change' or p.kind == 'input:submit' then d.output('neighbor-saw-input') end\n\
         end)";

    /// A Shell over the `owner` plugin (the `search` view with its
    /// field and a text row, the slot-event echo, a `ping` command
    /// opening a channel, and the sentinel) and `others`, drained
    /// until the view's answer lands.
    fn shell_over_field_owner(
        cx: &mut gpui::TestAppContext,
        others: &[(&str, &str)],
    ) -> Entity<Shell> {
        let owner = format!(
            "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }}, {{ text = 'alpha' }} }} }}\n\
             end)\n\
             d.command('ping', 'Ping', function() d.output('pinged') end)\n\
             {SLOT_ECHO}\n\
             d.output('{OUTPUT_SENTINEL}')"
        );
        let mut plugins: Vec<(&str, &str)> = others.to_vec();
        plugins.push(("owner", owner.as_str()));
        let (shell, _plugins) = shell_over_output_plugins(&plugins, cx);
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the load ran: the sentinel channel stands"
        );
        assert!(
            drain_until(cx, &shell, |shell| shell
                .panel_views
                .iter()
                .any(|view| view.id == "search")),
            "the registry's report lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .any(|section| section.id == "search")
            }),
            "the view's answer lands"
        );
        shell
    }

    /// Drain until an echo's title that is not among `seen` stands as
    /// the shell's pending dialog, then take it, so the next echo is
    /// told apart. `None` at the deadline.
    fn next_echo(
        visual: &mut gpui::VisualTestContext,
        shell: &Entity<Shell>,
        seen: &[String],
    ) -> Option<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let fresh = visual.update(|_window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    let title = shell.pending_dialog.as_ref().map(|spec| spec.title.clone());
                    if title.as_ref().is_some_and(|title| !seen.contains(title)) {
                        shell.pending_dialog = None;
                        title
                    } else {
                        None
                    }
                })
            });
            if fresh.is_some() || Instant::now() >= deadline {
                return fresh;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Whether the shell's host drained a channel named `name` open.
    fn channel_stands(shell: &Shell, plugin: &str, name: &str) -> bool {
        output_seats(shell)
            .iter()
            .any(|(owner, channel)| owner == plugin && channel == name)
    }

    /// Send the owner's `ping` command: a sentinel for the serial
    /// host, served after everything sent before it.
    fn ping(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: "ping".to_owned(),
                        tab: 1,
                    });
            });
        });
    }

    /// Typing and Enter over a real host reach the owner alone
    /// (panel-controls): one `input:change` echo per keystroke with
    /// exactly five keys, then one `input:submit`, and no echo beyond
    /// those; the neighbor hears none of them and does hear a row
    /// press of the same view.
    #[gpui::test]
    fn typing_and_enter_reach_the_owner_alone_and_a_row_press_stays_on_the_bus(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_field_owner(cx, &[("neighbor", NEIGHBOR)]);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        click_the_field(&mut visual);
        assert!(
            field_holds(&mut visual, &shell, &key),
            "the click gives the field the keyboard"
        );

        let mut seen = Vec::new();
        for (input, expected) in [
            (
                "a",
                "element_id kind slot surface value | input:change | q | - | a",
            ),
            (
                "b",
                "element_id kind slot surface value | input:change | q | - | ab",
            ),
            (
                "enter",
                "element_id kind slot surface value | input:submit | q | - | ab",
            ),
        ] {
            if input == "enter" {
                press_enter(&mut visual);
            } else {
                visual.simulate_input(input);
                visual.run_until_parked();
            }
            let echo = next_echo(&mut visual, &shell, &seen)
                .unwrap_or_else(|| panic!("the echo of {input:?} lands"));
            assert_eq!(echo, expected, "after {input:?}");
            seen.push(echo);
        }
        assert!(
            field_holds(&mut visual, &shell, &key),
            "Enter moves no focus: the field keeps the keyboard"
        );

        // Exactly those three: the serial host serves a command sent
        // now after anything the typing queued, and then no echo
        // stands.
        ping(&shell, cx);
        assert!(
            drain_until(&mut visual, &shell, |shell| channel_stands(
                shell, "owner", "pinged"
            )),
            "the command behind the typing was served"
        );
        cx.update(|cx| {
            assert!(
                shell.read(cx).pending_dialog.is_none(),
                "no echo beyond the three"
            );
        });

        // The neighbor proof: a row press of the same view is bus-wide,
        // and once the neighbor's channel for it stands, anything it
        // would have opened for the field's events stands too.
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_row_pressed("search", "1")));
        assert!(
            drain_until(&mut visual, &shell, |shell| channel_stands(
                shell,
                "neighbor",
                "neighbor-saw-press"
            )),
            "the neighbor hears the row press"
        );
        cx.update(|cx| {
            assert!(
                !channel_stands(shell.read(cx), "neighbor", "neighbor-saw-input"),
                "the neighbor never heard the field: {:?}",
                output_seats(shell.read(cx))
            );
        });
    }

    /// A script's set replaces the text and emits no `input:change`
    /// (panel-controls): once a command sent after the set is served,
    /// no echo stands.
    #[gpui::test]
    fn a_scripts_set_replaces_the_text_and_emits_no_input_change(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_over_field_owner(cx, &[]);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        click_the_field(&mut visual);
        visual.simulate_input("x");
        visual.run_until_parked();
        let first = next_echo(&mut visual, &shell, &[]).expect("the keystroke's echo lands");
        assert_eq!(
            first,
            "element_id kind slot surface value | input:change | q | - | x"
        );

        apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
        draw_a_frame(&mut visual);
        assert_eq!(
            cx.update(|cx| field_text(shell.read(cx), cx, &key)),
            Some("cha".to_owned()),
            "the set replaced the text"
        );

        ping(&shell, cx);
        assert!(
            drain_until(&mut visual, &shell, |shell| channel_stands(
                shell, "owner", "pinged"
            )),
            "the command behind the set was served"
        );
        cx.update(|cx| {
            assert!(
                shell.read(cx).pending_dialog.is_none(),
                "the set emitted no input:change: no echo stands"
            );
        });
    }
    // --- the field's keyboard (panel-controls, CTL4) ---

    /// Open a probe window over the shell under the Kit Root, the
    /// production wrap, and paint one frame. The Root's own Tab
    /// traversal is live here, so a Tab claim is proven against it;
    /// the harness binds the field's keys as the boot does.
    fn draw_rail_probe_rooted(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        let probe = cx.update(|cx| {
            bind_panel_input_keys(cx);
            cx.new(|_| RailProbe {
                shell: shell.clone(),
            })
        });
        let window = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| gpui_component::Root::new(probe.clone(), window, cx)),
            )
            .expect("the window opens")
        });
        let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
        draw_a_frame(&mut visual);
        visual
    }

    /// The shell's gate on, and its rail painted once under the Kit
    /// Root.
    fn rail_on_rooted(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        draw_rail_probe_rooted(shell, cx)
    }

    /// A window root that paints one Shell's rail column beside a
    /// column holding one focusable tab stop of its own: the Tab pins'
    /// harness. With the two fields a window's only stops, the Kit
    /// Root's own traversal cycles them and a claim cannot be told
    /// from it; a stop outside the rail is what an unclaimed Tab
    /// reaches.
    struct FieldKeysProbe {
        shell: Entity<Shell>,
        outside: gpui::FocusHandle,
    }

    impl gpui::Render for FieldKeysProbe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let outside = self.outside.clone();
            let column = div()
                .size_full()
                .debug_selector(|| "probe-column".to_string())
                .child(
                    div()
                        .id("probe-outside")
                        .tab_stop(true)
                        .track_focus(&outside)
                        .debug_selector(|| "probe-outside".to_string())
                        .w_full()
                        .h(gpui::px(24.)),
                );
            self.shell.update(cx, |shell, cx| {
                shell.mount_panel_fields(window, cx);
                shell.rail_column(column, cx)
            })
        }
    }

    /// The shell's gate on, and its rail painted once beside an
    /// outside tab stop, under the Kit Root.
    fn field_keys_on_rooted(
        shell: &Entity<Shell>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        let probe = cx.update(|cx| {
            bind_panel_input_keys(cx);
            cx.new(|cx| FieldKeysProbe {
                shell: shell.clone(),
                outside: cx.focus_handle().tab_stop(true),
            })
        });
        let window = cx.update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| gpui_component::Root::new(probe.clone(), window, cx)),
            )
            .expect("the window opens")
        });
        let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
        draw_a_frame(&mut visual);
        visual
    }

    /// The fixtures' second field.
    fn go_key() -> FieldKey {
        FieldKey {
            view: "search".to_owned(),
            field: "go".to_owned(),
        }
    }

    /// Who holds the keyboard: `"q"`, `"go"`, or `"none"` when no
    /// field does. Any other holder, a field twice, or the two at once
    /// is named too, so a pin never mistakes a stranger for a field.
    fn holder(visual: &mut gpui::VisualTestContext, shell: &Entity<Shell>) -> &'static str {
        visual.update(|window, cx| {
            let holds =
                |key: &FieldKey| {
                    shell.read(cx).panel_inputs.get(key).is_some_and(|input| {
                        input.state.read(cx).focus_handle(cx).is_focused(window)
                    })
                };
            let (q, go) = (holds(&field_key()), holds(&go_key()));
            match (q, go, window.focused(cx).is_some()) {
                (true, false, _) => "q",
                (false, true, _) => "go",
                (true, true, _) => "both fields",
                (false, false, true) => "another handle",
                (false, false, false) => "none",
            }
        })
    }

    /// Whether the `search` section paints in the last frame.
    fn section_paints(visual: &mut gpui::VisualTestContext) -> bool {
        visual.debug_bounds("panel-view-search").is_some()
    }

    /// Tab and Shift-Tab move among one view's fields and never out of
    /// the rail (panel-controls): ten rounds either way under the Kit
    /// Root with a tab stop standing outside it, the list wrapping at
    /// its end, and no handle outside the two ever holding the
    /// keyboard.
    #[gpui::test]
    fn tab_and_shift_tab_cycle_a_views_fields_and_never_leave_the_rail(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = field_keys_on_rooted(&shell, cx);
        click_the_field(&mut visual);
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "the click gives the first field the keyboard"
        );
        for round in 1..=10 {
            visual.simulate_keystrokes("tab");
            visual.run_until_parked();
            assert_eq!(
                holder(&mut visual, &shell),
                "go",
                "round {round}: Tab moves to the view's next field"
            );
            visual.simulate_keystrokes("shift-tab");
            visual.run_until_parked();
            assert_eq!(
                holder(&mut visual, &shell),
                "q",
                "round {round}: Shift-Tab moves back"
            );
        }
        visual.simulate_keystrokes("tab");
        visual.run_until_parked();
        visual.simulate_keystrokes("tab");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "the list wraps: Tab from the last field returns to the first"
        );
        visual.simulate_keystrokes("shift-tab");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "go",
            "and Shift-Tab from the first returns to the last"
        );
    }

    /// A view with one field keeps it under Tab (panel-controls).
    #[gpui::test]
    fn a_views_only_field_keeps_the_keyboard_under_tab(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, ASKING_VIEW);
        let mut visual = field_keys_on_rooted(&shell, cx);
        click_the_field(&mut visual);
        assert_eq!(holder(&mut visual, &shell), "q");
        for key in ["tab", "shift-tab"] {
            visual.simulate_keystrokes(key);
            visual.run_until_parked();
            assert_eq!(
                holder(&mut visual, &shell),
                "q",
                "{key} on a view's only field leaves the keyboard there"
            );
        }
    }

    /// Enter leaves the field holding the keyboard and emits one
    /// submit under the Kit Root (panel-controls).
    #[gpui::test]
    fn enter_keeps_the_keyboard_and_emits_one_submit_under_the_kit_root(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_field_owner(cx, &[]);
        let mut visual = rail_on_rooted(&shell, cx);
        click_the_field(&mut visual);
        visual.simulate_input("ab");
        visual.run_until_parked();
        let change = next_echo(&mut visual, &shell, &[]).expect("the keystrokes' echo lands");
        assert_eq!(
            change,
            "element_id kind slot surface value | input:change | q | - | ab"
        );
        press_enter(&mut visual);
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "Enter moves no focus: the field keeps the keyboard"
        );
        assert_eq!(
            next_echo(&mut visual, &shell, std::slice::from_ref(&change)).as_deref(),
            Some("element_id kind slot surface value | input:submit | q | - | ab"),
            "one Enter, one submit"
        );
        ping(&shell, cx);
        assert!(
            drain_until(&mut visual, &shell, |shell| channel_stands(
                shell, "owner", "pinged"
            )),
            "the command behind the Enter was served"
        );
        cx.update(|cx| {
            assert!(
                shell.read(cx).pending_dialog.is_none(),
                "no echo beyond the submit"
            );
        });
    }

    /// Escape leaves no field holding the keyboard, and keeps the text
    /// (panel-controls): a paneless shell has no pane to hand it to,
    /// so the keyboard blurs.
    #[gpui::test]
    fn escape_leaves_no_field_holding_the_keyboard_and_keeps_the_text(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = rail_on_rooted(&shell, cx);
        click_the_field(&mut visual);
        visual.simulate_input("bra");
        visual.run_until_parked();
        assert_eq!(holder(&mut visual, &shell), "q");
        visual.simulate_keystrokes("escape");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "none",
            "Escape hands the keyboard off the rail"
        );
        cx.update(|cx| {
            assert_eq!(
                field_text(shell.read(cx), cx, &field_key()),
                Some("bra".to_owned()),
                "and the text stands"
            );
        });
    }

    /// A focused field whose view stops painting hands the keyboard on
    /// and keeps its text (panel-controls): the rail's gate off between
    /// frames, and a view the section list hides.
    #[gpui::test]
    fn a_focused_field_whose_view_stops_painting_hands_the_keyboard_on_and_keeps_its_text(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = rail_on_rooted(&shell, cx);
        click_the_field(&mut visual);
        visual.simulate_input("bra");
        visual.run_until_parked();
        assert_eq!(holder(&mut visual, &shell), "q");

        // The gate off between frames: the rail leaves.
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
        draw_a_frame(&mut visual);
        assert!(!section_paints(&mut visual), "the rail left");
        assert_eq!(
            holder(&mut visual, &shell),
            "none",
            "the keyboard went with the rail"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
        draw_a_frame(&mut visual);
        assert!(section_paints(&mut visual), "the rail is back");

        // A view the section list hides.
        click_the_field(&mut visual);
        assert_eq!(holder(&mut visual, &shell), "q");
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(Vec::new());
            });
        });
        draw_a_frame(&mut visual);
        assert!(!section_paints(&mut visual), "the list hides the view");
        assert_eq!(
            holder(&mut visual, &shell),
            "none",
            "the keyboard went with the section"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_sections = None));
        draw_a_frame(&mut visual);
        assert!(section_paints(&mut visual), "the section is back");
        cx.update(|cx| {
            assert_eq!(
                field_text(shell.read(cx), cx, &field_key()),
                Some("bra".to_owned()),
                "with its text"
            );
        });
    }
    /// A click anywhere in a field gives it the keyboard
    /// (panel-controls), the Kit frame's padding included: the Kit's
    /// frame tracks a focus handle of its own, so a click on its
    /// padding would leave the field looking focused and taking no
    /// text.
    #[gpui::test]
    fn a_click_on_a_fields_frame_padding_still_gives_the_field_the_keyboard(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view(cx, FIELD_VIEW);
        let mut visual = rail_on(&shell, cx);
        let key = field_key();
        let frame = visual
            .debug_bounds("panel-input-search-q")
            .expect("the field painted");
        let mut typed = String::new();
        for (name, corner) in [
            ("top-left", gpui::point(px(2.), px(2.))),
            (
                "bottom-right",
                gpui::point(frame.size.width - px(2.), frame.size.height - px(2.)),
            ),
            (
                "left edge, mid-height",
                gpui::point(px(2.), frame.size.height / 2.),
            ),
            (
                "right edge, mid-height",
                gpui::point(frame.size.width - px(2.), frame.size.height / 2.),
            ),
        ] {
            visual.simulate_click(
                gpui::point(frame.origin.x + corner.x, frame.origin.y + corner.y),
                gpui::Modifiers::default(),
            );
            visual.run_until_parked();
            assert_eq!(
                holder(&mut visual, &shell),
                "q",
                "a click two pixels in from the {name} gives the field the keyboard"
            );
            visual.simulate_input("a");
            visual.run_until_parked();
            typed.push('a');
            assert_eq!(
                cx.update(|cx| field_text(shell.read(cx), cx, &key)),
                Some(typed.clone()),
                "and the typing lands ({name})"
            );
        }
    }

    // --- the rail's section list (rail-sections, RS2) ---

    /// The user's section list, set.
    fn section_list(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| (*entry).to_owned()).collect()
    }

    /// The text row a laid entry holds: every entry of these pins'
    /// answers is one.
    fn laid_text_row(item: &LaidItem) -> &LaidRow {
        match item {
            LaidItem::Row(row) => row,
            LaidItem::Field(_) | LaidItem::Chip(_) => panic!("the entry is a text row"),
        }
    }

    /// The shell's resolved rail order, read the way the paint and the
    /// log lines read it: over the rail's own rows, handed to `read`.
    fn with_rail_order(shell: &Shell, read: impl FnOnce(&crate::panels::RailOrder<'_>)) {
        let views = shell.panel_rail.rail_views();
        read(&order_rail_sections(
            &views,
            shell.output_channels.sections(),
            shell.config.panel_rail_sections.as_deref(),
        ));
    }

    /// The ordered rail (rail-sections spec): a set list lays exactly
    /// the listed standing sections, in list order, a channel above a
    /// view when the list says so.
    #[gpui::test]
    fn a_set_list_lays_the_rail_in_list_order_with_a_channel_above_a_view(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_enabled = true;
                shell.config.panel_rail_sections = Some(section_list(&[
                    "toolkit/build",
                    "tasks",
                    "toolkit/zz-sentinel",
                ]));
            });
        });
        let mut visual = draw_rail_probe(&shell, cx);
        let root = visual
            .debug_bounds("probe-root")
            .expect("the probe painted");
        let column = visual
            .debug_bounds("probe-column")
            .expect("the column painted");
        let build = visual
            .debug_bounds("output-channel-build")
            .expect("the build section painted");
        let tasks = visual
            .debug_bounds("panel-view-tasks")
            .expect("the view section painted");
        let sentinel = visual
            .debug_bounds("output-channel-zz-sentinel")
            .expect("the sentinel section painted");
        assert!(
            column.size.width < root.size.width,
            "the rail takes its width from the column: {column:?} inside {root:?}"
        );
        let rail_left = column.origin.x + column.size.width;
        for section in [build, tasks, sentinel] {
            assert!(
                section.origin.x >= rail_left,
                "the section stands in the rail, right of the column: {section:?} {column:?}"
            );
        }
        assert!(
            tasks.origin.y >= build.origin.y + build.size.height,
            "the list's order, the channel above the view: {build:?} above {tasks:?}"
        );
        assert!(
            sentinel.origin.y >= tasks.origin.y + tasks.size.height,
            "the list's order, the view above the sentinel: {tasks:?} above {sentinel:?}"
        );
    }

    /// Hiding is on the paint side (rail-sections spec): an unlisted
    /// view paints no section while its seat, its content, and the
    /// ask that refreshes it stand, and an unlisted channel keeps its
    /// lines; listing them again paints them, in list order.
    #[gpui::test]
    fn an_unlisted_view_paints_no_section_and_keeps_its_seat_and_content(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_enabled = true;
                shell.config.panel_rail_sections = Some(section_list(&["toolkit/build"]));
            });
        });
        let mut visual = draw_rail_probe(&shell, cx);
        assert!(
            visual.debug_bounds("output-channel-build").is_some(),
            "the listed channel paints"
        );
        assert!(
            visual.debug_bounds("panel-view-tasks").is_none(),
            "the unlisted view paints no section"
        );
        assert!(
            visual.debug_bounds("output-channel-zz-sentinel").is_none(),
            "the unlisted channel paints no section"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let laid = shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default());
                assert_eq!(
                    laid.len(),
                    1,
                    "the unlisted view keeps its seat and its content: {laid:?}"
                );
                assert_eq!(laid[0].id, "tasks");
                assert_eq!(
                    laid_text_row(&laid[0].rows[0]).runs[0].text,
                    "ship the review",
                    "the content it keeps"
                );
                assert_eq!(
                    shell.panel_rail.due_views(),
                    vec!["tasks".to_owned()],
                    "the ask still names the hidden view"
                );
                // The store takes the line the drain would hand an
                // unlisted channel.
                shell.output_channels.line(
                    "toolkit",
                    OUTPUT_SENTINEL,
                    "a line written while hidden".to_owned(),
                );
                shell.config.panel_rail_sections = Some(section_list(&[
                    "toolkit/zz-sentinel",
                    "tasks",
                    "toolkit/build",
                ]));
            });
        });
        draw_a_frame(&mut visual);
        let sentinel = visual
            .debug_bounds("output-channel-zz-sentinel")
            .expect("listed again, the sentinel paints");
        let tasks = visual
            .debug_bounds("panel-view-tasks")
            .expect("listed again, the view paints");
        let build = visual
            .debug_bounds("output-channel-build")
            .expect("the listed channel paints");
        assert!(
            visual.debug_bounds("output-line-zz-sentinel-0").is_some(),
            "the line written while hidden shows"
        );
        assert!(
            tasks.origin.y >= sentinel.origin.y + sentinel.size.height,
            "the list's order, the sentinel above the view: {sentinel:?} above {tasks:?}"
        );
        assert!(
            build.origin.y >= tasks.origin.y + tasks.size.height,
            "the list's order, the view above the build channel: {tasks:?} above {build:?}"
        );
    }

    /// The gate stands above the list (rail-sections spec): with the
    /// rail off, a set list changes nothing in the composition. The
    /// column is the whole root and no section paints.
    #[gpui::test]
    fn with_the_rail_off_a_set_list_changes_nothing_in_the_composition(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["toolkit/zz-sentinel", "tasks"]));
            });
        });
        let mut visual = draw_rail_probe(&shell, cx);
        let root = visual
            .debug_bounds("probe-root")
            .expect("the probe painted");
        let column = visual
            .debug_bounds("probe-column")
            .expect("the column painted");
        assert_eq!(
            column, root,
            "gate off: the column comes back as the whole root, whatever the list says"
        );
        for selector in [
            "panel-view-tasks",
            "output-channel-build",
            "output-channel-zz-sentinel",
        ] {
            assert!(
                visual.debug_bounds(selector).is_none(),
                "no section paints: {selector}"
            );
        }
    }

    /// A listed view that stands without content paints nothing and
    /// sits in neither gap list (rail-sections spec): the registry
    /// says what stands, never the laid sections, so a nil answer
    /// hides a section for a round without a line.
    #[gpui::test]
    fn a_listed_view_without_content_paints_nothing_and_sits_in_neither_gap_list(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_plugins(
            &[(
                "toolkit",
                "local asked = false\n\
                 d.panel_view('quiet', { container = 'right-rail', title = 'Quiet' }, function()\n\
                   if asked then return nil end\n\
                   asked = true\n\
                   return { rows = { { text = 'once' } } }\n\
                 end)\n\
                 d.output('zz-sentinel')",
            )],
            cx,
        );
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the sentinel's open lands once the load ran"
        );
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.panel_views.iter().any(|view| view.id == "quiet")
            }),
            "the registry's report lands"
        );
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .any(|section| section.id == "quiet")
            }),
            "the first answer lands, with its row"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_enabled = true;
                shell.config.panel_rail_sections = Some(section_list(&["quiet"]));
            });
        });
        let mut visual = draw_rail_probe(&shell, cx);
        assert!(
            visual.debug_bounds("panel-view-quiet").is_some(),
            "the listed view paints while it has content"
        );
        // The second ask rides the status-refresh pull, so no real
        // interval has to pass; the surface is shown first, as a
        // re-ask needs it (panel-bands ruling 20).
        show_the_surface(&shell, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.note_dirty();
                shell.panel_ask_tick();
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .all(|section| section.id != "quiet")
            }),
            "the nil answer lands: the content is gone"
        );
        draw_a_frame(&mut visual);
        assert!(
            visual.debug_bounds("panel-view-quiet").is_none(),
            "a listed view with no content paints nothing"
        );
        cx.update(|cx| {
            with_rail_order(shell.read(cx), |order| {
                assert_eq!(
                    order.sections,
                    [RailSectionRef::View("quiet")],
                    "the registry lists the view, so it stands"
                );
                assert!(
                    order.absent.is_empty() && order.repeated.is_empty(),
                    "and it sits in neither gap list: {order:?}"
                );
                assert_eq!(
                    order.hidden,
                    ["toolkit/zz-sentinel"],
                    "the unlisted channel alone is hidden"
                );
            });
        });
    }

    // --- the rail's two gap lines (rail-sections, RS3) ---

    /// The latch (rail-sections spec): before the registry's first
    /// report lands nothing is said, whatever the list names, because
    /// the tick loop starts before the plugin host has loaded. Once
    /// the registry has reported, the same set says its lines.
    #[gpui::test]
    fn a_set_list_says_nothing_until_the_registry_reports(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_plugins(
            &[(
                "toolkit",
                "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 d.output('zz-sentinel')",
            )],
            cx,
        );
        // Nothing has been drained, so the registry's report cannot
        // have reached the shell.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["toolkit/build", "ghost"]));
                assert!(
                    shell.panel_views.is_empty(),
                    "the registry has not reported"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "no line before the registry's first report"
                );
            });
        });
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the channel's events land once the load ran"
        );
        assert!(
            drain_until(cx, &shell, |shell| {
                shell.panel_views.iter().any(|view| view.id == "tasks")
            }),
            "the registry's report lands"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the report latched, and the gaps are news"
                );
            });
        });
    }

    /// A listed id nothing stands behind costs one line, and a
    /// standing section the list leaves out costs one line beside it
    /// (rail-sections spec): both on the first evaluation, in that
    /// order, and neither again.
    #[gpui::test]
    fn a_listed_id_nothing_stands_behind_costs_one_line_and_no_second(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["toolkit/build", "ghost"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the not standing line, then the not listed line"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "the next evaluation is quiet"
                );
            });
        });
    }

    /// The hidden set follows the live state (rail-sections spec): a
    /// channel opening unlisted says the longer list once, and a sweep
    /// that empties the set says nothing but stores it, so the next
    /// unlisted opening is news again.
    #[gpui::test]
    fn a_channel_opening_unlisted_is_named_once_and_a_sweep_updates_the_set(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["tasks"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/build\", \"toolkit/zz-sentinel\"]"],
                    "the two unlisted channels, in creation order"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy"),
                    vec!["dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()],
                    "the opening says its own line"
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/build\", \"toolkit/zz-sentinel\", \"toolkit/deploy\"]"],
                    "the longer list is said once"
                );
                assert!(shell.note_rail_sections().is_empty());
                // Every plugin left the scan (the sweep pin's shape):
                // the channels go, and the hidden set with them.
                shell.plugin_manifests.clear();
                assert_eq!(
                    shell.sweep_output_channels().as_deref(),
                    Some("dropterm: plugins: 3 output channels swept: their plugins left the scan"),
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "a gap that empties is stored, never said"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy"),
                    vec!["dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()],
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/deploy\"]"],
                    "the emptied set was stored: the one channel back is news again"
                );
            });
        });
    }

    /// A list that arrives through the config echo lands in the running
    /// config and says its lines once (rail-sections spec): the first
    /// evaluation after the reload says them, and the same reload again
    /// says nothing.
    #[gpui::test]
    fn a_reloaded_list_lands_and_says_its_lines_once(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let shell = shell_with_a_view_and_a_channel(cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(
                    shell.config.panel_rail_sections.is_none(),
                    "the list is unset"
                );
                assert!(shell.note_rail_sections().is_empty(), "and quiet");
            });
        });
        let store = ScratchDir::new("rail-sections-reload");
        let config = DropTermConfig {
            panel_rail_enabled: true,
            panel_rail_sections: Some(section_list(&["toolkit/build", "ghost"])),
            ..DropTermConfig::default()
        };
        dropterm::core::config::store::save_atomic(&store.0.join("config.ron"), &config)
            .expect("the editor saves the list");

        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.apply_config_reload(&store.0, &mut Vec::new());
            });
        });
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.config.panel_rail_sections.as_deref(),
                    Some(section_list(&["toolkit/build", "ghost"]).as_slice()),
                    "the list lands in the running config"
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "said once, on the evaluation after the reload"
                );
                assert!(shell.note_rail_sections().is_empty(), "and not again");
            });
        });

        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.apply_config_reload(&store.0, &mut Vec::new());
            });
        });
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "the same reload says nothing"
                );
            });
        });
    }

    // --- the walk fixture, verified headlessly (rail-sections) ---

    /// The owner's walk fixture: one plugin, `rail-walk`, that
    /// activates at startup (a manifest's empty `activation` is lazy,
    /// and the view and both channels must stand at launch). It
    /// registers the view `tasks` with two rows, opens the channels
    /// `build` and `test`, and prints `press` with the row's
    /// `element_id` on a `slot-event`. Both consts are the walk
    /// handoff's files, byte for byte.
    const RAIL_WALK_MANIFEST: &str = r#"{ "name": "Rail walk", "activation": ["on_startup"] }"#;

    const RAIL_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
\n\
d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
  return { rows = { { text = 'ship the review' }, { text = 'walk the rows' } } }\n\
end)\n\
\n\
local build = d.output('build')\n\
build:line('compile started')\n\
local test = d.output('test')\n\
test:line('42 passed')\n\
\n\
d.on('slot-event', function(p)\n\
  if p.slot == 'tasks' then print('press', p.element_id) end\n\
end)";

    /// A Shell over the walk fixture with its load landed whole: both
    /// channels open, the registry reported, and the view's answer in.
    fn shell_over_rail_walk(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
        let dir = ScratchDir::new("rail-walk");
        let plugins = dir.0.join("plugins");
        let plugin = plugins.join("rail-walk");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.json"), RAIL_WALK_MANIFEST)
            .expect("the manifest writes");
        std::fs::write(plugin.join("plugin.lua"), RAIL_WALK_SCRIPT).expect("the script writes");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                output_lines(shell, "rail-walk", "test").is_some()
                    && shell.panel_views.iter().any(|view| view.id == "tasks")
            }),
            "the load lands: both channels open and the registry reports"
        );
        // The view's content comes from the host's ask, which the
        // paneless shell has no pump to send.
        cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
        assert!(
            drain_until(cx, &shell, |shell| {
                shell
                    .panel_rail
                    .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                    .iter()
                    .any(|section| section.id == "tasks")
            }),
            "the view's answer lands"
        );
        shell
    }

    /// The walk's two rows, headless, over the exact files the handoff
    /// shows (rail-sections spec). Row 1: the list lays `build` above
    /// `tasks` with no `test`, the hidden line is said once, and a
    /// press of the second row reaches the fixture's own handler. Row
    /// 2: the hand-edited list lands through the config echo, repaints
    /// the probe with `tasks` above `test`, and says its two lines
    /// once. Only the walk shows the real screen, the pointer, the
    /// watcher's signal, and the real log.
    #[gpui::test]
    fn the_walk_fixture_orders_the_rail_and_applies_a_hand_edited_list(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(gpui_component::init);
        let shell = shell_over_rail_walk(cx);

        // Row 1: the list orders and hides.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_enabled = true;
                shell.config.panel_rail_sections =
                    Some(section_list(&["rail-walk/build", "tasks"]));
            });
        });
        let mut visual = draw_rail_probe(&shell, cx);
        let build = visual
            .debug_bounds("output-channel-build")
            .expect("the build section painted");
        let tasks = visual
            .debug_bounds("panel-view-tasks")
            .expect("the view section painted");
        assert!(
            tasks.origin.y >= build.origin.y + build.size.height,
            "build above Tasks: {build:?} above {tasks:?}"
        );
        assert!(
            visual.debug_bounds("output-channel-test").is_none(),
            "no test section"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"rail-walk/test\"]"],
                    "the one hidden line"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "and no second"
                );
            });
        });
        // The second row is the section's last child and the section
        // carries no padding, so a click just inside the section's
        // bottom edge lands on that row.
        visual.simulate_click(
            gpui::point(
                tasks.origin.x + px(10.),
                tasks.origin.y + tasks.size.height - px(4.),
            ),
            gpui::Modifiers::default(),
        );
        let lines = shell_lua_lines_until(&shell, &mut visual, |line| line.contains("press"));
        assert!(
            lines.iter().any(|line| line.contains("press\t1")),
            "the press reaches the fixture's own handler with the second row's id: {lines:?}"
        );

        // Row 2: a hand-edited list, landed through the config echo.
        let store = ScratchDir::new("rail-walk-reload");
        let config = DropTermConfig {
            panel_rail_enabled: true,
            panel_rail_sections: Some(section_list(&["tasks", "rail-walk/test", "ghost"])),
            ..DropTermConfig::default()
        };
        dropterm::core::config::store::save_atomic(&store.0.join("config.ron"), &config)
            .expect("the editor saves the list");
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.apply_config_reload(&store.0, &mut Vec::new());
            });
        });
        draw_a_frame(&mut visual);
        let tasks = visual
            .debug_bounds("panel-view-tasks")
            .expect("the view section painted");
        let test = visual
            .debug_bounds("output-channel-test")
            .expect("the test section painted");
        assert!(
            test.origin.y >= tasks.origin.y + tasks.size.height,
            "Tasks above test: {tasks:?} above {test:?}"
        );
        assert!(
            visual.debug_bounds("output-channel-build").is_none(),
            "build is gone"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"rail-walk/build\"]",
                    ],
                    "the two lines, once"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "and not again"
                );
            });
        });
    }

    /// A channel opening while the rail is off costs one notice per
    /// session: the section stands where nothing shows it.
    #[gpui::test]
    fn a_channel_opening_with_the_rail_off_says_so_once_a_session(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let dir = ScratchDir::new("output-rail-off");
        let plugins = dir.0.join("plugins");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins, cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(!shell.config.panel_rail_enabled, "the gate stands off");
                assert_eq!(
                    shell.open_output_channel("toolkit", "build"),
                    vec![
                        "dropterm: plugins: output channel 'build' opened by 'toolkit'".to_owned(),
                        "dropterm: plugins: output channels are not visible: the rail is off (panel_rail_enabled)".to_owned(),
                    ],
                    "the creation line, then the notice"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy"),
                    vec![
                        "dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()
                    ],
                    "the next creation says its line; the notice is spent"
                );
                assert!(
                    shell.open_output_channel("toolkit", "build").is_empty(),
                    "a standing seat costs nothing"
                );
            });
        });
    }

    /// The rescan sweeps the channels of a plugin that left the scan —
    /// the survivor keeps its seat and lines — and says so in one line
    /// when any dropped.
    #[gpui::test]
    fn a_rescan_sweeps_the_channels_of_a_plugin_that_left(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, plugins) = shell_over_output_plugins(
            &[
                ("a", "local log = d.output('a-log')\nlog:line('a wrote')"),
                (
                    "b",
                    "local log = d.output('b-log')\n\
                     log:line('b wrote')\n\
                     d.output('zz-sentinel')",
                ),
            ],
            cx,
        );
        assert!(
            drain_until(cx, &shell, sentinel_stands),
            "the channels land once the loads ran"
        );
        cx.update(|cx| {
            assert_eq!(
                output_seats(shell.read(cx)),
                vec![
                    ("a".to_owned(), "a-log".to_owned()),
                    ("b".to_owned(), "b-log".to_owned()),
                    ("b".to_owned(), OUTPUT_SENTINEL.to_owned())
                ]
            );
        });
        std::fs::remove_dir_all(plugins.join("b")).expect("b leaves the plugins dir");
        cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert_eq!(
                output_seats(shell),
                vec![("a".to_owned(), "a-log".to_owned())],
                "b's two channels left with b; a's stands"
            );
            assert_eq!(
                output_lines(shell, "a", "a-log"),
                Some(vec!["a wrote".to_owned()]),
                "the survivor keeps its lines"
            );
        });
        // The line a sweep costs, by the count of channels it took.
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.plugin_manifests.clear();
                shell.open_output_channel("a", "deploy");
                assert_eq!(
                    shell.sweep_output_channels().as_deref(),
                    Some("dropterm: plugins: 2 output channels swept: their plugins left the scan"),
                    "a's two channels, one line"
                );
                assert!(
                    shell.sweep_output_channels().is_none(),
                    "a sweep with nothing to drop is quiet"
                );
            });
        });
    }

    // --- the walk fixture, verified headlessly (output-channels) ---

    /// The owner's walk fixture: one plugin, `walk`, that activates at
    /// startup (a manifest's empty `activation` is lazy, and the
    /// channel must open at launch), opens `build` as it loads, writes
    /// two lines, and registers the commands `deploy` (opens `deploy`,
    /// writes a line) and `reset` (clears `deploy`).
    const OUTPUT_WALK_MANIFEST: &str = r#"{ "name": "Output walk",
  "commands": [
    { "id": "deploy", "description": "Output walk: deploy" },
    { "id": "reset", "description": "Output walk: reset" }
  ],
  "activation": ["on_startup"] }"#;

    const OUTPUT_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
local build = d.output('build')\n\
build:line('compile started')\n\
build:line('compile done in 12.4s')\n\
d.command('deploy', 'Output walk: deploy', function()\n\
  local log = d.output('deploy')\n\
  log:line('deploying')\n\
end)\n\
d.command('reset', 'Output walk: reset', function()\n\
  d.output('deploy'):clear()\n\
end)";

    /// A Shell over the walk fixture, its load under way on the host's
    /// own thread.
    fn shell_over_output_walk(
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<Shell>, std::path::PathBuf) {
        let dir = ScratchDir::new("output-walk");
        let plugins = dir.0.join("plugins");
        let plugin = plugins.join("walk");
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.json"), OUTPUT_WALK_MANIFEST)
            .expect("the manifest writes");
        std::fs::write(plugin.join("plugin.lua"), OUTPUT_WALK_SCRIPT).expect("the script writes");
        keep_scratch(dir);
        let shell = shell_over_plugins(plugins.clone(), cx);
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: "wake".to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
        (shell, plugins)
    }

    /// The walk fixture's load-time lines, as the store holds them.
    fn build_lines(shell: &Shell) -> Option<Vec<String>> {
        output_lines(shell, "walk", "build")
    }

    /// Press one of the walk fixture's commands.
    fn press_output_command(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, name: &str) {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: name.to_owned(),
                        tab: 1,
                    });
            });
        });
    }

    /// Lines written before a hot reload are still there after it (the
    /// spec's success criterion 3). The reload re-creates the
    /// interpreter and the script runs again as it loads, so its
    /// load-time lines append below the ones that survived; the rescan
    /// that rides a watcher reload sweeps nothing, the plugin standing.
    #[gpui::test]
    fn channel_lines_survive_an_interpreter_reload(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_walk(cx);
        assert!(
            drain_until(cx, &shell, |shell| {
                build_lines(shell).is_some_and(|lines| lines.len() == 2)
            }),
            "the load writes its two lines"
        );
        cx.update(|cx| {
            assert_eq!(
                build_lines(shell.read(cx)),
                Some(vec![
                    "compile started".to_owned(),
                    "compile done in 12.4s".to_owned()
                ])
            );
        });
        // The watcher's reload, both halves: the host re-creates the
        // interpreter, the shell rescans.
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Reload);
                shell.rescan_manifests(cx);
            });
        });
        assert!(
            drain_until(cx, &shell, |shell| {
                build_lines(shell).is_some_and(|lines| lines.len() == 4)
            }),
            "the reloaded script's lines land"
        );
        cx.update(|cx| {
            let lines = build_lines(shell.read(cx)).expect("the channel stands");
            assert_eq!(
                lines,
                vec![
                    "compile started".to_owned(),
                    "compile done in 12.4s".to_owned(),
                    "compile started".to_owned(),
                    "compile done in 12.4s".to_owned()
                ],
                "the first two never left; the reloaded script's own two follow them"
            );
        });
    }

    /// A channel opened inside a command handler reaches the store as
    /// its own section, and a later handler's `clear()` empties it
    /// without closing it (the handler's half of the spec's success
    /// criterion 2, and the walk's second row).
    #[gpui::test]
    fn a_handlers_channel_reaches_the_store_and_a_handler_clears_it(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let (shell, _plugins) = shell_over_output_walk(cx);
        assert!(
            drain_until(cx, &shell, |shell| {
                build_lines(shell).is_some_and(|lines| lines.len() == 2)
            }),
            "the load lands"
        );
        assert!(
            cx.update(|cx| output_lines(shell.read(cx), "walk", "deploy").is_none()),
            "no deploy channel before the command runs"
        );
        press_output_command(&shell, cx, "deploy");
        assert!(
            drain_until(cx, &shell, |shell| {
                output_lines(shell, "walk", "deploy").is_some_and(|lines| lines == ["deploying"])
            }),
            "the handler's channel opens with its line"
        );
        press_output_command(&shell, cx, "reset");
        assert!(
            drain_until(cx, &shell, |shell| {
                output_lines(shell, "walk", "deploy").is_some_and(|lines| lines.is_empty())
            }),
            "the handler's clear empties the channel"
        );
        cx.update(|cx| {
            assert_eq!(
                output_seats(shell.read(cx)),
                vec![
                    ("walk".to_owned(), "build".to_owned()),
                    ("walk".to_owned(), "deploy".to_owned())
                ],
                "a clear is not a close"
            );
        });
    }

    // --- the offered profiles on the Plugins page (profile-contrib PR3) ---

    /// The docs' example manifest (docs/plugins.md, "Profiles"):
    /// `Ops helpers` offering `web-prod`.
    const OFFER_MANIFEST: &str = r#"{ "name": "Ops helpers", "profiles": [
        { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod",
          "env": { "TERM": "xterm-256color" } } ] }"#;

    /// The profile the example offer adds: every declared field, and
    /// nothing the declaration did not carry.
    fn offered_profile() -> dropterm::core::profile::Profile {
        dropterm::core::profile::Profile {
            name: "web-prod".to_owned(),
            command: "ssh web-prod".to_owned(),
            cwd: None,
            color_scheme: None,
            env: Some(std::collections::BTreeMap::from([(
                "TERM".to_owned(),
                "xterm-256color".to_owned(),
            )])),
            font_size: None,
            scrollback_lines: None,
            input_mode: None,
        }
    }

    /// The scan of one plugins dir built from `(id, manifest)` pairs.
    fn scan_of_plugins(
        tag: &str,
        manifests: &[(&str, &str)],
    ) -> Vec<dropterm::core::plugins_manifest::ScannedPlugin> {
        let dir = ScratchDir::new(tag);
        for (id, manifest) in manifests {
            let plugin = dir.0.join(id);
            std::fs::create_dir_all(&plugin).expect("plugin dir");
            std::fs::write(plugin.join("plugin.json"), manifest).expect("write manifest");
        }
        dropterm::core::plugins_manifest::scan(&dir.0).plugins
    }

    /// The Plugins page of a settings window over a shell whose scan
    /// holds `manifests` and whose profile list is `profiles`, drawn
    /// once — the offered-profile cards' render pins.
    fn plugins_page_over(
        cx: &mut gpui::TestAppContext,
        manifests: Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
        profiles: Vec<dropterm::core::profile::Profile>,
    ) -> (Entity<Shell>, gpui::VisualTestContext) {
        let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
        cx.update(|_, cx| register_settings_close_watcher(cx, &shell));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_window, cx| {
            shell.update(cx, |shell, cx| {
                shell.plugin_manifests = manifests;
                shell.config.profiles = profiles;
                cx.notify();
            });
        });
        cx.update(|_, cx| {
            Shell::open_settings_window(
                &shell,
                dropterm::core::settings::SettingsPage::Plugins,
                cx,
            );
        });
        cx.run_until_parked();
        let handle = cx.update(|_, cx| shell.read(cx).settings_window);
        let mut page =
            gpui::VisualTestContext::from_window(handle.expect("the settings window"), cx);
        draw_a_frame(&mut page);
        (shell, page)
    }

    /// Every hook that must not draw, each resolving to nothing.
    fn assert_no_hook(page: &mut gpui::VisualTestContext, hooks: &[&'static str], because: &str) {
        for hook in hooks {
            assert!(
                page.debug_bounds(hook).is_none(),
                "{hook} rendered: {because}"
            );
        }
    }

    #[gpui::test]
    fn an_addable_offer_renders_its_command_and_the_add_button(cx: &mut gpui::TestAppContext) {
        // The offer is a thing the user reads before anything runs:
        // the card names it, carries the command and each declared
        // line, and offers the one button that makes it the user's.
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-addable", &[("ops", OFFER_MANIFEST)]),
            vec![],
        );
        for hook in [
            "plugin-offers-ops",
            "plugin-offer-ops-web-prod",
            "plugin-offer-name-ops-web-prod",
            "plugin-offer-command-ops-web-prod",
            "plugin-offer-env-ops-web-prod-TERM",
            "plugin-offer-add-ops-web-prod",
        ] {
            page.debug_bounds(hook).expect(hook);
        }
        assert_no_hook(
            &mut page,
            &[
                "plugin-offer-cwd-ops-web-prod",
                "plugin-offer-added-ops-web-prod",
                "plugin-offer-update-ops-web-prod",
                "plugin-offer-update-hint-ops-web-prod",
                "plugin-offer-refused-ops-web-prod",
            ],
            "an addable offer carries Add alone, and no line it did not declare",
        );
    }

    #[gpui::test]
    fn an_added_offer_renders_its_label_and_no_button(cx: &mut gpui::TestAppContext) {
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-added", &[("ops", OFFER_MANIFEST)]),
            vec![offered_profile()],
        );
        page.debug_bounds("plugin-offer-added-ops-web-prod")
            .expect("the Added label");
        assert_no_hook(
            &mut page,
            &[
                "plugin-offer-add-ops-web-prod",
                "plugin-offer-update-ops-web-prod",
                "plugin-offer-update-hint-ops-web-prod",
                "plugin-offer-refused-ops-web-prod",
            ],
            "an added offer carries no button",
        );
    }

    #[gpui::test]
    fn an_update_available_offer_renders_update_and_the_hint_naming_the_profile(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut theirs = offered_profile();
        theirs.command = "ssh web-prod-old".to_owned();
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-update", &[("ops", OFFER_MANIFEST)]),
            vec![theirs],
        );
        page.debug_bounds("plugin-offer-update-ops-web-prod")
            .expect("the Update button");
        page.debug_bounds("plugin-offer-update-hint-ops-web-prod")
            .expect("the hint");
        assert_no_hook(
            &mut page,
            &[
                "plugin-offer-add-ops-web-prod",
                "plugin-offer-added-ops-web-prod",
                "plugin-offer-refused-ops-web-prod",
            ],
            "an update carries Update alone",
        );
    }

    #[gpui::test]
    fn a_refused_offer_renders_its_reason_and_no_button(cx: &mut gpui::TestAppContext) {
        // The form's planner rejects the declaration (a font size
        // outside the band): the card shows why and offers nothing.
        let refusing = r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
            "command": "ssh web-prod", "font-size": 40 } ] }"#;
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-refused", &[("ops", refusing)]),
            vec![],
        );
        page.debug_bounds("plugin-offer-refused-ops-web-prod")
            .expect("the refusal's reason");
        assert_no_hook(
            &mut page,
            &[
                "plugin-offer-add-ops-web-prod",
                "plugin-offer-added-ops-web-prod",
                "plugin-offer-update-ops-web-prod",
                "plugin-offer-update-hint-ops-web-prod",
            ],
            "a refused offer carries no button",
        );
    }

    #[gpui::test]
    fn a_plugin_that_only_offers_renders_a_card_and_no_empty_state(cx: &mut gpui::TestAppContext) {
        // The spec's assumption 8, on the page: offers and no settings
        // rows still make a card, and the page is not the empty state.
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-only", &[("ops", OFFER_MANIFEST)]),
            vec![],
        );
        page.debug_bounds("plugin-offers-ops")
            .expect("the Offered profiles block");
        page.debug_bounds("plugin-offer-ops-web-prod")
            .expect("the card");
        assert_no_hook(&mut page, &["plugins-empty"], "a plugin with only offers");
    }

    #[gpui::test]
    fn an_offer_with_a_working_directory_renders_it(cx: &mut gpui::TestAppContext) {
        let with_cwd = r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
            "command": "ssh web-prod", "cwd": "/srv/web" } ] }"#;
        let (_shell, mut page) =
            plugins_page_over(cx, scan_of_plugins("pr-cwd", &[("ops", with_cwd)]), vec![]);
        page.debug_bounds("plugin-offer-cwd-ops-web-prod")
            .expect("the working directory");
    }

    #[gpui::test]
    fn a_long_command_wraps_inside_its_card(cx: &mut gpui::TestAppContext) {
        // The command is on the card in full, always: a long one wraps
        // to taller rows inside the card instead of truncating or
        // running past it — whether it is many arguments or one
        // unbroken token that offers no break. All three sit on one
        // page so their bounds compare.
        let three = format!(
            r#"{{ "profiles": [
                {{ "id": "short", "name": "short", "command": "htop" }},
                {{ "id": "long", "name": "long", "command": "ssh {}" }},
                {{ "id": "token", "name": "token", "command": "{}end" }}
            ] }}"#,
            "argument ".repeat(40).trim_end(),
            "t".repeat(240)
        );
        let (_shell, mut page) =
            plugins_page_over(cx, scan_of_plugins("pr-long", &[("ops", &three)]), vec![]);
        let short = page
            .debug_bounds("plugin-offer-command-ops-short")
            .expect("the short command line");
        let long_card = page
            .debug_bounds("plugin-offer-ops-long")
            .expect("the long offer's card");
        let long = page
            .debug_bounds("plugin-offer-command-ops-long")
            .expect("the long command line");
        let token_card = page
            .debug_bounds("plugin-offer-ops-token")
            .expect("the token offer's card");
        let token = page
            .debug_bounds("plugin-offer-command-ops-token")
            .expect("the token command line");
        for (what, command, card) in [
            ("many arguments", long, long_card),
            ("one unbroken token", token, token_card),
        ] {
            assert!(
                command.origin.x + command.size.width <= card.origin.x + card.size.width,
                "{what}: the command stays inside its card: {command:?} in {card:?}"
            );
            assert!(
                command.size.height > short.size.height,
                "{what}: a long command wraps to taller rows: {command:?} vs {short:?}"
            );
        }
    }

    #[gpui::test]
    fn the_page_reads_the_live_list_on_every_render(cx: &mut gpui::TestAppContext) {
        // The config echo's effect on the cards. The echo's own reload
        // (`drain_config_changes`) reads the real store and is not
        // driven here; one line later it assigns the shell's list, and
        // that assignment is what this pin gives it. The page holds no
        // status of its own, so its next frame reads the new list.
        let (shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-echo", &[("ops", OFFER_MANIFEST)]),
            vec![],
        );
        page.debug_bounds("plugin-offer-add-ops-web-prod")
            .expect("addable against the empty list");
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.config.profiles = vec![offered_profile()];
                cx.notify();
            });
        });
        cx.run_until_parked();
        draw_a_frame(&mut page);
        page.debug_bounds("plugin-offer-added-ops-web-prod")
            .expect("added against the echoed list");
        assert_no_hook(
            &mut page,
            &["plugin-offer-add-ops-web-prod"],
            "the echoed list moved the card past Add",
        );
    }

    /// A plugin declaring one settings row and no profile.
    const ROWS_ONLY_MANIFEST: &str = r#"{ "settings": [
        { "key": "enabled", "type": "boolean", "label": "Enabled" } ] }"#;

    #[gpui::test]
    fn the_trust_sentence_stands_above_the_first_offer_and_only_when_one_does(
        cx: &mut gpui::TestAppContext,
    ) {
        // The chunk's placement: above the first offer on the page, not
        // at the page's top — a plugin with rows but no offers stands
        // first here, and the sentence comes after it, before the card
        // it warns about.
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins(
                "pr-trust",
                &[("loud", ROWS_ONLY_MANIFEST), ("ops", OFFER_MANIFEST)],
            ),
            vec![],
        );
        let rows_group = page
            .debug_bounds("plugin-group-loud")
            .expect("the rows-only plugin's heading");
        let trust = page
            .debug_bounds("plugin-offers-trust")
            .expect("the trust sentence");
        let card = page
            .debug_bounds("plugin-offer-ops-web-prod")
            .expect("the first offer's card");
        assert!(
            rows_group.origin.y + rows_group.size.height <= trust.origin.y,
            "the sentence follows the rows-only plugin: {rows_group:?} then {trust:?}"
        );
        assert!(
            trust.origin.y + trust.size.height <= card.origin.y,
            "the sentence stands above the first offer: {trust:?} over {card:?}"
        );

        // Rows and no offer anywhere: no sentence.
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins("pr-trust-rows", &[("loud", ROWS_ONLY_MANIFEST)]),
            vec![],
        );
        page.debug_bounds("plugin-group-loud")
            .expect("the rows render");
        assert_no_hook(
            &mut page,
            &["plugin-offers-trust"],
            "a page with no offer carries no trust sentence",
        );

        // Nothing declared: the empty state, and no sentence.
        let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
        page.debug_bounds("plugins-empty").expect("the empty state");
        assert_no_hook(
            &mut page,
            &["plugin-offers-trust"],
            "the empty page carries no trust sentence",
        );
    }

    /// A plugin declaring the `clipboard-watch` permission and
    /// nothing else: no settings row, no profile.
    const PERMISSION_ONLY_MANIFEST: &str = r#"{ "permissions": ["clipboard-watch"] }"#;

    #[gpui::test]
    fn a_permission_only_plugin_renders_its_card_and_its_line(cx: &mut gpui::TestAppContext) {
        // The user is shown the ask: a plugin that declares only a
        // permission still gets a card, and the card says what it
        // asked for, under its name. A plugin with rows and no
        // permission carries no permission line.
        let (_shell, mut page) = plugins_page_over(
            cx,
            scan_of_plugins(
                "pr-permission",
                &[
                    ("clip", PERMISSION_ONLY_MANIFEST),
                    ("loud", ROWS_ONLY_MANIFEST),
                ],
            ),
            vec![],
        );
        let name = page.debug_bounds("plugin-group-clip").expect("the card");
        let line = page
            .debug_bounds("plugin-permission-clip-clipboard-watch")
            .expect("the permission's line");
        assert!(
            name.origin.y + name.size.height <= line.origin.y,
            "the line stands under the plugin's name: {name:?} then {line:?}"
        );
        page.debug_bounds("plugin-group-loud")
            .expect("the rows-only plugin's card");
        assert_no_hook(
            &mut page,
            &["plugin-permission-loud-clipboard-watch", "plugins-empty"],
            "a plugin with rows and no permission carries no permission line, and a page \
             with a permission is not the empty state",
        );

        // Nothing declared: still the empty state. Its lead's sentence
        // is pinned as text in settings.rs.
        let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
        page.debug_bounds("plugins-empty").expect("the empty state");
    }

    /// The spec's Never-entry, against the source the way the nav
    /// click's pin is: the accept gesture plans through the core
    /// against the live scan and list before anything else, and it
    /// writes through `Shell::write_profile` and through nothing else
    /// — the form's Save's two calls, no persist, no store path, no
    /// second write path.
    #[test]
    fn the_offer_accept_writes_through_write_profile_alone() {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
                .expect("the shell source beside the crate root");
        let start = source
            .find("fn profile_offer_accept(")
            .expect("the gesture beside its doc");
        let end = start
            + source[start..]
                .find("\n    }\n")
                .expect("the gesture's closing brace");
        let body = &source[start..end];
        let planned_at = body
            .find("offer_plan(")
            .expect("the gesture plans through the core");
        let first_write = body
            .find("self.write_profile(")
            .expect("the gesture writes through the one profile write path");
        assert!(
            planned_at < first_write,
            "the plan against the live list comes before any write:\n{body}"
        );
        assert_eq!(
            body.matches("self.write_profile(").count(),
            2,
            "the form's Save's two calls, and no third:\n{body}"
        );
        for other in ["store_dir", ".persist(", "write_settings", "store::save"] {
            assert!(
                !body.contains(other),
                "the gesture must write through `Shell::write_profile` alone; found {other}:\n{body}"
            );
        }
    }
}
