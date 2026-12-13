// SPDX-License-Identifier: GPL-3.0-only

//! The app shell: the surface lifecycle's app-side glue. The
//! decision layer ([`dropterm::core::surface_lifecycle::SurfaceMachine`])
//! runs unchanged from core, and this shell drives it with the dbus
//! verbs, feeds it the measuring window's granted bounds, and applies
//! the [`GpuiExecutor`](crate::executor::GpuiExecutor)'s actions
//! against live windows.
//!
//! The coexistence seam stays as built: the dbus drainer forwards
//! verbs into a queue this shell drains on its 100 ms tick (the
//! drainer cannot touch this context), and the shell publishes its
//! machine phase for the drainer's served-state mirror.

use std::cell::Cell;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{App, Bounds, Context, Entity, Pixels, Window, prelude::*};

use dropterm::core::config::DropTermConfig;
use dropterm::core::dbus_state::{Placement, SurfacePhase};
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use dropterm::core::intent::{ExclusiveZone, KeyboardHold};
use dropterm::core::lua_host::{PanelSeat, TabScopes};
use dropterm::core::profile::{PluginScope, plugin_scope};
use dropterm::core::shell_extension;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use dropterm::core::surface_lifecycle::shown_keyboard_mode;
use dropterm::core::surface_lifecycle::{SurfaceInputs, SurfaceMachine, SurfaceState};
use dropterm::core::tabs::TabId;
use dropterm::core::transport::Verdict;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use notify::Watcher as _;

use crate::band::ChipKey;
use crate::cli;
// The shell's executor and action list, cfg-picked per backend: the
// layer-shell translation on Linux, the PopUp translation on mac.
// One name each (`ShellExecutor`, `Action`) so the field, the pump
// and the queues below stay shared; only the executor's construction
// and the apply split by target.
#[cfg(target_os = "macos")]
use crate::executor::popup::{Action, PopUpExecutor as ShellExecutor};
#[cfg(target_os = "windows")]
use crate::executor::popup::{Action, PopUpExecutor as ShellExecutor};
#[cfg(target_os = "linux")]
use crate::executor::{Action, GpuiExecutor as ShellExecutor};
use crate::panels::{
    BandSet, FieldKey, FloatingPanels, OutputChannels, PanelContainer, PanelFields, PanelRail,
    PanelRegistry, RailDrag, RailSectionNotices,
};
use crate::tab_bar;
use crate::terminal::view::{self, TerminalPane};
use resize::resize_probe;

mod appearance;

#[cfg(target_os = "linux")]
pub use appearance::apply_kit_theme;
pub use appearance::resolve_theme;
use bands::STATUS_REFUSAL_FLASH;
use panels::{PanelInput, Parked};
use plugins::{PendingLinkOpen, SpecsTable, SpecsWatch, plugin_surfaces};
#[cfg(target_os = "linux")]
pub(crate) use settings_editor::load_summon_snapshot;
use surface::apply_action;
#[cfg(target_os = "windows")]
use surface::seed_popup_output;
#[cfg(target_os = "linux")]
use surface::{handle_display_change, seed_window_mode_output};
use tabs::{RenameEdit, boot_tab_fleet};

use appearance::{ThemeColors, apply_resolved_theme, theme_identity};
mod bands;
mod close;

mod config_reload;
mod dialog;
mod pages;
mod palette;
mod panels;
mod plugins;
mod pump;
mod rail;
mod resize;
mod settings_editor;
mod surface;
mod tabs;

pub(crate) use pages::LookPurpose;
#[cfg(target_os = "linux")]
pub(crate) use pages::start_shell_extension_look;

use pages::ShellExtensionSeams;
use pages::{StandingWizard, maybe_open_onboarding_at_boot};

use config_reload::{SessionShape, is_config_change_event, session_shape};

// The close-confirm modal's keyboard: every verb key is a binding in
// the modal's own `close-confirm` context, deeper than the Kit Root's
// `Root` context, whose `tab`/`shift-tab` focus-traversal bindings
// would otherwise take the press before any key-down listener runs
// (bindings dispatch first; the terminal pane's own Tab claim rides
// the same rule). Escape dismisses; every other key matches no
// binding on the modal's path, so no binds fire and nothing types.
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

/// The rail field's Tab, Shift-Tab, and Escape claims, registered
/// once beside the Kit init: the dialog's `bind_dialog_keys` shape.
/// The Kit window root binds Tab to its focus traversal, and the Kit's
/// field propagates Tab, Shift-Tab, and Escape, so a field's own frame
/// claims them, deeper than every ancestor, and handles each without
/// propagating there.
pub(crate) fn bind_panel_input_keys(cx: &mut gpui::App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", PanelFieldTab, Some("panel-input")),
        gpui::KeyBinding::new("shift-tab", PanelFieldBackTab, Some("panel-input")),
        gpui::KeyBinding::new("escape", LeavePanelField, Some("panel-input")),
    ]);
}

/// The evidence walks' deterministic exit (a scaffold affordance, not
/// a feature): `DROPTERM_EXIT_AFTER_MS`, read once at boot. Unset, and
/// every non-positive or unparsable value, means a real app's lifetime
/// (run until the session ends); a positive value quits through the
/// event loop, so "maps and exits clean" is a logged, replayable row
/// on the rig and the VM.
pub(crate) fn exit_after_from_env(raw: Option<&str>) -> Option<Duration> {
    let ms: u64 = raw?.trim().parse().ok()?;
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// The shell's one open door: an address in, an open or a refusal
/// (its reason) out. The field defaults to the images panel's own
/// `open` call; tests set a recording or a failing double, so nothing
/// headless ever launches.
type OpenUrlOpener = std::rc::Rc<dyn Fn(&str) -> Result<(), String>>;

/// The shell view: the shaped window's root. Owns the decision layer,
/// the executor, and the live terminal pane (the drawer's whole
/// content is a terminal), and logs the mapped-bounds evidence rows
/// (first frame, every change) the walks read.
#[cfg_attr(
    any(target_os = "linux", target_os = "macos", target_os = "windows"),
    expect(
        clippy::struct_excessive_bools,
        reason = "view and machine state: each bool is its own concern (surface, focus, config, onboarding facts)"
    )
)]
pub(crate) struct Shell {
    pub(crate) boot: Instant,
    /// When the current surface's shaped window opened: the
    /// OPEN->FIRST_FRAME budget row's clock.
    show_open: Instant,
    frames: u64,
    last_bounds: Option<Bounds<Pixels>>,
    /// Window actions produced inside a mouse dispatch (the drag
    /// edge), waiting for the tick's App-level apply point — see
    /// [`resize::queue_shell_actions`].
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
    /// carries (no slide, because a toplevel cannot slide itself
    /// anywhere) both key on it, at boot and on every config echo. A
    /// wayland-session question on Linux and the drop-down's verdict
    /// on Windows; the field lives there, and mac's backend is
    /// cfg-picked (the slide rides along, the executor needs no
    /// strategy).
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
    /// Coalescing cooldown after a non-geometry reload: watcher bursts
    /// from one save defer until this instant instead of reloading on
    /// every tick. Signals arriving during the window set
    /// [`Self::config_reload_pending`] so no edit is ever discarded.
    config_quiet_until: Option<Instant>,
    /// Whether at least one watcher signal arrived and has not yet been
    /// served by `apply_config_reload`.
    config_reload_pending: bool,
    /// The last logged activation state (the keyboard re-grab's
    /// evidence rows ride on its transitions).
    last_active: Option<bool>,
    /// An activation loss observed in render, waiting for the tick's
    /// focus-loss decision (window work never runs inside render).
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
    /// The one-time ask's two calls out of the process.
    extension_page: ShellExtensionSeams,
    /// The ask's decisions, as the look's thread hands them over. The
    /// tick drains them, so nothing the thread decides runs on that
    /// thread.
    extension_page_decisions: Receiver<(LookPurpose, shell_extension::Decision)>,
    /// Whether the Shell said the extension is askable in this
    /// process: the drain records a look's `Offer`. The flag alone
    /// never sets it.
    #[cfg(target_os = "linux")]
    extension_askable: bool,
    /// The wizard standing over this shell, if one does: the popup
    /// the render mounts and the door an offer knocks on.
    wizard: Option<StandingWizard>,
    /// The About card showing over this shell, if one does: the
    /// popup the render mounts, the card the tray's About asks for.
    about: Option<Entity<crate::tray::AboutView>>,
    /// The standing card's keyboard anchor: taken at open, never read
    /// off the view, because a read at close panics under the view's
    /// own event lease, the wizard's `StandingWizard` rule. The close
    /// moves it to the repair slot.
    about_focus: Option<gpui::FocusHandle>,
    /// A closed card's departed handle: the close captures it, the
    /// repair hands the keyboard to the popup beneath or the pane.
    about_focus_repair: Option<gpui::FocusHandle>,
    /// The pasted-images panel: the open door, the armed delete row
    /// (the single-arm seat), and the decoded thumbnails by path, the
    /// drawer's own state shape.
    images_panel: PanelContainer,
    /// The left edge rail: the right rail's twin, standing left of the
    /// column behind `left_rail_enabled`.
    left_rail: PanelContainer,
    /// The right edge rail: the declared container `panel-slot` docks
    /// into, sized by the per-edge memory, standing only behind the
    /// config gate.
    rail: PanelContainer,
    /// The one armed rail width drag: the slot the strips arm and the
    /// capture routes, `None` at rest. Only one rail drags at a time,
    /// one pointer.
    rail_drag: Option<RailDrag>,
    /// The drawer column's bands: what the manifests declare, merged
    /// with what `panels.ron` remembers. The shell owns the
    /// transitions.
    bands: BandSet,
    /// The status mirror: every status fact as `status_ctx` shapes it,
    /// gathered each tick whatever the old band's keys hide, and
    /// handed to the panel ask.
    status_mirror: serde_json::Value,
    /// The band chip flashing its `✓`: which chip, and until when,
    /// the copy's own 800 ms window.
    chip_copied: Option<(ChipKey, Instant)>,
    /// Where each band wrote the width it was laid at last frame: the
    /// next frame's chip fit reads it, since a band can be narrower
    /// than the window when the rail stands.
    band_widths: HashMap<String, Rc<Cell<f32>>>,
    /// The band state file's path: the shell's input, which every
    /// change to a band is written through.
    panels_state: std::path::PathBuf,
    /// A pending write of the band state file, and the moment it is
    /// due. A drag's moves coalesce on at most one write an interval
    /// out; a discrete change is due at once. `None` when nothing is
    /// pending, and the tick writes nothing.
    bands_due: Option<Instant>,
    /// The live panel views' sync rows: the registry's truth, the
    /// rail's titled sections' input.
    panel_views: Vec<dropterm::core::lua_host::PanelViewRow>,
    /// The right rail's ask/drain state: the sections' store and the
    /// one cadence's bookkeeping.
    panel_rail: PanelRail,
    /// The output channels: one host-owned seat per (plugin, name),
    /// the rail's second tenant, its content surviving every
    /// interpreter reload.
    output_channels: OutputChannels,
    /// The rail's two gap lines' memo: the gaps last said, and
    /// whether the registry has reported at all.
    rail_section_notices: RailSectionNotices,
    /// The left rail's own memo: latched by the same report, saying
    /// its gaps in the left rail's name.
    left_rail_section_notices: RailSectionNotices,
    /// The Panels that stand: derived whenever the manifests, the
    /// views' report, or the open channels change. The Keybindings
    /// editor lists them.
    pub(crate) panels: PanelRegistry,
    /// The floating Panels: which float, last to front, and each
    /// one's bounds. The shell owns the transitions.
    floating: FloatingPanels,
    /// The rail section under the pointer: the pop-out icon's hover;
    /// `None` when the pointer is over none.
    section_hovered: Option<String>,
    /// The window a resize handle is dragging, from its first move to
    /// its release; `None` when none is.
    resizing: Option<String>,
    /// The reveal's flash seat: the Panel whose members wear the ring,
    /// and the instant it ends. `None` when none flashes; the tick
    /// clears it, the `chip_copied` shape.
    reveal_flash: Option<(String, Instant)>,
    /// The right rail's scroll container's handle: the reveal scrolls
    /// the first flashing member into view through it.
    reveal_scroll: gpui::ScrollHandle,
    /// The left rail's own scroll container's handle: a reveal's
    /// scroll goes through the handle of the rail it named.
    left_reveal_scroll: gpui::ScrollHandle,
    /// The tab strip's row area's scroll state: the scroller's handle
    /// and the row it last revealed, the shell's across frames like
    /// the rails' handles.
    strip_scroll: std::rc::Rc<tab_bar::StripScroll>,
    /// The tab drag in flight, the shell's while the gesture lives:
    /// the lifted tab, its landing slot, and the pointer. `None`
    /// whenever no row is lifted.
    tab_drag: Option<tab_bar::DragPreview>,
    /// Where a row's last press landed (the tab and the pointer's x):
    /// the grip a lift takes, because GPUI's drag hands the
    /// constructor the pointer's place within the row at the lift,
    /// not at the press.
    tab_press: Option<(TabId, f32)>,
    /// The declared, memberless Panels whose summon waits on the
    /// views report that follows their wake, each with the kind of
    /// summon it waits to perform; a report performs each once and
    /// clears the map. The last call for a Panel stands.
    pending_summons: std::collections::BTreeMap<String, Parked>,
    /// The rail's field ledger: per field the typed text and the last
    /// `set` applied. Pure state; the pass at the head of
    /// `Shell::render` plans over it.
    panel_fields: PanelFields,
    /// The fields' Kit inputs, one per field and per window. The Kit
    /// binds an input's focus and blur listeners to the window that
    /// built it, so `reset_show_watch` parks them and the next frame
    /// rebuilds them from the ledger.
    panel_inputs: std::collections::BTreeMap<FieldKey, PanelInput>,
    images_thumbs: HashMap<std::path::PathBuf, Arc<gpui::RenderImage>>,
    /// The fleet's size, published for the dbus mirror's `TabCount`:
    /// written at every fleet change, mirrored by the served loop's
    /// poller.
    tab_count: Arc<Mutex<u32>>,
    /// The forwarded actions, drained on the tick: the surface verbs
    /// and the tab verbs one queue.
    verbs: Receiver<cli::Action>,
    /// The first launch's startup action, applied by the boot's first
    /// pump and never again: the surface verbs and a `new-tab` keep
    /// startup application (the degraded tab verbs never reach here,
    /// because `startup_action` already collapsed them).
    pending_startup: Option<cli::Action>,
    /// The startup mark's once-guard: the first painted frame's pump
    /// sends the `StartupMark` command (boot-to-frame milliseconds,
    /// the 50 ms window's measure) and never again. Gated on the
    /// plugins dir having stood at boot (the `lua_bus` gate), so a
    /// no-plugins session keeps the quiet-by-default pin: no mark, no
    /// spawn, no log.
    startup_marked: bool,
    /// The drawer's tabs: plain records through core's model, the
    /// strip renders from this list.
    tabs: tab_bar::TabList,
    /// The summon hotkey's shell-side wiring: the registrar the echo
    /// path re-registers through, the fired events the pump drains
    /// into the dispatch funnel, the state the drawer's field reads,
    /// and the spec the standing chord was registered under. `None`
    /// and `Inert` until boot arms them: the test scaffolds run
    /// without a registrar, and Linux compiles none of it (the
    /// compositor's external binding stays the summon path).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    hotkey_registrar: Option<crate::hotkey::HotkeyRegistrar>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    hotkey_events: Option<std::sync::mpsc::Receiver<()>>,
    /// The display list's live re-read: the subscription
    /// `observe_displays` returns, held so it stays armed. On Windows it
    /// re-seeds the popup executor's display list; on Linux it invalidates
    /// layer-shell's cached output (or refreshes window mode's metadata) so
    /// display and scale switches re-measure on the next show. Boot arms
    /// it; the test scaffolds run without one, and mac compiles none of it.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    _display_events: Option<gpui::Subscription>,
    /// The registration verdict the drawer's field reads; pub(crate)
    /// for the settings window's row.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) hotkey_state: dropterm::core::hotkey::RegistrationState,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    hotkey_applied: Option<String>,
    /// The login entry's standing answer at the last echo: seeded
    /// from the config at construction (a boot writes nothing), and a
    /// change applies on the echo, logging the outcome. The field
    /// exists wherever the entry can (the Windows Run key, the macOS
    /// `LaunchAgents` plist), because the echo's arm reads it there.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    start_at_login_applied: bool,
    /// The panes by tab id: one live terminal per record; the active
    /// pane is the shaped window's content, mounted beside the strip
    /// (each pane renders into whatever surface the executor maps it
    /// into, resizes itself to the granted bounds, and holds the
    /// keyboard by construction, so a tab switch moves the keyboard
    /// with the mounted pane).
    panes: HashMap<TabId, Entity<TerminalPane>>,
    /// The live config snapshot, reloaded on every config echo.
    pub(crate) config: DropTermConfig,
    /// The hide channel's sender half — every spawned pane shares it.
    signals_tx: std::sync::mpsc::Sender<view::PaneSignal>,
    /// The pane's Hide action, handed up through the channel and run
    /// through the machine's hide funnel on the tick, because window
    /// work never runs inside a pane's event handler.
    pane_signals: Receiver<view::PaneSignal>,
    /// The applied chrome theme's identity, that of the active tab:
    /// the change detector the echo's stage and every switch site
    /// compare against, because a theme whose identity matches the
    /// applied one re-themes nothing. It moves only where the theme is
    /// applied (`follow_active_theme`). The colors ride along: a user
    /// scheme file's content can change under a constant name and mode.
    theme: (String, bool, ThemeColors),
    /// The user schemes loaded from the config dir's `themes/`:
    /// scanned at boot, rescanned on every config echo (the themes
    /// watch feeds the same channel), and read by every spawn, theme
    /// resolution, and picker surface through the merged registry.
    pub(crate) user_schemes: Vec<dropterm::core::theme_files::UserScheme>,
    /// A scheme, profile, or OS-mode edit awaiting the tick's apply
    /// point: the config-level fact that the appearance changed, not
    /// one resolved value, because each pane resolves through its own
    /// tab's profile inside the pass. The chrome takes the active
    /// tab's theme when it moved, and every pane's colors re-apply,
    /// before the next frame.
    pending_theme: bool,
    /// The opacity the panes last rendered: the config echo's change
    /// detector, because the alpha is baked into each pane's skin at
    /// spawn, so a live flip is a fleet pass, and this is what that
    /// pass last landed.
    rendered_opacity: u8,
    /// An opacity edit awaiting the tick's apply point (every pane's
    /// skin retunes before the next frame; new tabs already carry the
    /// value, their spawn reads the config the echo rewrote).
    pending_opacity: Option<u8>,
    /// The configured `font_name` the fleet last rendered with, the
    /// raw stored value; resolution against the held fonts happens
    /// once per apply.
    rendered_font_family: String,
    /// A font edit awaiting the tick's apply point (every pane's skin
    /// and the band's font retune before the next frame; new tabs
    /// already carry the value, their spawn reads the config the echo
    /// rewrote).
    pending_font_family: Option<String>,
    /// A changed key map awaiting the tick's apply point: every pane
    /// copies the effective chords at boot, so a hand edit's echo
    /// reaches an open tab only when the fleet is handed the new map.
    /// A Settings write hands its own map at once.
    pending_binds: bool,
    /// The system-mode revision this shell last resolved against: a
    /// bump is an OS dark/light flip, and the tick's compare is what
    /// turns it into a staged re-theme.
    system_mode_revision: u64,
    /// Last observed WSL distribution list revision so the tick can notify an
    /// open Settings view when a background refresh changes the list.
    wsl_list_revision: u64,
    /// The measuring probe's granted-bounds slot: the probe writes
    /// the configured output size (never from inside a render does it
    /// touch this shell, because queued entity updates flush inside
    /// the caller's borrow), and the tick takes it into the
    /// first-configure decision.
    measured: Arc<Mutex<Option<(u32, u32)>>>,
    /// The single-slot pending close (the confirm gate): the tab the
    /// in-surface modal names while it waits for a human decision; a
    /// new request replaces whatever the slot held.
    pending_close: Option<TabId>,
    /// The open inline rename, if any (double-click or the menu's
    /// Rename row).
    rename: Option<RenameEdit>,
    /// Settings' shell-owned state: open flag, page, drafts buffer,
    /// and the echo-refresh guard in one cohesive state; the Kit's
    /// stateful controls live on the popup's view, the shell's entity
    /// while it is open.
    pub(crate) settings: crate::settings::SettingsState,
    /// The Settings popup's view while it is open: shell state, never
    /// a window handle. Built at the shell's first render after an
    /// open ([`Self::ensure_settings_view`]) and dropped at the close.
    settings_view: Option<Entity<crate::settings::SettingsWindow>>,
    /// The drawer's capture-focus handle, owned here so an armed
    /// capture's focus hand-off never reads the drawer entity from
    /// inside a shell update (the reentrancy class the gc2 walk
    /// recorded).
    pub(crate) settings_capture_focus: gpui::FocusHandle,
    /// A departed rename input's focus handle: the render's repair
    /// hands the keyboard back to the active pane once the input's
    /// handle stops holding it (the modal's own handle repairs the
    /// same way through `modal_focus`).
    rename_focus_repair: Option<gpui::FocusHandle>,
    /// A respawn's departed pane's focus handle: the profile respawn
    /// replaces its pane in place, so the departed handle belongs to
    /// no live pane, and the tab swap's repair (which reads the panes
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
    /// The palette seat: `Some` while the command palette or the link
    /// picker stands open, one key-context modal at a time, so each
    /// chord closes the other's surface. The entity is built at open
    /// over a fresh compose (the live inputs read at open: tab titles,
    /// profile list, scheme names, custom binds; the links on the
    /// active pane's screen for the picker), dropped at every
    /// dismissal, and cleared at every show (`reset_show_watch`), so
    /// the surface dies with it and never re-opens on show. The
    /// keyboard lives on the palette's own list handle; the pane's
    /// claim defers to any holder.
    pub(crate) palette: Option<gpui::Entity<crate::palette::Palette>>,
    /// The open dialog: the script-opened modal, one live seat, the
    /// second open replacing the first, logged.
    pub(crate) dialog: Option<gpui::Entity<crate::dialog_slot::DialogSlot>>,
    /// Every handle the open dialog's keyboard can rest on, captured
    /// at open: the render's repair reads them the palette's own way.
    dialog_focus: Vec<gpui::FocusHandle>,
    /// The close-time repair slot (the palette's shape: captured at
    /// open, moved at close, consumed by the render).
    dialog_focus_repair: Vec<gpui::FocusHandle>,
    /// The drain's landed spec, waiting for the render's mount: the
    /// pump has no window, and the entity's focus work is the
    /// first-paint repair's own (window work never runs in the pump;
    /// the mount carries none, creation only).
    pending_dialog: Option<dropterm::core::slots::DialogSpec>,
    /// A link run's parked palette row: the row `run_palette_row`
    /// found for the drain's `run`, with the tab it runs on. The
    /// drain has no window and the landing needs one, so the render
    /// applies it where the pending dialog mounts.
    pending_row_run: Option<(TabId, dropterm::core::palette::Command)>,
    /// The standing dialog's dismissal payload, built at open. The
    /// pump emits it when a focus escape closes the dialog (the
    /// entity's latch path, where no sink runs), and every close
    /// clears it.
    dialog_dismiss: Option<dropterm::core::slots::SlotEvent>,
    /// A dismissed palette's departed list handle: the render's
    /// repair hands the keyboard back to the active pane while the
    /// dead handle holds it, the rename input's own repair shape.
    palette_focus_repair: Option<gpui::FocusHandle>,
    /// A closed Settings popup's departed handle: the render's repair
    /// hands the keyboard back to the active pane while the handle,
    /// which outlives the popup, still holds it.
    settings_focus_repair: Option<gpui::FocusHandle>,
    /// A closed wizard's departed handle: the render's repair hands
    /// the keyboard back to the popup beneath, Settings when it is
    /// showing, else the active pane, while the handle, which
    /// outlives the view, still holds it.
    wizard_focus_repair: Option<gpui::FocusHandle>,
    /// The open palette's list handle, captured once at open, the
    /// close path's repair source. Captured there because the close
    /// itself cannot read: the blur dismissal runs inside the
    /// palette's own entity update, where a read panics (the abort
    /// reads "cannot read `dropterm::palette::Palette` while it is
    /// already being updated").
    palette_focus: Option<gpui::FocusHandle>,
    exit_at: Option<Instant>,
    /// When an explicit quit landed (a forwarded `quit` verb or the
    /// tray's Quit mapped onto it): the session already persisted
    /// inside the dispatch, and the next pump folds the landing into
    /// [`Pumped::quit`], the same `cx.quit()` path the exit timer
    /// rides. The instant rides along for the same boot-relative
    /// logging every decision prints.
    quit_at: Option<Instant>,
    /// The tray's activation channel: drained beside the verbs each
    /// pump, each activation mapping onto the verb queue's own action
    /// through [`tray_verb`]. The render loop never calls into the
    /// tray; the channel is the only bridge.
    tray_actions: Receiver<crate::tray::TrayAction>,
    /// The Lua plugin host: constructed at boot as channels only,
    /// because the host thread spawns on the first work item (first
    /// event, first query, first watcher wake), never at boot. v1's
    /// events are all `dropterm:` log lines drained on the tick.
    lua_host: dropterm::core::lua_host::LuaHost,
    /// The pane-side Lua inlet every pane handoff clones: `Some`
    /// exactly when the plugins dir stood at boot; `None`, the
    /// no-plugins norm, keeps every pane off the channel, so the host
    /// never spawns and the session stays byte-identical.
    lua_bus: Option<dropterm::core::lua_host::LuaHostHandle>,
    /// The focus flips awaiting their tick ride: `(gained?, tab)`
    /// captured at the render's activation transition, forwarded once
    /// per flip by the pump, never from render itself. Empty unless
    /// the dir-gate stood.
    lua_focus_flips: Vec<(bool, TabId)>,
    /// When a focus-loss hide last hid the surface: the click that
    /// activates the tray unfocuses a shown surface, so
    /// [`tray_toggle_swallowed`] can pair the two halves of one
    /// click, the focus-loss hide and the Toggle that follows it,
    /// instead of letting the Toggle re-show what its own click just
    /// hid.
    focus_loss_hide_at: Option<Instant>,
    /// The wall-clock text, recomputed by the tick: a pure format of
    /// now that flips exactly at the minute boundary, and reaches the
    /// bands through the mirror. Never formatted at render.
    status_clock: Option<String>,
    /// The live elapsed's whole seconds from the last tick — the
    /// figure the command chip displays, whose flip is what the tick
    /// notifies.
    status_elapsed_figure: Option<u64>,
    /// The band's font: the terminal's own resolved family, by the
    /// reference band's rule: the band is the terminal speaking about
    /// itself.
    band_font: gpui::Font,
    /// The paste road's standing refusal verdict: the cause and its
    /// deadline. The tick clears the chip when the 3 s window passes;
    /// a successful paste clears it early with its row.
    paste_refusal: Option<(dropterm::core::status::PasteRefusal, Instant)>,
    /// The link verdict's seat: the text and its deadline. The tick
    /// clears the chip when the 3 s window passes; a newer verdict
    /// replaces the older. A sibling of the paste refusal's: the
    /// chip, the look and the flash are its; only the stored text
    /// stands in its own field.
    link_verdict: Option<(String, Instant)>,
    /// The links opened and not yet settled (link-open Task 4): each
    /// under the token its ask rides, with the tab and the hit a
    /// settle acts on. The first answer, the bound's timer, or a
    /// host already gone takes its entry out; an answer for a token
    /// no longer standing changes nothing.
    link_opens: Vec<PendingLinkOpen>,
    /// The token the next link open mints: bumped per open and never
    /// reused within a run, so a late answer cannot match a later
    /// open.
    link_token: u64,
    /// The one door that opens an address: the drain's `OpenUrl` runs
    /// it, and so does link-open's safety net (`apply_default`). The
    /// default wraps the images panel's own `open` call; tests set a
    /// recording or a failing closure, so nothing headless ever
    /// launches a program.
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
    /// The tab-title asks' live state: the provider gate, the diff of
    /// each row against the last ask's, the outbound token, and the
    /// arrival arm. `sync_tab_titles` asks through it and the tick's
    /// drain lands replies through it. Idle by construction with no
    /// plugin: no provider ever reports, no ask ever fires.
    tab_titles: dropterm::core::tabs::TabTitleAsks,
    /// The strip's decoration ask state: `tab_titles`' shape behind
    /// the decoration seat's own provider truth, since a plugin may
    /// decorate tabs without naming them. Its row is
    /// [`dropterm::core::tabs::TabChipsAsk`], so a label change
    /// re-asks the sources; `sync_tab_titles` asks through it and the
    /// tick's drain lands replies through it.
    tab_chips: dropterm::core::tabs::TabTitleAsks<dropterm::core::tabs::TabChipsAsk>,
    /// The decoration seat's sources as its last report named them,
    /// in registration order: the list the next report is read
    /// against, so a reload that registers the same sources is no
    /// arrival and a changed set re-asks the whole list. Empty by
    /// construction, before any report.
    tab_chips_sources: Vec<Option<String>>,
    /// The tab rows ask state: the two seats' shape over its own row,
    /// which carries the tab's name too, so a rename re-asks this
    /// seat alone. `sync_tab_titles` asks through it and the tick's
    /// drain lands replies through it.
    tab_rows: dropterm::core::tabs::TabTitleAsks<dropterm::core::tabs::TabRowsAsk>,
    /// The tab mirror: the fleet's ids in strip order as they last
    /// crossed to the host, the diff the push reads. The `dropterm.tabs`
    /// verbs are judged against it.
    tabs_mirror: Vec<u32>,
    /// The tab snapshot: the fleet's rows in strip order as they last
    /// crossed to the host, the diff the push reads, `tabs_mirror`'s
    /// shape. `tabs.list()` answers it.
    tabs_snapshot: Vec<dropterm::core::tabs::TabRowsAsk>,
    /// The label mirror: each labelled tab's id and label, in strip
    /// order, as they last crossed to the host, `tabs_mirror`'s shape,
    /// the ctx `label`'s carry.
    tab_labels: Vec<(u32, dropterm::core::tabs::TabLabel)>,
    /// The Panel mirror: the standing Panels' ids in row order as they
    /// last crossed to the host, the diff the push reads,
    /// `tabs_mirror`'s shape.
    panels_mirror: Vec<String>,
    /// The scope map: each scoped tab's allowed plugin ids as they
    /// last crossed to the host, the diff [`Shell::sync_tab_scopes`]
    /// reads. Empty by construction, which is the host's own initial
    /// map, so an unscoped fleet never pushes.
    tab_scopes_pushed: TabScopes,
    /// The live script-command set: the declared and runtime merge,
    /// one seat per slug, which the keybind editor's rows and the
    /// palette's `ScriptCommands` section read. Empty by construction
    /// with no plugins dir; empty after a reload into no commands.
    /// Rows exist only for live or declared commands, while persisted
    /// `script/<name>` bindings stay in the file, inert.
    pub(crate) script_commands: Vec<dropterm::core::keybinds::CommandRow>,
    /// The runtime half of that merge: the host's sync reports,
    /// verbatim — re-merged against the declared set on every
    /// manifest rescan without touching the host.
    runtime_script_commands: Vec<dropterm::core::keybinds::CommandRow>,
    /// The manifest scan's registry: the pure scan at boot, re-run on
    /// the watcher's shell-side wake, the declared commands' and the
    /// settings rows' source. No interpreter, ever.
    pub(crate) plugin_manifests: Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
    /// The settings store's current values: read at boot, held here,
    /// pushed to the host at the mark and after every settings save
    /// (the editors update this before their write). The window is
    /// the store's only writer.
    pub(crate) plugin_settings_values: dropterm::core::plugins_manifest::StoreValues,
    /// The Plugins page editors' inline errors, `(plugin id, row key)`
    /// to the message: set by a rejected write, cleared by the next
    /// accepted one. Pure display state.
    plugin_setting_errors: std::collections::BTreeMap<(String, String), String>,
    /// The style engine: the one `StyleSet` every painter resolves
    /// through, the builtin layer set here at boot and the manifest
    /// and runtime sheets fed later. The views borrow it per frame;
    /// the sources mutate it between frames.
    pub(crate) style_engine:
        std::rc::Rc<std::cell::RefCell<dropterm::core::style_engine::StyleSet>>,
    /// The watcher's shell-side wake: the same notify callback that
    /// queues the host's `Reload` pings this channel; the pump drains
    /// it into [`Self::rescan_manifests`].
    manifest_wake: Receiver<()>,
    /// The completions table's shared load: the loaded table beside
    /// the channel its background loads land on. `None` is the
    /// loading placeholder the panes carry.
    specs: SpecsWatch,
    /// The debounced session save's machine (core's own clock-free
    /// state).
    session_save: dropterm::core::session::SessionSave,
    /// The armed debounce window — its generation and the instant its
    /// write is due (the tick is the wake; the `drag_release_at`
    /// pattern).
    session_due: Option<(u32, Instant)>,
    /// The last written session shape (the change detector's
    /// baseline, seeded at boot so a restored fleet writes nothing
    /// until it truly changes).
    session_written: Option<SessionShape>,
    /// The RAM watch: the sampler writing the bounded rotating log
    /// under XDG state, always-on in release by the 2026-11-17 owner
    /// ruling, sampled on the tick's own cadence (never a new timer
    /// or thread), failure-safe by construction (a skipped sample is
    /// a missing row, nothing more).
    mem: dropterm::core::mem::Sampler,
    /// The tick counter: the 100 ms loop's own beat, divided by 10
    /// for the 1 Hz sample.
    tick_n: u64,
}

impl Shell {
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
        // The startup application the boot owes (`None`: a `--hidden`
        // launch applies nothing).
        startup: Option<cli::Action>,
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
        // API, the spec's plain-mode ceiling), so an armed slide would
        // animate content inside a static rectangle, exactly the
        // misread the layer path's transparent-root fix removed.
        // Killing the flag here makes the decision layer's own gates
        // do the work: every show is slide-less, every hide a
        // destroy-now. The config-echo refresh re-applies it, because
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
        // The booted fleet baked this opacity into its skins.
        let rendered_opacity = config.opacity;
        // The booted fleet resolved this family at its own boot, the
        // raw stored value, mirroring the opacity field.
        let rendered_font_family = config.font_name.clone();
        // The booted fleet is the session baseline (computed before
        // the struct literal moves the list).
        let session_written = session_shape(&tabs);
        // The plugins dir standing at construction is the boot-time
        // fact every pane handoff reads (a dir that appears mid-run is
        // the next launch's, the watcher's own rule): `None` means no
        // pane ever holds an inlet, and a no-plugins session stays
        // byte-identical.
        let (lua_bus, tab_titles, script_commands, plugin_manifests, plugin_settings_values) =
            Self::plugins_boot_state(&lua_host);
        // The clipboard watch follows the boot scan: the host reads
        // the audience off its own scan, and this set is what the
        // watch stands on until a rescan moves it.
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
        // The Panels a manifest declares stand from launch: a declared
        // Panel needs no member.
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
        // moves the config.
        let left_rail_width = config.left_rail_width_px;
        // Refresh the WSL list on a background thread at boot so a slow
        // distribution never stalls startup. No-op off Windows.
        dropterm::core::wsl::refresh_list_async();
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
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            _display_events: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            hotkey_state: dropterm::core::hotkey::RegistrationState::Inert,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            hotkey_applied: None,
            #[cfg(any(target_os = "windows", target_os = "macos"))]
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
            wsl_list_revision: dropterm::core::wsl::list_revision(),
            drag_walk: drag_walk.unwrap_or_default().into(),
            drag_release_at: None,
            config_changes,
            config_quiet_until: None,
            config_reload_pending: false,
            last_active: None,
            focus_lost: false,
            phase,
            served_placement: None,
            settings_dir: None,
            extension_page: ShellExtensionSeams::default(),
            extension_page_decisions: std::sync::mpsc::channel().1,
            #[cfg(target_os = "linux")]
            extension_askable: false,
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
            pending_startup: startup,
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
                // The manifest sheets stand from boot: the whole
                // scan's rules, dir order, so chrome restyles from
                // launch, no interpreter.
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
            link_opens: Vec::new(),
            link_token: 0,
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
            tabs_snapshot: Vec::new(),
            tab_labels: Vec::new(),
            panels_mirror: Vec::new(),
            tab_scopes_pushed: TabScopes::new(),
            script_commands,
            hostname: crate::terminal::suggest::hostname(),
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

    /// The family the terminal renders with: the wizard's example
    /// line borrows it, so the sketch reads as it will at a prompt.
    /// The echo's font apply keeps it current.
    pub(crate) fn rendered_font_family(&self) -> &str {
        &self.rendered_font_family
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
        // asks, as the app's own slide does in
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

    /// One forwarded action's dispatch: the toggle debounce guards
    /// every verb, surface and tab alike, because a compositor
    /// double-delivery must neither toggle twice nor spawn two tabs
    /// (the libcosmic `debounced_toggle` rule). Quit and the links
    /// another program sent peel off ahead of it, each for its own
    /// reason. Then the surface verbs run the machine funnel and the
    /// tab verbs queue for the tick's App-level apply point.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn dispatch(
        &mut self,
        cx: &mut Context<Self>,
        action: cli::Action,
        actions: &mut Vec<Action>,
        tab_verbs: &mut Vec<cli::Action>,
    ) {
        // The quit peels off ahead of the debounce: the guard below
        // sees only toggle-shaped verbs, so a quit right after a
        // toggle is never dropped. The quit's own order is fixed here,
        // the session persists first (the same write the debounced
        // tick performs, gated by the same persistence toggle:
        // disabled leaves the file on disk untouched), then the exit
        // request lands for the next pump's `cx.quit()`.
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
        // The links another program sent peel off the same way
        // (scheme-registration): the outside gate decides each one
        // and the debounce never sees them, so a link right after a
        // toggle still opens. The arm shows, toggles and focuses
        // nothing, so no machine decision runs.
        if let cli::Action::OpenLinks { uris } = action {
            self.outside_links(&uris, cx);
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
                        // The aim: the monitor the mouse is on,
                        // before the decision, the Toggle's own
                        // show-from-hidden.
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

    /// The links another program sent (scheme-registration): each one
    /// runs through the outside gate against the live list, and an
    /// accepted one opens from the active tab as a click does, the
    /// outside way in riding the ask ([`Self::open_link`]). Everything
    /// else costs one `dropterm:` line and opens nothing: a refused
    /// link with its reason, an accepted one when no tab stands. The
    /// tab is read once, so every link of one action is asked on the
    /// tab that was active when the action arrived. Nothing here
    /// shows, toggles or focuses: the terminal is usually hidden when
    /// a link arrives, and the line is the record.
    fn outside_links(&mut self, uris: &[String], cx: &mut Context<Self>) {
        let tab = self.tabs.active_id();
        for uri in uris {
            match outside_link_outcome(uri, &self.config.outside_link_namespaces, tab) {
                Ok(hit) => self.open_link(dropterm::core::links::LinkVia::Outside, hit, cx),
                Err(line) => println!("{line}"),
            }
        }
    }
}

/// One pump's outcome: the window actions to apply at App level, and
/// whether the loop should exit, through the deterministic timer or
/// an explicit quit that already persisted its session.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
struct Pumped {
    actions: Vec<Action>,
    /// Tabs whose shells exited this pump — closed ungated at the
    /// tick's apply point.
    exited: Vec<TabId>,
    /// The forwarded tab verbs, applied at the tick's apply point,
    /// where pane spawning's App context lives.
    tab_verbs: Vec<cli::Action>,
    quit: bool,
}

/// One link another program sent, run through the outside gate for
/// the tab that stands (`None` when none does): the hit the door
/// opens, or the one `dropterm:` line it costs instead
/// (scheme-registration). The address is named as one printed line
/// carries it, whatever it came with. Pure: the shell prints the line
/// or opens the hit, and a headless test, which cannot read a printed
/// line, counts the lines here.
fn outside_link_outcome(
    uri: &str,
    allowed: &[String],
    tab: Option<TabId>,
) -> Result<dropterm::core::links::LinkHit, String> {
    let printed = dropterm::core::links::printable(uri);
    match dropterm::core::links::outside_link(uri, allowed) {
        Ok(hit) if tab.is_some() => Ok(hit),
        Ok(_) => Err(format!(
            "dropterm: outside link '{printed}' dropped: no tab stands"
        )),
        Err(reason) => Err(format!(
            "dropterm: outside link '{printed}' refused: {reason}"
        )),
    }
}

impl Shell {
    /// Every show clears the missed-activity latches, because showing
    /// is a touch verb: the user is looking at the surface again, and
    /// the halo's news is spent. Detected at the tick off the hidden
    /// reading's flip.
    fn clear_activity_on_show(&mut self, cx: &mut Context<Self>) {
        let hidden = matches!(self.machine.state, SurfaceState::Hidden);
        if self.was_hidden && !hidden {
            // The show arms one panel ask: the ask pauses while the
            // drop-down is hidden, so the bands paint as they stand at
            // each summon.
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
}

impl gpui::Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A preview whose drag ended without a drop (a release off the
        // strip, a surface that lost the gesture) retires before this
        // frame's tree is built, so the rows paint back where they
        // stood.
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
            // pose evaluated from arm time skips the animation's head,
            // so the first presented frame lands mid-slide and reads
            // as a jump. One re-base per show: `frames` resets at
            // every open, and a slide rides only the window it was
            // armed for.
            if let Some(playing) = self.machine.slide.as_mut() {
                playing.started = Instant::now();
            }
        }
        let active = window.is_window_active();
        self.note_activation(active);
        // The modal's focus repair: a resolved or vanished
        // confirmation leaves its handle dangling (an armed modal
        // dismissed without a keyboard-carrying path, its tab exited
        // underneath it), and the keyboard must return to the active
        // pane. The pane's own render-time claim defers to any holder
        // (the cooperative rule), so the repair runs here, the same
        // class of render-time focus work the pane itself does.
        if self.pending_close.is_none()
            && self.modal_focus.is_focused(window)
            && let Some(pane) = self.active_pane()
        {
            pane.read(cx).focus_handle().focus(window, cx);
        }
        // The tab swap's repair: the outgoing pane's handle outlives
        // its rendered element (the window's focus id stays on an
        // unmounted element, so nothing blurs it), and every pane's
        // claim defers to the holder (the cooperative rule above), so
        // the incoming pane never grabs: the new tab's caret paints
        // while the keys go nowhere. The same dangle rides every
        // render swap, a tab switch or a move. A pane holder that
        // isn't the active pane is exactly that leftover, because
        // every shell-owned claimant (the modal, the drawer, the
        // rename input, the band menu) holds its own handle, never a
        // pane's, so the active pane takes the keyboard back, the
        // modal repair's own shape.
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
        // A showing popup keeps the keyboard, claimed in the shell's
        // own render.
        self.keep_the_keyboard_on_the_top_popup(window, cx);
        // The windowless arm's completion: a remote close armed the
        // modal with no window on the stack to focus it on; the first
        // paint that carries it takes the keyboard, exactly the front
        // door's arm.
        if self.pending_close.is_some() && !self.modal_focus.is_focused(window) {
            self.modal_focus.focus(window, cx);
        }
        // The departed handles' repairs, the render's remaining focus
        // work: one rule for where their keyboard goes.
        self.repair_departed_handles(window, cx);
        let pending = self.pending_close;
        // The column, the popup layer over it, the wizard's layer over
        // that, then the slide: each layer wraps the one before the
        // slide applies, so show and hide carry the terminal, its
        // Settings, and its wizard as one.
        let column = self.band_column(cx);
        let mut band = self.popup_layer(column);
        band = self.wizard_layer(band);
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

/// `DROPTERM_DRAG_WALK`'s parse: a strictly-parsed comma-separated
/// list of absolute window-y pointer positions the walk feeds through
/// the machine's live-drag funnel once the surface is shown, one
/// position per tick, the machine's own cadence gate deciding which
/// apply (the drag-class evidence rows; a real pointer drives the
/// same funnel through the grab bar once the chrome slices land
/// it).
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

/// Boot the shell: load the config, create the shell entity, and run
/// the tick that drains verbs and keeps frames flowing. The surface
/// itself starts hidden — the machine's resting state — exactly like
/// the libcosmic app; the first show verb runs the two-surface show.
// One line over the lint's bar and one argument over clippy's; the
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
    // The startup application the boot owes: `None` for a `--hidden`
    // launch — the login entry's boot registers the summon key and
    // applies nothing (mac-login) — else the degraded startup action.
    startup: Option<cli::Action>,
    surface_mode: Verdict,
    tray_actions: Receiver<crate::tray::TrayAction>,
) {
    let boot = Instant::now();
    // The toast's identity: the toolkit registers the app id before
    // any window opens, the order the bell's toasts need to say
    // DropTerm.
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
    // The Kit initialized and the resolved scheme applied before any
    // window exists, so every Kit surface and token reads the
    // DropTerm scheme from its first frame.
    gpui_component::init(cx);
    // The close-confirm modal's Escape, bound in the modal's own key
    // context, so the key reaches the dismissal while the modal
    // holds the keyboard and dies there otherwise. The verbs' Tab and
    // Enter ride the layer's own key-down sink, never this map.
    cx.bind_keys([
        gpui::KeyBinding::new("escape", DismissCloseConfirm, Some("close-confirm")),
        // The verbs' keys, bound in the modal's own context so they
        // outrank the Kit Root's `Root`-context tab traversal: a
        // key-down sink there can never see Tab, bindings dispatch
        // first.
        gpui::KeyBinding::new("tab", CloseConfirmNextVerb, Some("close-confirm")),
        gpui::KeyBinding::new("shift-tab", CloseConfirmPrevVerb, Some("close-confirm")),
        gpui::KeyBinding::new("enter", CloseConfirmPressVerb, Some("close-confirm")),
        gpui::KeyBinding::new("space", CloseConfirmPressVerb, Some("close-confirm")),
        gpui::KeyBinding::new("escape", DismissPalette, Some("palette")),
        gpui::KeyBinding::new("escape", DismissDialog, Some("dialog")),
        gpui::KeyBinding::new("escape", DismissSettings, Some("settings-window")),
        gpui::KeyBinding::new("escape", tab_bar::CancelTabRename, Some("tab-rename")),
    ]);
    // The terminal pane's Tab claim: the pane's own context
    // bindings, registered once beside the Kit init, because the Kit
    // Root's traversal binding eats an unclaimed bare Tab otherwise.
    view::bind_pane_keys(cx);
    // The dialog slot claims Tab the same way: the Root's traversal
    // would otherwise take the key off a dialog's field or list.
    crate::dialog_slot::bind_dialog_keys(cx);
    // The About card claims Tab and Escape the same way: the Root's
    // traversal would walk off the card, and Escape is the card's
    // own dismissal.
    crate::tray::bind_about_keys(cx);
    // A rail field claims Tab, Shift-Tab, and Escape the same way:
    // Tab cycles the view's fields and never leaves the rail,
    // Escape hands the keyboard back.
    bind_panel_input_keys(cx);
    // The system-mode feeder arms before the boot theme apply,
    // fallback then correct: the apply below reads the cell (dark
    // until an answer lands) and never blocks, and the app boots
    // hidden, so a correction lands through the tick before any
    // human sees a frame. Linux spawns the portal watch here; macOS
    // arms against the window at its open (`open_shaped_window`),
    // reading the appearance once and following the snapshot's
    // subscription.
    #[cfg(target_os = "linux")]
    dropterm::core::system_mode::spawn_watch();
    // The user schemes load before the boot theme apply, so a stored
    // user-scheme name resolves from the first frame. A missing or
    // empty dir loads zero schemes silently (first-run quiet, the
    // loader's own rule).
    let user_schemes = dropterm::core::theme_files::load_dir(&config_dir.join("themes"));
    let boot_theme = resolve_theme(&config, &user_schemes);
    let boot_theme_identity = theme_identity(&boot_theme);
    apply_resolved_theme(cx, &boot_theme);
    // The drawer's tab fleet. The completions load starts before it,
    // so the first panes carry the loading placeholder and the tick's
    // drain pushes the landed table the moment the thread finishes.
    let specs = SpecsWatch::spawn_initial(&config);
    // The session's one small synchronous read, stashed here before
    // the fleet spawns so restore structurally precedes the first
    // tab, exactly as the libcosmic init. A missing or invalid file
    // stashes nothing (already quarantined with a warning inside
    // `load`), keeping first-run startup silent; the toggle gates the
    // whole entry: disabled, the file is not even read, and what is
    // on disk waits untouched for a future launch.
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
            if is_config_change_event(&event) {
                let _ = config_tx.send(());
            }
        }) {
            Ok(watcher) => watcher,
            Err(err) => return eprintln!("dropterm: config watcher failed: {err:?}"),
        };
        if let Err(err) = watcher.watch(&watch_dir, notify::RecursiveMode::NonRecursive) {
            return eprintln!("dropterm: config watch failed: {err:?}");
        }
        println!("dropterm: config watcher armed on {}", watch_dir.display());
        // The themes dir's own non-recursive watch: the config
        // watcher above never sees subdirectory events, so a dropped
        // or edited scheme file would be invisible without this second
        // arm on the same channel. A missing dir is the first-run
        // norm, not an error: no watch, no line (the config-dir
        // watcher still sees the `themes/` mkdir itself, and the echo
        // rescan arms nothing; the files inside land on the next
        // trigger).
        if themes_dir.is_dir() {
            if let Err(err) = watcher.watch(&themes_dir, notify::RecursiveMode::NonRecursive) {
                eprintln!("dropterm: themes watch failed: {err:?}");
            } else {
                println!("dropterm: themes watcher armed on {}", themes_dir.display());
            }
        }
        std::thread::park();
    });
    // The Lua plugin host: channels only at boot, no thread until
    // the first work item, which the first pump's startup mark sends
    // in every session. The host carries the binary's embedded
    // plugins beside the dir, the one construction that does. The
    // watcher thread parks holding the guard (the config watcher's
    // shape); a missing plugins dir arms nothing and prints nothing
    // (the theme-files posture).
    let mut lua_host = dropterm::core::lua_host::LuaHost::with_embedded(
        config_dir.join("plugins"),
        dropterm::core::plugins_manifest::core_plugins(),
    );
    // The clipboard watch is armed here and nowhere else, over the
    // live compositor's data-control. It stays inert until the shell
    // feeds it a permitted set, so a session where no plugin declares
    // `clipboard-watch` opens no connection.
    lua_host.watch_clipboard(dropterm::core::clipboard::data_control_sessions());
    // The watcher's shell-side wake: the same notify callback that
    // queues the host's Reload pings the shell's manifest channel, so
    // the advertising rows re-merge at the same reload the
    // interpreter feels.
    let (manifest_wake_tx, manifest_wake) = std::sync::mpsc::channel::<()>();
    if let Some(plugins_watcher) = lua_host.watch_plugins_dir(manifest_wake_tx) {
        std::thread::spawn(move || {
            let _guard = plugins_watcher;
            std::thread::park();
        });
    }
    // The band's font: the terminal's own resolved family, the same
    // configured-name resolution every pane's host performs, resolved
    // once here (the band is the terminal speaking about itself, in
    // its own voice).
    let band_configured = config.font_name.trim();
    let band_font = gpui::Font {
        family: crate::terminal::host::resolve_family(
            cx.text_system(),
            (!band_configured.is_empty()).then_some(band_configured),
        )
        .into(),
        ..gpui::Font::default()
    };
    // The executor the shell runs under, the cfg-picked backend.
    // Linux threads the session verdict into the layer-shell
    // translation's strategy; mac seeds the PopUp translation with
    // the platform's display list (each display's `visible_bounds`),
    // the same read that seeds the machine's retained output below,
    // the measure-free show: no probe window ever opens.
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
    // The chrome takes the restored session's active tab before any
    // window opens: the boot apply above is the global theme, and a
    // session restored onto a profile's tab wears that tab's scheme.
    shell.update(cx, Shell::follow_active_theme);
    // The served placement's cell is handed over here and not through
    // `Shell::new`: the constructor's list is at clippy's ceiling, and
    // no test scaffold needs the cell. The hand-over publishes the
    // placement the shell booted with.
    shell.update(cx, |shell, _| shell.serve_placement(placement));
    // The mac backend's retained output: the primary display's usable
    // size, display metadata standing in for the measuring pass the
    // spec's measure-free ruling removed. The machine's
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
        // The summon key's boot arm: the registrar is created here,
        // on the run callback's main thread, where the manager's
        // Carbon handler lands on the application event target GPUI's
        // NSApp loop services. The fired-key handler feeds the pump's
        // queue, and the config's chord registers before the first
        // frame. Refusals surface in the drawer's field; the verbs
        // keep working regardless.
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
    // The drop-down's retained output: the first display's usable
    // size, from the same read the executor was seeded with, the
    // measure-free show, the mac backend's shape. The plain-window
    // seed below stays Linux's.
    #[cfg(target_os = "windows")]
    if seed_popup_output(cx, &shell, &displays).is_err() {
        eprintln!("dropterm: no display available to size the popup under; exiting");
        cx.quit();
        return;
    }
    // The display list's live re-read: the subscription stays armed
    // on the shell, its callback re-seeding the executor's list when
    // a display connects, disconnects, or changes. The
    // show-from-hidden aim reads fresh anyway; this keeps a SHOWN
    // surface's later edits honest.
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
    // The summon key's boot arm: the mac arm's four steps, on the
    // run callback's main thread before the first frame. The
    // manager's RegisterHotKey lands on the message loop GPUI's
    // Windows backend services, the fired-key handler feeds the
    // pump's queue, and the config's chord registers before the
    // first frame. Refusals surface in the drawer's field; the verbs
    // keep working regardless.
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
    // the measuring pass (no measuring surface exists for a toplevel,
    // and the layer path's fractional-safe stretch has no Normal
    // twin). The layer path never reads display metadata (its probe
    // is the fractional-safe read); this is the one mode-gated
    // exception.
    #[cfg(target_os = "linux")]
    if seed_window_mode_output(cx, &shell, surface_mode).is_err() {
        eprintln!("dropterm: no display available to size the plain window under; exiting");
        cx.quit();
        return;
    }
    #[cfg(target_os = "linux")]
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
                handle_display_change(cx, &shell);
            }));
        });
    }
    // The keyboard's shell verbs ride the weak handle: the boot-time
    // fleet (the first tab and every restored pane) predates the
    // shell entity, so the panes adopt their owner here. Every later
    // spawn path adopts at its own boot_pane site.
    let boot_panes: Vec<_> = shell.read(cx).panes.values().cloned().collect();
    let weak = shell.downgrade();
    for pane in boot_panes {
        pane.update(cx, |pane, _| pane.adopt_shell(weak.clone()));
        // The boot fleet gets its Lua inlet in the same pass, because
        // the gate fact lives on the shell.
        if let Some(bus) = shell.read(cx).lua_bus.clone() {
            pane.update(cx, |pane, _| pane.set_lua_bus(bus));
        }
    }
    // The onboarding wizard asks each setup question once, consulted
    // here at cold boot only: a warm forward exits at the
    // single-instance seam before GPUI boots, and Shell::new must
    // stay window-free for the test host. The model decides
    // (`core::onboarding::landing`): the first owed page opens,
    // nothing owed opens nothing.
    crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
    // The wizard's GNOME Shell extension page: the consultation
    // follows the onboarding one, both read the shell at App level,
    // and no gate stands between them (the old ask waited for the
    // summon page to settle, which it never did off COSMIC). Boot
    // does not wait on the Shell's answer; the tick applies it when
    // it comes.
    #[cfg(target_os = "linux")]
    start_shell_extension_look(cx, &shell, LookPurpose::Boot);
    // The tick: 100 ms of verb drain and frame pump, holding the
    // shell entity strongly for the app's lifetime (the surface's
    // windows come and go; the shell owns the machine and must
    // not).
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            cx.update(|cx| {
                let pumped = shell.update(cx, Shell::pump);
                shell.update(cx, Shell::apply_pending_theme);
                shell.update(cx, Shell::apply_pending_opacity);
                shell.update(cx, Shell::apply_pending_binds);
                shell.update(cx, Shell::apply_pending_font);
                // The backdrop's reconcile on the same apply point:
                // nothing is staged, each pane's hand is a no-op while
                // it already carries its bake.
                shell.update(cx, Shell::reconcile_backdrops);
                // The strip's reconcile on the same apply point, the
                // same staged-free shape: the fleet's hands are no-ops
                // while the panes carry the config's flag.
                shell.update(cx, Shell::reconcile_scrollbars);
                shell.update(cx, Shell::drain_completions);
                shell.update(cx, Shell::pump_session_save);
                // panel-bands: the band state file's debounced write,
                // on the same apply point.
                shell.update(cx, |shell, _| shell.pump_panels_save());
                shell.update(cx, Shell::sync_tab_titles);
                // The tab titles sync on the same apply point: each
                // pane's report and cwd polled, re-resolved through
                // core only on a move.
                shell.update(cx, |shell, _| shell.push_tabs_mirror());
                shell.update(cx, |shell, _| shell.push_tabs_snapshot());
                // The tab snapshot's push, right behind the mirror: the
                // fleet's rows cross whenever one differs from the last
                // push, so `tabs.list()` answers the fleet as it stands,
                // in the strip's order.
                shell.update(cx, |shell, _| shell.push_tab_labels());
                // The labels mirror's push, beside the tabs mirror:
                // each labelled tab's pair crosses to the host whenever
                // the set changes, so a command run's ctx carries
                // `label`.
                shell.update(cx, |shell, _| shell.push_panels_mirror());
                shell.update(cx, Shell::poll_tab_attention);
                shell.update(cx, Shell::refresh_status_band);
                // The rail's two gap lines, said when their lists
                // change. Once per tick, so a burst of changes costs
                // one line. The left rail's beside them, on the same
                // tick.
                shell.update(cx, |shell, _| {
                    for line in shell
                        .note_rail_sections()
                        .into_iter()
                        .chain(shell.note_left_rail_sections())
                    {
                        println!("{line}");
                    }
                });
                shell.update(cx, Shell::refresh_reveal_flash);
                shell.update(cx, Shell::clear_activity_on_show);
                // A shell exit closes its tab ungated: pane teardown
                // and the never-empty respawn apply here, where the
                // App context lives.
                for id in pumped.exited {
                    shell.update(cx, |shell, cx| shell.close_now(id, cx));
                }
                // The forwarded tab verbs apply at the same point:
                // pane spawning needs the App context, and the verbs'
                // own show halves ride the window actions the same
                // funnel produces.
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
                // that mounts it). The scaffold's keep-frames-flowing
                // notify made the shown surface repaint ten times a
                // second busy or idle.
            });
        }
    })
    .detach();
}

/// The module's production text: the root's, then every area file's
/// directly under `app_shell/` — what the module-wide source pins
/// read, so a phrase count survives the areas leaving the root.
#[cfg(test)]
fn module_text() -> String {
    let mut text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
            .expect("the shell's root beside the crate root");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app_shell");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .expect("the shell's directory beside the crate root")
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "tests.rs")
        })
        .collect();
    names.sort();
    for path in names {
        text.push('\n');
        text.push_str(
            &std::fs::read_to_string(&path).expect("the area file beside the crate root"),
        );
    }
    text
}

// Linux-only: the suite pins the layer-shell strategy's shell
// behaviors, the measuring show's pre-grant frames, the probe
// windows, the walks' evidence rows. The mac backend's own
// translation tests live beside its executor; the shell suite
// migrates target-by-target as the mac focus and drag paths are
// verified.
#[cfg(all(test, target_os = "linux"))]
mod tests;

// The drag edge's tests, on every target. The shell suite above is
// Linux-gated, so the mac drag path had no headless coverage, and
// the stuck drag that motivated these lived exactly there: a
// release-only drag that still applied live, each apply recreating
// the window and losing the release. These need no live session: a
// paneless shell, the show derived through the real executor, and
// the production capture canvas. Windows joins the gate with the
// drop-down's boot seed pin: the only Windows-reachable shell
// behavior before the walk.
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod drag_tests;
