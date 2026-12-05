// SPDX-License-Identifier: GPL-3.0-only

//! The terminal pane view (gpui-terminal Task 1): the render entity
//! that owns the engine's [`Terminal`], drives it on the same paths
//! the libcosmic widget drives (resize on view-size change,
//! `update()` on wakeup, `set_focused` for the caret) and paints
//! projected grid rows through GPUI's shaper — one shaped line per
//! row, its width forced to the cell grid, its runs carrying the
//! scheme's colors and the cell attributes.
//!
//! Damage discipline (the chunk's planning ruling): frames are
//! demanded by content, not by a clock — the event pump notifies on
//! the engine's wakeups (PTY output) and on the view's own state
//! changes, and an idle pane paints nothing new. Within a frame the
//! per-row shaping rides GPUI's layout cache, so unchanged rows
//! re-shape as cache hits.
//!
//! The paint closures cannot hold `&mut` pane state (GPUI elements
//! are `'static`), so the walk's evidence dedup lives in a shared
//! [`WalkLog`] the closures own a handle to.

use std::sync::{Arc, Mutex};

use alacritty_terminal::event::Event as TermEvent;
use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::color::Colors;
use gpui::{
    App, Context, Entity, FontWeight, Pixels, TextAlign, UnderlineStyle, canvas, div, fill, point,
    prelude::*, px,
};
use gpui_component::ActiveTheme as _;
use tokio::sync::mpsc;

use dropterm::core::context_menu::{MenuSite, word_at};
use dropterm::core::keybinds::{LINK_MODIFIER, ModifierName};
use dropterm::core::links::{LinkHit, tooltip as link_tooltip};
use dropterm::core::tabs::TabId;
use dropterm::core::terminal::Terminal;
use dropterm::core::terminal::TerminalOptions;
use dropterm::core::terminal::mouse_reporter::{
    self, MouseReporter, PointerButton, PointerEvent, PointerModifiers, PointerScrollDelta,
};

use alacritty_terminal::index::Column;

use super::clipboard;
use super::grid::{self, StyledRun};
use super::input::{self, Chord, KeyInput, KeyModes, TermAction};
use super::selection::{self, ClickKind};
use super::suggest;

gpui::actions!(dropterm_gpui, [TerminalTab, TerminalBackTab]);

/// The pane's Tab claim (key-delivery B3): the Kit Root registers a
/// global-path `"tab"`/`"shift-tab"` focus-traversal binding in its
/// own Root context (gpui-base `root.rs:44`), and a consumed binding
/// returns before any key listener runs — so a pane that claims
/// nothing never sees bare Tab, whatever the compositor delivered
/// (A1's ten silent presses). The pane is a text surface over a
/// shell: it answers by binding the same keystrokes in its own
/// deeper "Terminal" context and forwarding them into
/// [`TerminalPane::on_key`] — the exact path letters take, so the
/// suggest menu's Accept-first routing, the chord table, and every
/// other rule apply unchanged, while non-terminal surfaces (settings
/// inputs, dialogs) keep the Root's traversal.
pub(crate) fn bind_pane_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", TerminalTab, Some("Terminal")),
        gpui::KeyBinding::new("shift-tab", TerminalBackTab, Some("Terminal")),
    ]);
}

/// The keystroke a tab press arrives as when the claim forwards it:
/// the platform's own construction shape (key "tab", shift carried on
/// the modifiers, no `key_char` — a control character).
fn tab_keystroke(shift: bool) -> gpui::Keystroke {
    gpui::Keystroke {
        key: "tab".to_string(),
        modifiers: gpui::Modifiers {
            shift,
            ..Default::default()
        },
        key_char: None,
    }
}

/// Whether a persisted modifier name is held in a key or mouse
/// event's modifiers - the name-to-flag mapping `chord` applies
/// (`input.rs`), read the other way (link-open: the link modifier
/// turns a click into an open).
fn modifier_held(modifier: ModifierName, held: gpui::Modifiers) -> bool {
    match modifier {
        ModifierName::Ctrl => held.control,
        ModifierName::Shift => held.shift,
        ModifierName::Alt => held.alt,
        ModifierName::Super => held.platform,
    }
}

/// The walk evidence rows' dedup state (the last logged grid and
/// caret cells — one row per change, not per frame).
#[derive(Default)]
pub(crate) struct WalkLog {
    grid: Option<(usize, usize)>,
    caret: Option<(usize, usize)>,
    rows: Vec<String>,
    /// The last logged ghost's visible string (the ghost rows'
    /// evidence: one line per change the suggestion makes).
    ghost: Option<String>,
    /// The last logged menu shape (its row count and selection: one
    /// line per change the menu makes).
    menu: Option<(usize, usize)>,
    /// The image ids whose placement has been logged (the images
    /// rows' evidence: one line per placed image, not per frame).
    placed_images: Vec<u64>,
}

/// A pane's handed-up signal to the shell that owns the tab fleet:
/// the Hide action (the shell's tick runs the machine's hide funnel)
/// and the engine's own exit request (the tabs slice's ungated close
/// — a shell exit never confirms). The standalone walk pane has no
/// shell and only logs.
pub(crate) enum PaneSignal {
    Hide,
    /// The pane's terminal exited; the tab closes through the
    /// ungated tail, never the confirm gate.
    Exited(TabId),
    /// The pane pasted clipboard image bytes (paste-image spec,
    /// PI-1): the cache file's path already pasted as text at the
    /// prompt; the shell records the ledger row on the pane's tab
    /// (the pasted-images chip's input — the panel itself rides the
    /// chrome slices).
    ImagePasted(TabId, std::path::PathBuf, Vec<u8>),
    /// The pane's image paste refused (the audit's F7): the cause
    /// rides to the shell, whose band narrates the verdict — the
    /// paste action's visible failure, never a silent one.
    PasteRefused(dropterm::core::status::PasteRefusal),
    /// The pane pasted text onto the grid (the covering report's
    /// completion): a plain text paste's trace is as visible as the
    /// image path's, so the shell drops whatever veil stands over
    /// the band — no ledger row, the text itself leaves none.
    TextPasted,
    /// The hovered link changed (link-hover spec): `Some` is the new
    /// hit, `None` the pointer left the last link. The tab rides the
    /// signal because the shell drains one shared channel for every
    /// pane; telling plugins about the hover is link-hooks, so the
    /// shell only logs for now.
    LinkHover(TabId, Option<LinkHit>),
    /// A link was opened from the pane (link-open spec): the Ctrl+
    /// click's release on the link its press took. The tab rides for
    /// `LinkHover`'s reason; the shell asks the plugins, then the
    /// core rules.
    OpenLink(TabId, LinkHit),
}

/// The pane's polled attention latch (the tab markers' input): bell
/// and output signals accumulate between the shell's polls, so a
/// storm of either reads as one row — the marker is a state, not a
/// counter — and a take hands the pair over and resets.
#[derive(Default)]
pub(crate) struct AttentionFlags {
    bell: bool,
    output: bool,
}

impl AttentionFlags {
    fn note_output(&mut self) {
        self.output = true;
    }

    fn note_bell(&mut self) {
        self.bell = true;
    }

    /// Hands the latched pair over — `(bell, output)` — and resets
    /// both for the next window.
    fn take(&mut self) -> (bool, bool) {
        let latched = (self.bell, self.output);
        self.bell = false;
        self.output = false;
        latched
    }
}

/// The pane's paint skin: everything one frame's paint needs beside
/// the engine itself, bundled so the render closures capture one
/// value and the paint functions stay under the argument budget.
#[derive(Clone)]
pub(crate) struct PaneSkin {
    colors: Colors,
    /// The background alpha (config `opacity`, 0–100 → 0.0–1.0).
    opacity_alpha: f32,
    /// The shown backdrop, when one is resolved (`None` at
    /// construction — a pane boots flat until the hand lands it).
    backdrop: Option<Backdrop>,
    /// The base render font (runs refine weight/style per cell).
    font: gpui::Font,
    /// Whether the scrollbar strip stands (config `scrollbar_visible`,
    /// terminal-scrollbar spec). `false` at construction — the boot's
    /// bake and the tick's fleet pass land the config's value through
    /// [`TerminalPane::set_scrollbar`], the opacity pattern.
    scrollbar: bool,
}

use super::backdrop::Backdrop;
/// The config `opacity` (0–100) as the paint alpha — the one math
/// the spawn's bake and the live retune share, so a mid-session
/// flip renders exactly what a fresh tab would. It lives in
/// [`super::backdrop`] (the bake computes the same expression).
use super::backdrop::opacity_alpha;

/// The live grid geometry one frame paints with.
struct GridGeometry {
    font_size: Pixels,
    cell_width: Pixels,
    cell_height: Pixels,
}

/// The link under the pointer: the hit and the window point its
/// tooltip anchors to (the pointer's x, the hovered row's bottom
/// edge, so the tooltip opens under the link's own row). Private to
/// the pane; the shell hears the hit alone.
struct Hover {
    hit: LinkHit,
    /// The pointer's x and the hovered row's bottom edge — the
    /// tooltip request's anchor.
    anchor: gpui::Point<gpui::Pixels>,
}

/// The pane view: one engine terminal, its resolved scheme, and the
/// base font the host measured the cell through.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the pane's own state flags: each bool is one independent switch the frame and the pointer paths read (a drag, a reported gesture, a pointer inside, a reveal timer, a strip hover); regrouping changes none of their truths"
)]
pub(crate) struct TerminalPane {
    pub(crate) terminal: Arc<Mutex<Terminal>>,
    skin: PaneSkin,
    /// The shell's latest title report (stored now, consumed when
    /// the tab chrome slices land).
    title: Option<String>,
    walk_log: Arc<Mutex<WalkLog>>,
    /// The inline-image pixels-to-handles cache (gpui-parity Task 2):
    /// one `RenderImage` per engine image id, shared into the paint
    /// closure like the walk log.
    image_cache: Arc<Mutex<super::images::ImageCache>>,
    /// The pane's window-space origin the last frame painted — the
    /// pointer handlers' window→pane conversion input. GPUI's mouse
    /// events carry window coordinates (the status band's own
    /// conversion is the precedent), and the pane sits below the
    /// bands; zero until the first frame paints.
    viewport_origin: Arc<Mutex<gpui::Point<Pixels>>>,
    /// The pane's visible rows as their last shaping left them, kept
    /// across frames so a standing row is never shaped again (the
    /// kept rows' own section below); shared into the paint closure
    /// like the origin.
    kept_rows: Arc<Mutex<KeptRows>>,
    /// The effective chords (defaults + the config overlay), swapped in
    /// place by [`Self::set_binds`] when the config's key map changes.
    binds: std::collections::HashMap<Chord, TermAction>,
    /// The pane's engine options, retained for the zoom pass's
    /// `set_config` (the metrics reapply *is* the zoom).
    options: TerminalOptions,
    /// The pane's focus handle — the keyboard routes here.
    focus: gpui::FocusHandle,
    /// The click-kind state machine's last click.
    click: Option<(ClickKind, std::time::Instant)>,
    /// Whether a left drag is extending the selection — armed by the
    /// press, ended by the release wherever it lands or by the first
    /// motion holding no button.
    dragging: bool,
    /// The wheel accumulator (fractional notches carry over).
    scroll_lines: f32,
    /// The xterm mouse-tracking encoder (core's, consumed): holds the
    /// motion-dedup cell and the wheel accumulation between events.
    reporter: MouseReporter,
    /// Whether the in-flight gesture belongs to a mouse-reporting
    /// program (the widget's `drag_in_flight` rule turned inside
    /// out: a reported press owns its whole gesture — release
    /// included — so a bypass that starts as a selection never hands
    /// the child a release it never saw).
    reporting_gesture: bool,
    /// The link a press with the link modifier took, held until its
    /// release (link-open spec): `Some` for exactly one press-to-
    /// release, and the release opens it only where it resolves to
    /// this same link.
    link_gesture: Option<LinkHit>,
    /// The link under the pointer, with its tooltip anchor (`None`
    /// when no link sits under it). Set on a hit change only — one
    /// lookup per motion, and the work (repaint, pane signal)
    /// happens only when the hit changed (link-hover spec).
    hovered: Option<Hover>,
    /// Whether the pointer stands inside the pane's frame: the
    /// render's recompute gate (a scrolled or rewritten screen
    /// re-answers the hover before the frame is built) and the
    /// cursor-style's off switch outside.
    pointer_inside: bool,
    /// The pane's signals handed up to a shell that owns the tab
    /// fleet (`None` in the standalone walk harness — the Hide
    /// action only logs there).
    shell_signals: Option<std::sync::mpsc::Sender<PaneSignal>>,
    /// The Lua bus inlet (event-hooks spec), handed by the shell only
    /// when the plugins dir stood at boot. `None` — the no-plugins
    /// norm — means the pane's engine events never reach the channel
    /// at all: engine events arrive constantly, and nobody drains a
    /// channel whose host never spawned.
    lua_bus: Option<dropterm::core::lua_host::LuaHostHandle>,
    /// The owning shell, weak — the keyboard's shell verbs (tabs,
    /// settings, images, the band) update it from the key handler's
    /// own window, the menus' own callback shape. Weak by design:
    /// the shell's pane map owns this pane, so a strong handle would
    /// cycle; `None` until the shell adopts the pane (and forever in
    /// the standalone walk harness, where the verbs only log).
    shell: Option<gpui::WeakEntity<crate::app_shell::Shell>>,
    /// The pane's tab id (the Exited signal's address).
    id: TabId,
    /// The latched attention signals since the shell's last poll —
    /// the tab markers' input.
    attention: AttentionFlags,
    /// Whether a suggest-reveal timer sleeps in the task queue
    /// (suggest-delay spec, the libcosmic `reveal_armed` shape): one
    /// at a time; the fire drives one update and re-syncs against
    /// then-current truth.
    reveal_armed: bool,
    /// The focus/activation subscriptions and the window they stand
    /// on, wired on a render (they need a window): the engine's
    /// `set_focused` rides real focus changes, so the ghost and the
    /// menu dismiss on focus loss and the caret state tracks the
    /// keyboard. A listener belongs to the window it was registered
    /// on, and every hide destroys the drop-down's window while every
    /// show opens a new one — so the wiring follows the pane into
    /// each window it renders into ([`Self::wire_focus`]).
    focus_wiring: Option<(gpui::AnyWindowHandle, [gpui::Subscription; 3])>,
    /// The standing scrollbar drag (terminal-scrollbar spec): the
    /// press's y and the ratios it started from, the retired
    /// widget's `Dragging::Scrollbar` shape. `None` whenever no drag
    /// is armed; a press on the strip is the only armer.
    scrollbar_drag: Option<(f32, (f32, f32))>,
    /// Whether the pointer hovers the scrollbar strip (the thumb's
    /// widened draw), updated on every motion over the pane — the
    /// paint reads it beside the drag to pick the thumb's width.
    scrollbar_hovered: bool,
    /// Whether that hover sits on the thumb's own band rather than
    /// the track (terminal-scrollbar spec): the cursor's grab, and
    /// nothing else, reads it.
    scrollbar_thumb_hovered: bool,
}

impl TerminalPane {
    /// The shell's current OSC 0/2 report (`None` until the first,
    /// cleared by a reset) — the tab list's title input, polled by
    /// the shell's tick (the tracker the chrome slices consume).
    pub(crate) fn shell_title(&self) -> Option<String> {
        self.title.clone()
    }

    /// The program word this pane was spawned as (spawn truth, the
    /// session snapshot's `shell` input — read once at construction,
    /// never rewritten by `set_config`).
    pub(crate) fn spawn_program(&self) -> &str {
        &self.options.spawned_program
    }

    /// The engine's own working-directory read (the `/proc` cwd —
    /// the same input the libcosmic retitle path caches): the cwd
    /// title modes' input, polled by the shell's tick.
    pub(crate) fn working_directory(&self) -> Option<std::path::PathBuf> {
        self.terminal
            .lock()
            .expect("engine lock")
            .working_directory()
    }

    /// The shell this pane's PTY was spawned as (the engine's
    /// recorded pid) — the RAM watch's children feed, polled by the
    /// shell's tick (ram-telemetry).
    pub(crate) fn shell_pid(&self) -> Option<u32> {
        self.terminal.lock().expect("engine lock").shell_pid()
    }

    /// The engine's visible screen rows — the toggle-dump trace's
    /// read (`DROPTERM_TOGGLE_DEBUG`): the shell dumps the active
    /// pane's grid at every accepted surface action, under the
    /// engine lock, through this.
    pub(crate) fn visible_rows(&self) -> Vec<String> {
        self.terminal.lock().expect("engine lock").visible_rows()
    }

    /// What a context-menu open learns about the click
    /// (context-menu-rows spec): the word under the cell the pointer
    /// is on, the standing selection as Copy takes it, and the pane's
    /// working directory — the site the shell freezes into each plugin
    /// row's pick. `position` is the pointer's window point.
    pub(crate) fn menu_site(&self, position: gpui::Point<Pixels>) -> MenuSite {
        let position = self.pane_local(position);
        let terminal = self.terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (col, row) = selection::cell_in_grid(position.x.as_f32(), position.y.as_f32(), &size);
        // The rows lock the term themselves, so they are read first and
        // the selection in a block of its own: no term guard is ever
        // held across the other read's lock, which would hang the pane
        // on its first right-click.
        let word = word_at(&terminal.visible_rows(), col, row);
        let selection = {
            let term = terminal.term.lock();
            term.selection_to_string()
        };
        MenuSite {
            selection,
            word,
            cwd: terminal
                .working_directory()
                .map(|path| path.to_string_lossy().into_owned()),
        }
    }

    /// Whether the tab's foreground child is running (the engine's
    /// `/proc` foreground check) — the close gate's detection, read
    /// at request time so a mid-session toggle flip applies to the
    /// very next close.
    pub(crate) fn foreground_child_running(&self) -> bool {
        self.terminal
            .lock()
            .expect("engine lock")
            .foreground_child_running()
    }

    /// Hands the pane's latched attention signals over — `(bell,
    /// output)` since the last poll — and resets the latch (the
    /// shell's tick polls each pane).
    pub(crate) fn take_attention(&mut self) -> (bool, bool) {
        self.attention.take()
    }

    /// The rows the pane has re-shaped since its construction: a frame
    /// that paints a standing grid adds none, and neither does a switch
    /// back to the tab (the headless pins' read of the kept rows).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the headless pins read the kept rows through it; no runtime path counts shaping"
        )
    )]
    pub(crate) fn reshaped_rows(&self) -> u64 {
        self.kept_rows.lock().expect("kept rows lock").reshaped()
    }

    /// The pane's focus handle — the shell's modal hands the keyboard
    /// back through it when its confirmation resolves.
    pub(crate) fn focus_handle(&self) -> gpui::FocusHandle {
        self.focus.clone()
    }

    /// Build the pane around a live engine terminal. The caller
    /// owns the terminal's construction (PTY spawn included) and
    /// hands over the receiver half of the engine's event channel —
    /// [`Self::spawn_pump`] turns it into frame demand.
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "a Copy scheme table, moved once at the pane's construction; the pane owns it"
    )]
    #[expect(
        clippy::too_many_arguments,
        reason = "the pane's construction inputs beside the pump's channel: the id, the engine, the scheme trio, and the keybind overlay — a param struct would hide the spawn's one-shot shape"
    )]
    pub(crate) fn new(
        id: TabId,
        terminal: Arc<Mutex<Terminal>>,
        colors: Colors,
        opacity: u8,
        font: gpui::Font,
        binds: std::collections::HashMap<Chord, TermAction>,
        options: TerminalOptions,
        focus: gpui::FocusHandle,
    ) -> Self {
        {
            // The pane is the focused surface by construction (the
            // drawer holds the keyboard) — armed once so the very
            // first frame paints the caret.
            terminal.lock().expect("engine lock").set_focused(true);
        }
        Self {
            terminal,
            skin: PaneSkin {
                colors,
                opacity_alpha: opacity_alpha(opacity),
                backdrop: None,
                font,
                scrollbar: false,
            },
            title: None,
            walk_log: Arc::new(Mutex::new(WalkLog::default())),
            image_cache: Arc::new(Mutex::new(super::images::ImageCache::default())),
            viewport_origin: Arc::new(Mutex::new(point(px(0.), px(0.)))),
            kept_rows: Arc::new(Mutex::new(KeptRows::default())),
            binds,
            options,
            focus,
            click: None,
            dragging: false,
            scroll_lines: 0.,
            reporter: MouseReporter::default(),
            reporting_gesture: false,
            link_gesture: None,
            hovered: None,
            pointer_inside: false,
            shell_signals: None,
            lua_bus: None,
            shell: None,
            id,
            attention: AttentionFlags::default(),
            reveal_armed: false,
            focus_wiring: None,
            scrollbar_drag: None,
            scrollbar_hovered: false,
            scrollbar_thumb_hovered: false,
        }
    }

    /// The engine event pump: every wakeup is frame demand (PTY
    /// output arrived), and the rest of the events land their
    /// engine-side handling here — the `tab_actions` mirror for the
    /// events a single pane owns. Runs on GPUI's executor; tokio's
    /// unbounded channel needs no runtime of its own.
    #[expect(
        clippy::unused_self,
        reason = "the pump is the pane's own lifetime concern: a method on the pane it will outlive reads correctly at the construction site"
    )]
    pub(crate) fn spawn_pump(
        &mut self,
        mut events: mpsc::UnboundedReceiver<(TabId, TermEvent)>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            while let Some((_, event)) = events.recv().await {
                let _ = this.update(cx, |pane, cx| pane.on_event(event, cx));
            }
        })
        .detach();
    }

    /// The test thread's pump (pty-gate-harness): drain whatever the
    /// engine's foreign threads queued and apply each event through
    /// the same funnel the production pump uses — here, synchronously,
    /// so the only wakes the test scheduler ever sees are its own.
    #[cfg(test)]
    pub(crate) fn drain_deferred_events(
        &mut self,
        events: &mut mpsc::UnboundedReceiver<(TabId, TermEvent)>,
        cx: &mut Context<Self>,
    ) {
        while let Ok((_, event)) = events.try_recv() {
            self.on_event(event, cx);
        }
    }

    /// One engine event through the pane (the libcosmic app's
    /// `handle_term_event`, pared to the single-pane surface).
    #[expect(
        clippy::too_many_lines,
        reason = "the funnel: every engine arm beside its own gate, one match body — splitting it would scatter the funnel's one shape"
    )]
    fn on_event(&mut self, event: TermEvent, cx: &mut Context<Self>) {
        match event {
            TermEvent::Wakeup => {
                self.terminal.lock().expect("engine lock").needs_update = true;
                // Output latches an attention signal for the shell's
                // poll (the active tab's poll drops it — the markers
                // accrue only for inactive tabs).
                self.attention.note_output();
                self.arm_reveal_after_damage(cx);
                cx.notify();
            }
            TermEvent::Title(title) => {
                // Change-gated onto the bus (event-hooks spec): title
                // reports fire on every prompt, and the tap speaks
                // only when the latched title actually moves — a
                // repeat of the standing report forwards nothing.
                if self.title.as_deref() != Some(title.as_str()) {
                    forward_to_lua(
                        self.lua_bus.as_ref(),
                        self.id,
                        "title",
                        serde_json::json!({ "title": title.as_str() }),
                    );
                }
                self.title = Some(title);
            }
            TermEvent::ResetTitle => {
                // A reset forwards only when one was set (the same
                // change gate's clear leg).
                if self.title.is_some() {
                    forward_to_lua(
                        self.lua_bus.as_ref(),
                        self.id,
                        "title-reset",
                        serde_json::json!({}),
                    );
                }
                self.title = None;
            }
            TermEvent::Bell => {
                // The marker latches here (desktop notifications
                // arrive with the chrome slices).
                self.attention.note_bell();
                forward_to_lua(
                    self.lua_bus.as_ref(),
                    self.id,
                    "bell",
                    serde_json::json!({}),
                );
            }
            TermEvent::ClipboardStore(kind, text) => {
                // OSC 52 store: a program copying out (tmux's copy
                // mode, ssh forwarding), the copy-while-unfocused
                // class by nature. The seam picks the road by backend:
                // data-control on Wayland, which needs neither focus
                // nor serial; GPUI on X11, which gates nothing. The
                // paste cap rides every clipboard payload (ra-3): a
                // remote pushing past it is dropped, logged, never
                // served.
                let primary = kind == alacritty_terminal::term::ClipboardType::Selection;
                if let Some(refusal) = clipboard::classify_read(text.len()) {
                    println!(
                        "dropterm: osc52 store refused — {} bytes over the paste cap ({refusal:?}, primary={primary})",
                        text.len()
                    );
                } else {
                    println!(
                        "dropterm: osc52 store {} bytes (primary={primary})",
                        text.len()
                    );
                    clipboard::write(text, primary, false, cx);
                }
            }
            TermEvent::ClipboardLoad(kind, format) => {
                // OSC 52 load: a program asking for the clipboard —
                // the reply applies the engine's format closure to
                // the loaded text and lands in the asking PTY. An
                // empty clipboard still answers, formatted, never
                // silence (the clipboard-ownership spec's row).
                let primary = kind == alacritty_terminal::term::ClipboardType::Selection;
                println!("dropterm: osc52 load (primary={primary})");
                self.load_clipboard_reply(primary, format, cx);
            }
            TermEvent::ColorRequest(index, format) => {
                let terminal = self.terminal.lock().expect("engine lock");
                let rgb = terminal.effective_color(index);
                terminal.input_no_scroll(format(rgb).into_bytes());
            }
            TermEvent::PtyWrite(text) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .input_no_scroll(text.into_bytes());
            }
            TermEvent::TextAreaSizeRequest(format) => {
                let terminal = self.terminal.lock().expect("engine lock");
                let answer = format(terminal.size().into());
                terminal.input_no_scroll(answer.into_bytes());
            }
            TermEvent::InlineImage(params) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_inline_image(&params);
            }
            TermEvent::ApcPayload(payload) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_apc_payload(&payload);
            }
            // The zone marks' engine notes (shell-integration spec,
            // SI-4): engine only, no lua-bus forward — event-hooks'
            // vocabulary is not this module's.
            TermEvent::PromptStart => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_prompt_start();
            }
            TermEvent::CommandStart => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_command_start();
            }
            TermEvent::PromptExit(code) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_prompt_exit(code);
                // OSC 133;D onto the bus (event-hooks spec): the
                // command-finished report — the fork's arm carries
                // its code unconditionally (`PromptExit(u32)`,
                // verified against the carried fork at plan).
                forward_to_lua(
                    self.lua_bus.as_ref(),
                    self.id,
                    "child-exit",
                    serde_json::json!({ "code": code }),
                );
            }
            TermEvent::CurrentDirectory(url) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_current_directory(&url);
            }
            TermEvent::ProgressReport(state, value) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_progress_report(state, value);
            }
            TermEvent::ProgramStatus(body) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_program_status(&body);
            }
            TermEvent::FullReset => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_terminal_reset();
            }
            TermEvent::ChildExit(code) => {
                // Tab lifecycle (respawn-on-close) is the tabs
                // slice's; the exit is an evidence row until then.
                println!("dropterm: pane child exited ({code})");
            }
            // The pane owns no window-icon or mouse-cursor surface
            // yet, and blinking is off (the libcosmic build's rule —
            // the caret is a steady block).
            TermEvent::MouseCursorDirty | TermEvent::CursorBlinkingChange => {}
            // The engine's own shutdown request: the pane has no
            // app-level surface to route it through yet; the tabs
            // slice owns closes.
            TermEvent::Exit => {
                forward_to_lua(
                    self.lua_bus.as_ref(),
                    self.id,
                    "exit",
                    serde_json::json!({}),
                );
                self.signal_exit();
            }
        }
    }

    /// A shell exit hands its close up to the shell that owns the
    /// fleet (the walk pane has none and only logs): the tab closes
    /// through the ungated tail — never the confirm gate.
    fn signal_exit(&self) {
        match &self.shell_signals {
            Some(signals) => {
                let _ = signals.send(PaneSignal::Exited(self.id));
            }
            None => {
                println!("dropterm: pane exit request (no shell in the walk harness)");
            }
        }
    }

    /// An OSC 52 load's answer: read the asked selection (the
    /// regular clipboard synchronously through GPUI; the primary
    /// selection through GPUI on this thread on X11, or through one
    /// background data-control read on Wayland), apply the engine's
    /// format closure, and land the reply in the asking PTY — an
    /// empty clipboard still answers, formatted, never silence (the
    /// clipboard-ownership spec's row). An over-cap clipboard answers
    /// nothing: the reply would feed the whole payload into the PTY,
    /// and the paste cap rides every clipboard payload (ra-3).
    fn load_clipboard_reply(
        &mut self,
        primary: bool,
        format: std::sync::Arc<dyn Fn(&str) -> String + Sync + Send>,
        cx: &mut Context<Self>,
    ) {
        if !primary {
            let data = clipboard::read(cx);
            if clipboard::classify_read(data.as_ref().map_or(0, String::len)).is_some() {
                println!("dropterm: osc52 load reply refused — clipboard over the paste cap");
                return;
            }
            let reply = format(&data.unwrap_or_default()).into_bytes();
            let mut terminal = self.terminal.lock().expect("engine lock");
            terminal.input_no_scroll(reply);
            terminal.needs_update = true;
            return;
        }
        if clipboard::read_rides_gpui(clipboard::backend(), true) {
            if self.land_primary_clipboard_reply(clipboard::read_primary(cx), &format) {
                cx.notify();
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            let data = cx
                .background_executor()
                .spawn(async move { clipboard::read_primary_blocking() })
                .await;
            let _ = this.update(cx, |pane, cx| {
                if pane.land_primary_clipboard_reply(data, &format) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The primary half of an OSC 52 load's answer, on either road:
    /// the loaded text under the paste cap, formatted, into the asking
    /// PTY. Answers whether a reply landed; over the cap none does.
    fn land_primary_clipboard_reply(
        &self,
        data: Option<String>,
        format: &std::sync::Arc<dyn Fn(&str) -> String + Sync + Send>,
    ) -> bool {
        if clipboard::classify_read(data.as_ref().map_or(0, String::len)).is_some() {
            println!("dropterm: osc52 load reply refused — primary over the paste cap");
            return false;
        }
        let reply = format(&data.unwrap_or_default()).into_bytes();
        let mut terminal = self.terminal.lock().expect("engine lock");
        terminal.input_no_scroll(reply);
        terminal.needs_update = true;
        true
    }

    /// The reveal arm for the Wakeup point (suggest-delay spec, the
    /// libcosmic `arm_suggest_reveal_after_damage` port): damage just
    /// landed, but the update that re-steps the suggest model runs in
    /// the paint this notify schedules — the precise sync would read
    /// one state behind. So arm on the pane's own truth: a nonzero
    /// delay with suggestions on and no foreground child (output
    /// while a command runs can never withhold) arms the full-delay
    /// one-shot; the fire drives one update, and the next damage
    /// re-arms.
    fn arm_reveal_after_damage(&mut self, cx: &mut Context<Self>) {
        if self.reveal_armed
            || !self.options.autosuggestions_enabled
            || self.options.autosuggestions_delay_ms == 0
            || self.foreground_child_running()
        {
            return;
        }
        self.reveal_armed = true;
        let delay =
            std::time::Duration::from_millis(u64::from(self.options.autosuggestions_delay_ms));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |pane, cx| {
                // The fired sleep consumed itself: the engine update
                // it drives is the point — the idle fact resolves at
                // update()'s step site, so the ghost appears with no
                // new keystroke.
                pane.reveal_armed = false;
                pane.terminal.lock().expect("engine lock").needs_update = true;
                cx.notify();
            });
        })
        .detach();
    }

    /// The kit-inspector seat's answer (`ctrl-shift-i` in debug
    /// builds — the render-time registration beside this method is
    /// the whole story): the chord runs whatever our table owns on
    /// it, exactly as the key listener would have run it; a table
    /// that no longer owns the chord propagates, and the kit's
    /// inspector keeps the seat.
    #[cfg(debug_assertions)]
    fn on_kit_inspector(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let chord = gpui::Keystroke {
            key: "i".into(),
            key_char: None,
            modifiers: gpui::Modifiers {
                control: true,
                shift: true,
                ..gpui::Modifiers::default()
            },
        };
        match input::matched_action(&self.binds, &chord) {
            Some(action) if action.is_shell_verb() => {
                self.dispatch_shell_verb(action, window, cx);
            }
            Some(action) => {
                self.perform_action(action, cx);
            }
            None => cx.propagate(),
        }
    }

    /// The engine's focus flag over real focus changes (the
    /// libcosmic app's focus-event wiring): the ghost's eligibility,
    /// the menu's open state, and the caret's swap all ride
    /// `set_focused`, so the pane's handle gaining or losing the
    /// keyboard (the drawer, a modal, the window itself) and the
    /// window's own activation land on the engine. Wired on a render
    /// — the subscriptions need a window.
    ///
    /// Wired per window, never once: GPUI's focus listeners and
    /// activation observers are the registered window's own, and a
    /// hide destroys the drop-down's window where a show opens a new
    /// one. Wired once, a pane's flag froze at whatever it read when
    /// its first window died — a tab the user left before a hide
    /// stayed unfocused for the rest of the run, its ghost and menu
    /// silent while its caret and keys worked on (the owner's
    /// 2026-11-29 report). So a pane rendering into a window it is
    /// not wired to wires there, and seeds the flag with the keyboard
    /// it holds in this window: the listeners register pending and
    /// cannot see this frame's own focus event. A fresh pane's first
    /// wiring is `new`'s own arming, and stands.
    fn wire_focus(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let window_id = window.window_handle();
        if self
            .focus_wiring
            .as_ref()
            .is_some_and(|(wired, _)| *wired == window_id)
        {
            return;
        }
        let rewiring = self.focus_wiring.is_some();
        let focus = self.focus.clone();
        let on_focus = cx.on_focus(&focus, window, |pane, _window, cx| {
            let mut engine = pane.terminal.lock().expect("engine lock");
            engine.set_focused(true);
            drop(engine);
            cx.notify();
        });
        let on_blur = cx.on_blur(&focus, window, |pane, _window, cx| {
            let mut engine = pane.terminal.lock().expect("engine lock");
            engine.set_focused(false);
            drop(engine);
            cx.notify();
        });
        let on_activation = cx.observe_window_activation(window, |pane, window, cx| {
            let mut engine = pane.terminal.lock().expect("engine lock");
            engine.set_focused(window.is_window_active());
            drop(engine);
            cx.notify();
        });
        self.focus_wiring = Some((window_id, [on_focus, on_blur, on_activation]));
        if rewiring {
            let mut engine = self.terminal.lock().expect("engine lock");
            engine.set_focused(self.focus.is_focused(window));
        }
    }
}

/// Forward one engine event to the Lua bus, pane side (event-hooks
/// spec). Fire-and-forget into the host's command channel — the send
/// is the work item, the lazy contract — gated on plugins-dir
/// presence at the shell's handoff, so a no-plugins session forwards
/// nothing and the channel stays empty: engine events arrive
/// constantly, and nobody drains a channel whose host never spawned.
/// The payload gains the pane's `tab` id, the minimal correlation key
/// every event carries.
fn forward_to_lua(
    bus: Option<&dropterm::core::lua_host::LuaHostHandle>,
    tab: TabId,
    event: &str,
    payload: serde_json::Value,
) {
    let Some(bus) = bus else { return };
    let mut payload = payload;
    if let Some(fields) = payload.as_object_mut() {
        fields.insert("tab".to_owned(), serde_json::json!(tab.0));
    }
    bus.emit(event, payload);
}

impl TerminalPane {
    /// Swap the pane's scheme (gpui-theme Task 2, called by the
    /// shell's tick): the engine's config re-applies with the new
    /// colors — the zoom action's `set_config` seam — and the skin
    /// carries them to the next frame's paint, so a live scheme edit
    /// re-themes the terminal with the chrome.
    pub(crate) fn retheme(&mut self, colors: &Colors, cx: &mut Context<Self>) {
        let options = self.options.clone();
        {
            let mut engine = self.terminal.lock().expect("engine lock");
            engine.set_config(&options, colors);
            engine.needs_update = true;
        }
        self.skin.colors = *colors;
        cx.notify();
    }

    /// The colors the pane paints with now: the shell's live theme
    /// pass reads them to skip a pane already at its own resolution.
    pub(crate) fn colors(&self) -> &Colors {
        &self.skin.colors
    }

    /// Swap the pane's background opacity (the live-opacity fix,
    /// called by the tick's apply point): the alpha is paint-side
    /// only — the frame's whole use is `bg.a *= skin.opacity_alpha`
    /// — so the retune is the field swap and the notify, no engine
    /// call. The spawn's own bake and this pass share the one
    /// [`opacity_alpha`] math, so a live flip lands exactly what a
    /// fresh tab would render.
    pub(crate) fn set_opacity(&mut self, opacity: u8, cx: &mut Context<Self>) {
        self.skin.opacity_alpha = opacity_alpha(opacity);
        cx.notify();
    }

    /// Swap the pane's scrollbar strip (terminal-scrollbar spec,
    /// called by the boot's bake and the tick's fleet pass): the
    /// field swap and the notify, and an early return when the pane
    /// already carries it — an idle tick repaints nothing. The
    /// strip's width rides the frame's resize (the paint subtracts it
    /// from the granted bounds), so the flip reflows the grid the
    /// same way a window resize does.
    pub(crate) fn set_scrollbar(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.skin.scrollbar == visible {
            return;
        }
        self.skin.scrollbar = visible;
        // A drag on a leaving strip has nothing left to drag, and its
        // hover (and the grab cursor it feeds) leaves with it.
        self.scrollbar_drag = None;
        self.scrollbar_hovered = false;
        self.scrollbar_thumb_hovered = false;
        cx.notify();
    }

    /// Swap the pane's effective chords (keybind-clear KC5): the shell hands
    /// the fleet the config's new map, so a cleared, rebound, or
    /// reverted action reaches a tab that is already open. The key
    /// handler reads the field on each press, so nothing repaints and
    /// no engine call is needed.
    pub(crate) fn set_binds(&mut self, binds: std::collections::HashMap<Chord, TermAction>) {
        self.binds = binds;
    }

    /// The pane's effective chords, for the shell's pins that prove a
    /// standing pane is handed the config's new map.
    #[cfg(test)]
    pub(crate) fn binds(&self) -> &std::collections::HashMap<Chord, TermAction> {
        &self.binds
    }

    /// Swap the pane's shown backdrop (the boot and the tick's
    /// reconcile hand it in, G5): the field swap and the notify, and
    /// an early return when the pane already carries it — an idle
    /// tick repaints nothing. The identity is the bake's own: the
    /// same pixels `Arc`, the same fit, the same `show`.
    pub(crate) fn set_background(&mut self, backdrop: Option<Backdrop>, cx: &mut Context<Self>) {
        let same = match (&self.skin.backdrop, &backdrop) {
            (Some(held), Some(next)) => {
                Arc::ptr_eq(&held.image, &next.image)
                    && held.mode == next.mode
                    && held.show == next.show
            }
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.skin.backdrop = backdrop;
        cx.notify();
    }

    /// The backdrop the pane carries, for the pins: the mode and the
    /// bake's `show` read off it, the pixels' identity is the `Arc`.
    #[expect(
        dead_code,
        reason = "the boot and tick land in G5; the pins read it there"
    )]
    pub(crate) fn shown_backdrop(&self) -> Option<&Backdrop> {
        self.skin.backdrop.as_ref()
    }

    /// Swap the pane's render family (the live-font fix, called by
    /// the tick's apply point): the skin's paint font and the
    /// engine's measurement host land on the same pre-resolved name —
    /// the engine's `set_font_family` re-measures the cell through
    /// the host when the family actually changed, so the grid
    /// arithmetic follows the face. The spawn's own resolution and
    /// this pass share [`resolve_family`](super::host::resolve_family),
    /// so a live flip renders exactly what a fresh tab would.
    pub(crate) fn set_font_family(&mut self, family: &str, cx: &mut Context<Self>) {
        self.skin.font.family = family.into();
        {
            let mut engine = self.terminal.lock().expect("engine lock");
            engine.set_font_family(family);
        }
        cx.notify();
    }

    /// The live config pass (gpui-parity Task 1): fresh options from
    /// a config echo re-apply through the engine's `set_config`
    /// (spawn truth stays the pane's own — it is read once at
    /// construction and never rewritten), so a Behavior toggle or a
    /// delay edit applies at the next update with no respawn — the
    /// libcosmic config echo's own shape.
    pub(crate) fn apply_options(&mut self, options: TerminalOptions, cx: &mut Context<Self>) {
        let colors = self.skin.colors;
        {
            let mut engine = self.terminal.lock().expect("engine lock");
            engine.set_config(&options, &colors);
            engine.needs_update = true;
        }
        self.options = options;
        cx.notify();
    }

    /// The menu's entry into the pane's action funnel: the same
    /// [`perform_action`] a matched chord drives, exposed for the
    /// context menu's pane-routed picks (gpui-chrome) — the menu
    /// lands its clipboard/scrollback rows in the keybind's own
    /// path, never a parallel one.
    pub(crate) fn perform_term_action(&mut self, action: TermAction, cx: &mut Context<Self>) {
        self.perform_action(action, cx);
    }

    /// The paste-image road (paste-image spec, PI-1; the libcosmic
    /// handler's port): with no text offer standing, one image read,
    /// then the bytes land in the paste cache (core's exclusive-create
    /// write) and the FILE'S PATH pastes as text — the same channel a
    /// text paste uses, so bracketed paste rides unchanged. The read's
    /// road is the backend's: GPUI on the UI thread on X11, one
    /// data-control read off it on Wayland. The path is the paste's
    /// one grid trace; the ledger row records it shell-side through
    /// the [`PaneSignal::ImagePasted`] hand-up (the panel that lists
    /// rows rides the chrome slices).
    #[expect(
        clippy::unused_self,
        reason = "the pane's own funnel shape: called on the pane beside every other action, its body rides the spawned `this` the closure needs"
    )]
    fn paste_clipboard_image(&mut self, primary: bool, cx: &mut Context<Self>) {
        println!(
            "dropterm: pane action Paste{} — no text offer; trying the image road",
            if primary { "Primary" } else { "" }
        );
        if clipboard::read_rides_gpui(clipboard::backend(), primary) {
            let read = clipboard::read_image_gpui(cx, primary);
            cx.spawn(async move |this, cx| Self::land_image_paste(this, cx, read).await)
                .detach();
            return;
        }
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { clipboard::read_image_blocking(primary) })
                .await;
            Self::land_image_paste(this, cx, read).await;
        })
        .detach();
    }

    /// What an image paste does with its read, on either road: the
    /// bytes into the paste cache (that write off the UI thread, since
    /// the file can be megabytes) and the cached file's path through
    /// the engine's paste; the paste's honest silence when no image
    /// offer stood; the band's refusal chip on a refusal, the cache's
    /// own included.
    async fn land_image_paste(
        this: gpui::WeakEntity<Self>,
        cx: &mut gpui::AsyncApp,
        read: clipboard::ImageRead,
    ) {
        let bytes = match read {
            clipboard::ImageRead::Bytes(bytes) => bytes,
            clipboard::ImageRead::None => {
                println!("dropterm: paste image — no image offer either; nothing pasted");
                return;
            }
            clipboard::ImageRead::Refused(refusal) => {
                println!("dropterm: paste image refused — {refusal:?}");
                let _ = this.update(cx, |pane, _| {
                    if let Some(signals) = &pane.shell_signals {
                        let _ = signals.send(PaneSignal::PasteRefused(refusal));
                    }
                });
                return;
            }
        };
        let cached = cx
            .background_executor()
            .spawn(async move {
                dropterm::core::paste_cache::write_paste_image(&bytes).map(|path| (path, bytes))
            })
            .await;
        let Some((path, bytes)) = cached else {
            // The cache's own refusals (unresolvable cache dir, a
            // failed write) reach the same verdict the read-side
            // cap refusal does — the paste's one visible failure.
            println!("dropterm: paste image — the paste cache refused; nothing pasted");
            let _ = this.update(cx, |pane, _| {
                if let Some(signals) = &pane.shell_signals {
                    let _ = signals.send(PaneSignal::PasteRefused(
                        dropterm::core::status::PasteRefusal::Failed,
                    ));
                }
            });
            return;
        };
        let _ = this.update(cx, |pane, cx| {
            println!(
                "dropterm: paste image — {} pastes at the prompt ({} bytes cached)",
                path,
                bytes.len()
            );
            let mut engine = pane.terminal.lock().expect("engine lock");
            engine.paste(&path);
            engine.needs_update = true;
            drop(engine);
            if let Some(signals) = &pane.shell_signals {
                let _ = signals.send(PaneSignal::ImagePasted(
                    pane.id,
                    std::path::PathBuf::from(&path),
                    bytes,
                ));
            }
            cx.notify();
        });
    }

    /// The copy actions' shared body: the selection out of the engine,
    /// one write through the seam, which picks the road by backend.
    /// The chord just landed in the focused pane, so on Wayland the
    /// regular write satisfies GPUI's focus-plus-serial gate by
    /// construction (check 8's ruling), and the primary write takes
    /// data-control, which needs neither. On X11 both ride GPUI.
    fn copy_selection(&mut self, primary: bool, cx: &mut Context<Self>) {
        let text = {
            let terminal = self.terminal.lock().expect("engine lock");
            let term = terminal.term.lock();
            term.selection_to_string()
        };
        match text {
            Some(text) => {
                println!(
                    "dropterm: pane action Copy{} — {} bytes",
                    if primary { "Primary" } else { "" },
                    text.len()
                );
                clipboard::write(text, primary, !primary, cx);
            }
            None => {
                println!(
                    "dropterm: pane action Copy{} — nothing selected",
                    if primary { "Primary" } else { "" }
                );
            }
        }
    }

    /// The overlay lane's routing, before the byte translation
    /// (suggest-overlay spec): in rich mode with the overlays live, a
    /// showing menu's keys, the ghost's accepts, and the ghost's
    /// dismiss (Escape, the owner's 2026-11-30 ruling) are claimed
    /// here; every other press returns false and becomes the shell's
    /// bytes. The list's chord, plain Ctrl+Space (the owner's
    /// 2026-11-29 ruling), is claimed ahead of a showing menu's keys,
    /// so the closing press is consumed too; a declined open returns
    /// false like any other press. `native` and a stood-aside rich
    /// pane return false at once: no overlay claims a key there,
    /// whatever the engine's suggest state holds. True when the press
    /// is consumed.
    fn route_overlay_and_claim(
        &mut self,
        keystroke: &gpui::Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let (overlays_live, menu_open, equal_line) = {
            let engine = self.terminal.lock().expect("engine lock");
            // The two-stage Enter's pre-check (suggest-parity spec),
            // scraped only for a bare Enter: the typed line already
            // equals the selection, and the routing then
            // closes-and-processes so the Enter bytes run the line.
            let unmodified = !(keystroke.modifiers.control
                || keystroke.modifiers.alt
                || keystroke.modifiers.shift
                || keystroke.modifiers.platform);
            (
                engine.overlays_live(),
                engine.menu_is_open(),
                keystroke.key == "enter" && unmodified && engine.menu_selected_equals(),
            )
        };
        if !overlays_live {
            return false;
        }
        // The chord's toggle (owner ruling 2026-11-29), ahead of the
        // table: a Ctrl chord over a showing list reads CloseThenProcess
        // there, which would hand the closing press to the shell (C2). A
        // declined open falls through to on_key's NUL block (C1).
        if suggest::menu_chord(keystroke) {
            let consumed = self.terminal.lock().expect("engine lock").menu_toggle();
            if consumed {
                cx.notify();
            }
            return consumed;
        }
        // Escape is the lane's dismiss key (the owner's 2026-11-30
        // ruling), read once for the menu's arm and the closed-menu's.
        let dismiss = suggest::dismisses_ghost(&keystroke.key, keystroke.modifiers);
        // While the menu shows the table decides first. A press it
        // consumes ends here; one it keeps open, or closes before its
        // own meaning runs, falls through to the rest of the lane's
        // routing (the ghost's dismiss and accept), and then to the
        // bytes.
        if menu_open && self.route_overlay_menu_press(keystroke, equal_line, cx) {
            // The menu's own Escape closed the list: the ghost falls
            // with it, one press clearing both overlays.
            if dismiss {
                self.dismiss_ghost(cx);
            }
            return true;
        }
        // Escape with the menu closed: a showing ghost darkens until
        // the line changes and the press is DropTerm's; with nothing
        // showing the press falls through as the shell's own Escape.
        if dismiss && self.dismiss_ghost(cx) {
            return true;
        }
        // Tab while closed (the owner's 2026-11-29 ruling: types at
        // once, or steps aside): the engine collects the rows and
        // types the letters every extending row shares, the list
        // standing over what remains; with nothing to type it writes
        // nothing, and the press falls through to the shell's own Tab
        // verbatim. Bare Tab alone claims (tab-surface OQ-1):
        // Shift+Tab is the shell's back-tab while the menu is closed.
        if !menu_open && suggest::opener_claims_tab(keystroke) {
            let typed = self.terminal.lock().expect("engine lock").menu_tab();
            if typed {
                cx.notify();
            }
            return typed;
        }
        // The ghost's accepts (the settled set): bare Right takes the
        // whole showing, Alt+Right one word — only while a suggestion
        // shows. The engine's own line-end gate keeps a mid-line
        // cursor from showing one.
        if let Some(kind) = suggest::accept_kind(&keystroke.key, keystroke.modifiers) {
            let mut engine = self.terminal.lock().expect("engine lock");
            if engine.suggestion().is_some() {
                println!("dropterm: pane accept {kind:?} — the showing suffix lands");
                engine.accept_suggestion(kind);
                engine.needs_update = true;
                drop(engine);
                cx.notify();
                return true;
            }
        }
        false
    }

    /// The ghost's dismiss (the owner's 2026-11-30 ruling): a showing
    /// ghost darkens until the line changes, nothing is written, and
    /// the frame changed - the repaint now. True when a ghost showed.
    fn dismiss_ghost(&mut self, cx: &mut Context<Self>) -> bool {
        let mut engine = self.terminal.lock().expect("engine lock");
        if !engine.dismiss_suggestion() {
            return false;
        }
        println!("dropterm: pane dismiss — the ghost darkens until the line changes");
        engine.needs_update = true;
        drop(engine);
        cx.notify();
        true
    }

    /// One press against the showing menu (suggest-overlay spec):
    /// the restored table's decision applied over the lane — the
    /// navigation, the two-stage Enter, Tab's fill (letters typed, or
    /// the menu closed and the press yielded to the shell), and the
    /// close paths — with `KeepOpen`, `FillOrYield` on nothing to
    /// type, and `CloseThenProcess` falling through to the byte
    /// translation after their own side effects. True when the press
    /// is consumed here.
    fn route_overlay_menu_press(
        &mut self,
        keystroke: &gpui::Keystroke,
        equal_line: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // The produced character is the printable test's honest
        // input — the keystroke's first char, whatever produced it.
        let key_char = keystroke
            .key_char
            .as_deref()
            .and_then(|chars| chars.chars().next());
        let mut engine = self.terminal.lock().expect("engine lock");
        match suggest::menu_routing(
            &keystroke.key,
            keystroke.modifiers,
            true,
            key_char,
            equal_line,
        ) {
            Some(suggest::MenuRouting::Consume(key)) => {
                engine.menu_press(key);
                cx.notify();
                true
            }
            // DropTerm types the shared letters, or closes the menu
            // and yields the press: a yielded Tab falls through to
            // the translation below as the shell's own byte. Either
            // way the frame changed: the repaint now.
            Some(suggest::MenuRouting::FillOrYield) => {
                let typed = engine.menu_tab();
                cx.notify();
                typed
            }
            // The press closes the menu, then its own meaning runs
            // below (a claimed key's bytes, an action chord, the
            // equal line's Enter): the repaint now.
            Some(suggest::MenuRouting::CloseThenProcess) => {
                engine.menu_close();
                cx.notify();
                false
            }
            // The press is the shell's and the menu stays: the bytes
            // flow through the translation below, and the echo's
            // update re-collects the rows. No repaint here — the
            // flowing press brings its own.
            Some(suggest::MenuRouting::KeepOpen) | None => false,
        }
    }

    /// The text half of a paste action: the capped read, then the
    /// engine paste, the image road on silence, the band's verdict
    /// chip on refusal (ra-3: text offers carry the paste cap images
    /// already had). The regular read is GPUI's on either backend.
    /// The primary read's road is the backend's: GPUI on this thread
    /// on X11, one background data-control read on Wayland.
    fn paste_text_action(&mut self, primary: bool, cx: &mut Context<Self>) {
        if !primary {
            match clipboard::read_text_capped(cx) {
                clipboard::TextRead::Text(text) => {
                    println!(
                        "dropterm: pane action Paste — {} bytes through the engine's paste",
                        text.len()
                    );
                    let mut engine = self.terminal.lock().expect("engine lock");
                    engine.paste(&text);
                    engine.needs_update = true;
                    drop(engine);
                    if let Some(signals) = &self.shell_signals {
                        let _ = signals.send(PaneSignal::TextPasted);
                    }
                    cx.notify();
                }
                clipboard::TextRead::None => self.paste_clipboard_image(false, cx),
                clipboard::TextRead::Refused(refusal) => {
                    println!("dropterm: paste text refused — {refusal:?}");
                    if let Some(signals) = &self.shell_signals {
                        let _ = signals.send(PaneSignal::PasteRefused(refusal));
                    }
                }
            }
            return;
        }
        // The primary read's road is the backend's (the method's doc).
        if clipboard::read_rides_gpui(clipboard::backend(), true) {
            println!("dropterm: pane action PastePrimary — GPUI read on this thread");
            self.paste_primary_text_outcome(clipboard::read_primary_text_capped_gpui(cx), cx);
            return;
        }
        println!("dropterm: pane action PastePrimary — data-control read");
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { clipboard::read_primary_text_capped() })
                .await;
            let _ = this.update(cx, |pane, cx| pane.paste_primary_text_outcome(read, cx));
        })
        .detach();
    }

    /// What a primary paste does with its read, on either road: the
    /// text through the engine's paste, the image road on silence,
    /// the band's refusal chip on a refusal.
    fn paste_primary_text_outcome(&mut self, read: clipboard::TextRead, cx: &mut Context<Self>) {
        match read {
            clipboard::TextRead::Text(text) => {
                println!(
                    "dropterm: paste primary — {} bytes through the engine's paste",
                    text.len()
                );
                let mut engine = self.terminal.lock().expect("engine lock");
                engine.paste(&text);
                engine.needs_update = true;
                drop(engine);
                if let Some(signals) = &self.shell_signals {
                    let _ = signals.send(PaneSignal::TextPasted);
                }
                cx.notify();
            }
            clipboard::TextRead::None => self.paste_clipboard_image(true, cx),
            clipboard::TextRead::Refused(refusal) => {
                println!("dropterm: paste primary text refused — {refusal:?}");
                if let Some(signals) = &self.shell_signals {
                    let _ = signals.send(PaneSignal::PasteRefused(refusal));
                }
            }
        }
    }

    /// One matched action through the pane — the terminal-view
    /// slice's execution (the libcosmic `perform_action` pared to
    /// the pane's own surface; clipboard lands with its task, the
    /// surface hide with the shell wiring).
    fn perform_action(&mut self, action: TermAction, cx: &mut Context<Self>) {
        match action {
            TermAction::Copy | TermAction::CopyPrimary => {
                self.copy_selection(matches!(action, TermAction::CopyPrimary), cx);
            }
            TermAction::Paste => self.paste_text_action(false, cx),
            TermAction::PastePrimary => self.paste_text_action(true, cx),
            TermAction::SelectAll => {
                println!("dropterm: pane action SelectAll (every row selected)");
                let mut engine = self.terminal.lock().expect("engine lock");
                engine.select_all();
                engine.needs_update = true;
            }
            TermAction::ClearScrollback => {
                println!("dropterm: pane action ClearScrollback (history dropped)");
                let mut engine = self.terminal.lock().expect("engine lock");
                engine.term.lock().grid_mut().clear_history();
                engine.needs_update = true;
            }
            TermAction::ScrollToBottom => {
                println!("dropterm: pane action ScrollToBottom (viewport at the bottom)");
                let mut engine = self.terminal.lock().expect("engine lock");
                engine.scroll(dropterm::core::terminal::TerminalScroll::Bottom);
                engine.needs_update = true;
            }
            TermAction::ZoomIn | TermAction::ZoomOut | TermAction::ZoomReset => {
                let mut terminal = self.terminal.lock().expect("engine lock");
                let adj = match action {
                    TermAction::ZoomIn => terminal.zoom_adj().saturating_add(1),
                    TermAction::ZoomOut => terminal.zoom_adj().saturating_sub(1),
                    _ => 0,
                };
                println!("dropterm: pane action {action:?} (zoom_adj {adj})");
                // The metrics reapply *is* the zoom: `set_config`
                // recomputes metrics from the live `zoom_adj` and
                // re-fires the cell resize from there.
                terminal.set_zoom_adj(adj);
                let options = self.options.clone();
                let colors = self.skin.colors;
                terminal.set_config(&options, &colors);
                terminal.needs_update = true;
                drop(terminal);
            }
            TermAction::Hide => {
                // Handed to the shell that owns the surface lifecycle
                // (its tick runs the machine's hide funnel); the
                // standalone walk pane has no shell and only logs.
                match &self.shell_signals {
                    Some(signals) => {
                        println!("dropterm: pane hide action -> the shell's funnel");
                        let _ = signals.send(PaneSignal::Hide);
                    }
                    None => {
                        println!("dropterm: pane hide action (no shell in the walk harness)");
                    }
                }
            }
            // The shell family never reaches the pane's own dispatch
            // (on_key routes every shell verb to the handoff first);
            // a future caller that lands here gets a log, never a
            // panic.
            action if action.is_shell_verb() => {
                println!("dropterm: pane action {action:?} (a shell verb off its keyboard route)");
            }
            // Exhaustiveness: every pane-owned variant is matched
            // above; the shell family is the guard arm.
            _ => {}
        }
        cx.notify();
    }

    /// The shell's adoption (the keyboard's shell verbs): the weak
    /// handle lands here once the shell entity exists — the boot
    /// loop over the restored fleet, and every spawn path after it.
    pub(crate) fn adopt_shell(&mut self, shell: gpui::WeakEntity<crate::app_shell::Shell>) {
        self.shell = Some(shell);
    }

    /// Take the Lua bus inlet from the shell's handoff (event-hooks
    /// spec): the shell calls this only when the plugins dir stood at
    /// boot — the pane never re-checks the dir, so the gate stays a
    /// boot-time fact.
    pub(crate) fn set_lua_bus(&mut self, bus: dropterm::core::lua_host::LuaHostHandle) {
        self.lua_bus = Some(bus);
    }

    /// One shell verb off the keyboard (the menus' own funnels): the
    /// pane matched the chord, the shell executes it. The dispatch
    /// runs *outside* this key handler's own pane lease — the verb
    /// handlers read and update panes freely (the new tab's active-
    /// cwd inherit, the close gate's running check, the duplicate's
    /// source read), and every one of those reads would panic
    /// "cannot read `TerminalPane` while it is already being updated"
    /// under the synchronous nesting, because this pane is on the
    /// lease stack for the whole dispatch (the `NewTab` walk's panic,
    /// the Ctrl+Shift+I drawer's sibling). `Window::defer` parks the
    /// verb to the effect flush — App-level with the key handler's
    /// own window, exactly the standing the menu and gear callbacks
    /// already hold, so the modal (close), the rename input, and the
    /// settings focus hand-off all work identically. The walk
    /// harness (no shell) logs, the Hide signal's own precedent.
    fn dispatch_shell_verb(
        &mut self,
        action: TermAction,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shell) = self.shell.as_ref().and_then(gpui::WeakEntity::upgrade) else {
            println!("dropterm: pane shell verb {action:?} (no shell in the walk harness)");
            return;
        };
        let pane = self.id;
        window.defer(cx, move |window, cx| {
            shell.update(cx, |shell, cx| shell.shell_verb(&action, pane, window, cx));
        });
    }

    /// One key press through the translation and its outcome.
    fn on_key(
        &mut self,
        keystroke: &gpui::Keystroke,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        // The walk affordance: the exact keystroke shape the platform
        // delivered (key, modifiers, key_char) — rig/VM input walks
        // set `DROPTERM_TRACE_KEYS=1` to see what actually arrives.
        if std::env::var_os("DROPTERM_TRACE_KEYS").is_some() {
            println!(
                "dropterm: key {:?} modifiers ctrl={} shift={} alt={} super={} key_char={:?}",
                keystroke.key,
                keystroke.modifiers.control,
                keystroke.modifiers.shift,
                keystroke.modifiers.alt,
                keystroke.modifiers.platform,
                keystroke.key_char
            );
        }
        let modes = {
            let terminal = self.terminal.lock().expect("engine lock");
            let term = terminal.term.lock();
            KeyModes {
                app_cursor: term
                    .mode()
                    .contains(alacritty_terminal::term::TermMode::APP_CURSOR),
                has_selection: term.selection.is_some(),
            }
        };
        // An owned chord never leaves the pane: the Kit's debug
        // bindings sit behind gpui's keymap phase — the inspector on
        // Ctrl+Shift+I in every debug build, colliding with the
        // Settings chord — so the app's own chords stop propagation
        // the moment they match (the shell verbs still route through
        // the handoff below, which runs before the return). Chords
        // the table does not own keep falling through; the inspector
        // stays reachable in dev on any unbound chord.
        let matched = input::matched_action(&self.binds, keystroke);
        if matched.is_some() {
            cx.stop_propagation();
        }
        // The overlay lane's routing, ahead of the byte translation:
        // in rich mode a showing menu's keys and the ghost's accepts
        // are DropTerm's; everything else falls through to the
        // shell's bytes.
        if self.route_overlay_and_claim(keystroke, cx) {
            return;
        }
        // The Space special case (the libcosmic widget's own,
        // verbatim): Ctrl+Space is the NUL press wherever nothing
        // above consumed it. In rich mode the list's toggle claims
        // the chord first (owner ruling 2026-11-29); a declined open
        // arrives here as the shell's own press — the translation's
        // own arm (the control-character rule cannot see a space),
        // never a swallow.
        if keystroke.key == "space" && keystroke.modifiers.control {
            let mut engine = self.terminal.lock().expect("engine lock");
            engine.input_scroll(b"\x00".to_vec());
            engine.needs_update = true;
            drop(engine);
            cx.notify();
            return;
        }
        match input::translate(keystroke, &self.binds, modes) {
            KeyInput::Bytes(bytes) => {
                // Escape's selection-cancel is the one swallow with a
                // visible side effect: clear it, repaint.
                if bytes.is_empty() && modes.has_selection {
                    self.terminal
                        .lock()
                        .expect("engine lock")
                        .term
                        .lock()
                        .selection = None;
                    self.terminal.lock().expect("engine lock").needs_update = true;
                    cx.notify();
                    return;
                }
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .input_scroll(bytes);
            }
            KeyInput::Action(action) => {
                if action.is_shell_verb() {
                    self.dispatch_shell_verb(action, window, cx);
                } else {
                    self.perform_action(action, cx);
                }
            }
            KeyInput::Scroll(scroll) => {
                println!("dropterm: pane scroll {scroll:?} (Shift+PageUp/Down/Home/End)");
                let mut engine = self.terminal.lock().expect("engine lock");
                engine.scroll(scroll);
                engine.needs_update = true;
                drop(engine);
                cx.notify();
            }
            KeyInput::Swallowed => {
                if modes.has_selection {
                    // The swallow-with-selection rule: cancel it.
                    self.terminal
                        .lock()
                        .expect("engine lock")
                        .term
                        .lock()
                        .selection = None;
                    self.terminal.lock().expect("engine lock").needs_update = true;
                    cx.notify();
                }
            }
        }
    }
}

impl TerminalPane {
    /// A pointer event's window-space position onto the pane's own
    /// coordinates (the conversion the cell arithmetic must run on):
    /// GPUI's mouse events carry window coordinates, and the pane
    /// sits below the bands: the painted origin is the frame's truth,
    /// captured fresh every frame by the paint.
    fn pane_local(&self, position: gpui::Point<Pixels>) -> gpui::Point<Pixels> {
        let origin = *self.viewport_origin.lock().expect("pane origin");
        let (x, y) = selection::pane_local(
            (position.x.as_f32(), position.y.as_f32()),
            (origin.x.as_f32(), origin.y.as_f32()),
        );
        point(px(x), px(y))
    }

    /// The child-owns-pointer gate (the widget's rule, verbatim): a
    /// mouse-reporting program owns the pointer unless Shift is held
    /// — the standard bypass so a selection can form under a
    /// mouse-grabbing editor — and a gesture that started bypassed
    /// stays bypassed (`reporting_gesture` false) so the child never
    /// sees a release for a press it never saw.
    fn pointer_child_owns(&self, shift: bool) -> bool {
        let mouse_reporting = {
            let terminal = self.terminal.lock().expect("engine lock");
            let term = terminal.term.lock();
            term.mode().intersects(TermMode::MOUSE_MODE)
        };
        mouse_reporting && !shift && !self.reporting_gesture
    }

    /// One pointer event the child owns through the core encoder, at
    /// the cell the position lands in (the window→pane conversion
    /// first — the position arrives in window coordinates).
    fn report_pointer(
        &mut self,
        event: PointerEvent,
        position: gpui::Point<gpui::Pixels>,
        modifiers: gpui::Modifiers,
    ) {
        let position = self.pane_local(position);
        let terminal = self.terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (col, row) = selection::cell_in_grid(position.x.as_f32(), position.y.as_f32(), &size);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "clamped cell coordinates over a grid far below the u32 row"
        )]
        let (col, row) = (col as u32, row as u32);
        mouse_reporter::report_mouse(
            &terminal,
            &mut self.reporter,
            &event,
            PointerModifiers {
                shift: modifiers.shift,
                alt: modifiers.alt,
                control: modifiers.control,
            },
            col,
            row,
        );
    }

    /// The link under a window position, if one stands there
    /// (link-open): the selection path's own conversion — `pane_local`,
    /// `cell_at`, `viewport_to_point` — ending in the engine's hit
    /// test. The link gesture's press and its release both resolve
    /// through this one door.
    fn link_at(&self, position: gpui::Point<Pixels>) -> Option<LinkHit> {
        let local = self.pane_local(position);
        let terminal = self.terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (col, row) = selection::cell_in_grid(local.x.as_f32(), local.y.as_f32(), &size);
        let point =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(row, Column(col)));
        terminal.link_under_point(point).map(|link| link.hit)
    }

    /// A press into the grid: a left press with the link modifier
    /// over a link is the pane's own (link-open); a mouse-reporting
    /// child takes the rest unless Shift is held; otherwise the left
    /// button runs the click-kind cycle, the selection anchor (or a
    /// Shift-press extending the standing one), and the drag arm.
    fn on_press(
        &mut self,
        button: gpui::MouseButton,
        position: gpui::Point<Pixels>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let neutral = match button {
            gpui::MouseButton::Left => PointerButton::Left,
            gpui::MouseButton::Middle => PointerButton::Middle,
            gpui::MouseButton::Right => PointerButton::Right,
            gpui::MouseButton::Navigate(_) => return,
        };
        if std::env::var_os("DROPTERM_TRACE_KEYS").is_some() {
            println!(
                "dropterm: press {neutral:?} at ({:.0},{:.0}) shift={}",
                position.x.as_f32(),
                position.y.as_f32(),
                modifiers.shift
            );
        }
        // Any new press spends a link gesture whose release never
        // came — the drag's lost-release rule, read for the gesture.
        self.link_gesture = None;
        let within_window = self
            .click
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() < std::time::Duration::from_millis(500));
        // The link gesture (link-open spec), taken ahead of the
        // reporting branch: a mouse-reporting program never sees the
        // press and the latch never sets. The press holds the link
        // for its release; a second inside the click window starts no
        // gesture, so a double Ctrl+click opens once.
        if neutral == PointerButton::Left
            && modifier_held(LINK_MODIFIER, modifiers)
            && let Some(hit) = self.link_at(position)
        {
            if !within_window {
                self.link_gesture = Some(hit);
                self.click = Some((ClickKind::Single, std::time::Instant::now()));
            }
            return;
        }
        if self.pointer_child_owns(modifiers.shift) {
            // `report_pointer` owns the window→pane conversion (it is
            // the one door every reported event — press, motion,
            // release — walks). Converting here too subtracted the
            // pane origin twice and anchored a mouse-grabbing
            // program's press a strip above and left of the pointer;
            // opencode's drag selection is the report that surfaced
            // it, its highlight starting rows above the press.
            self.reporting_gesture = true;
            self.report_pointer(PointerEvent::Pressed(neutral), position, modifiers);
            // The child process owns a right press while reporting is
            // active — the menu's default-mode rule read from the
            // child's side: stop the press here so the pane-hosting
            // context-menu wrap never opens over the child's bytes.
            if neutral == PointerButton::Right {
                cx.stop_propagation();
            }
            return;
        }
        if neutral != PointerButton::Left {
            return;
        }
        // The selection path's window→pane conversion (the status
        // band's own shape): the event arrives in window coordinates
        // and the cell arithmetic runs on the pane's own space. Only
        // the reporting branch above skips it — that path converts
        // once, inside `report_pointer`.
        let position = self.pane_local(position);
        // The scrollbar strip's claim (terminal-scrollbar spec):
        // while the strip stands, a press past the grid's width is
        // its — thumb drag or track jump — and never the selection's,
        // thumb or not. The strip is chrome, not text (the retired
        // widget's in-bounds guard); a mouse-reporting child already
        // left through the gate above, so reporting is untouched.
        if self.skin.scrollbar {
            #[expect(
                clippy::cast_precision_loss,
                reason = "surface px are far below 2^24: exact in f32"
            )]
            let grid_width = {
                let terminal = self.terminal.lock().expect("engine lock");
                terminal.size().width as f32
            };
            if position.x.as_f32() >= grid_width {
                self.on_scrollbar_press(position, cx);
                return;
            }
        }
        let (cell, geometry) = {
            let terminal = self.terminal.lock().expect("engine lock");
            let size = terminal.size();
            let (col, row) =
                selection::cell_in_grid(position.x.as_f32(), position.y.as_f32(), &size);
            (col, (size.cell_width, size.cell_height, row))
        };
        let (_, _, row) = geometry;
        let kind = selection::next_click_kind(self.click.map(|(kind, _)| kind), within_window);
        self.click = Some((kind, std::time::Instant::now()));
        self.dragging = true;
        {
            let mut terminal = self.terminal.lock().expect("engine lock");
            let location = terminal
                .viewport_to_point(alacritty_terminal::index::Point::new(row, Column(cell)));
            let side = selection::side_of(position.x.as_f32(), geometry.0);
            {
                let mut term = terminal.term.lock();
                if modifiers.shift
                    && let Some(ref mut standing) = term.selection
                {
                    standing.update(location, side);
                } else {
                    term.selection = Some(alacritty_terminal::selection::Selection::new(
                        selection::selection_kind_of(kind),
                        location,
                        side,
                    ));
                }
            }
            terminal.needs_update = true;
        }
        cx.notify();
    }

    /// A left press on the standing strip (terminal-scrollbar spec):
    /// on the thumb it arms the drag — the grab keeps its offset, the
    /// retired widget's rule; on the track it jumps first
    /// (`scroll_to` the press's ratio, the thumb centering on the
    /// press) and arms the same drag from the jumped ratios. Without
    /// scrollback the strip swallows the press and stands — chrome,
    /// never text.
    fn on_scrollbar_press(&mut self, position: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let geometry = {
            let terminal = self.terminal.lock().expect("engine lock");
            let ratios = terminal.scrollbar();
            let size = terminal.size();
            #[expect(
                clippy::cast_precision_loss,
                reason = "surface px are far below 2^24: exact in f32"
            )]
            ScrollbarGeometry::resolve(size.width as f32, size.height as f32, ratios)
        };
        let Some(geometry) = geometry else {
            return;
        };
        let (x, y) = (position.x.as_f32(), position.y.as_f32());
        if geometry.on_thumb(x, y) {
            // The thumb: the ratios stand, the grab keeps its offset.
            let start_scroll = {
                let terminal = self.terminal.lock().expect("engine lock");
                terminal.scrollbar()
            };
            if let Some(start_scroll) = start_scroll {
                self.scrollbar_drag = Some((y, start_scroll));
            }
        } else {
            // The track: jump first, then drag from the jumped
            // ratios — the press stays under the thumb's center.
            let start_scroll = {
                let terminal = self.terminal.lock().expect("engine lock");
                terminal.scroll_to(geometry.ratio_at(y));
                terminal.scrollbar()
            };
            if let Some(start_scroll) = start_scroll {
                self.scrollbar_drag = Some((y, start_scroll));
            }
        }
        self.scrollbar_hovered = true;
        self.scrollbar_thumb_hovered = geometry.on_thumb(x, y);
        cx.notify();
    }

    /// The strip-hover flag against this motion's pane-local point
    /// (terminal-scrollbar spec): the whole strip counts — the
    /// retired widget's hover — and the flag only moves the frame
    /// when it actually changes, so motion across the grid costs
    /// nothing.
    fn refresh_scrollbar_hover(&mut self, position: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if !self.skin.scrollbar {
            return;
        }
        let (hovered, on_thumb) = {
            let terminal = self.terminal.lock().expect("engine lock");
            let ratios = terminal.scrollbar();
            let size = terminal.size();
            let (x, y) = (position.x.as_f32(), position.y.as_f32());
            #[expect(
                clippy::cast_precision_loss,
                reason = "surface px are far below 2^24: exact in f32"
            )]
            ScrollbarGeometry::resolve(size.width as f32, size.height as f32, ratios)
                .map_or((false, false), |geometry| {
                    (geometry.in_strip(x), geometry.on_thumb(x, y))
                })
        };
        if self.scrollbar_hovered != hovered || self.scrollbar_thumb_hovered != on_thumb {
            self.scrollbar_hovered = hovered;
            self.scrollbar_thumb_hovered = on_thumb;
            cx.notify();
        }
    }

    /// One motion of the scrollbar drag (terminal-scrollbar spec):
    /// the pointer's y travels the ratios — the retired widget's
    /// `(y − start_y) / view_height + start_scroll`, `scroll_to`
    /// landing it. A scrollback flush mid-drag leaves the drag armed
    /// on a geometry-less strip; the next release (or lost-release
    /// motion) disarms it.
    fn drag_scrollbar(
        &mut self,
        position: gpui::Point<Pixels>,
        start_y: f32,
        start_scroll: (f32, f32),
        cx: &mut Context<Self>,
    ) {
        {
            let terminal = self.terminal.lock().expect("engine lock");
            let size = terminal.size();
            #[expect(
                clippy::cast_precision_loss,
                reason = "surface px are far below 2^24: exact in f32"
            )]
            let Some(geometry) = ScrollbarGeometry::resolve(
                size.width as f32,
                size.height as f32,
                terminal.scrollbar(),
            ) else {
                return;
            };
            let ratio = start_scroll.0 + (position.y.as_f32() - start_y) / geometry.pane_height;
            terminal.scroll_to(ratio);
        }
        cx.notify();
    }

    /// A motion: a reported gesture extends through the encoder
    /// (motion only encodes while a button holds — the reporter's
    /// own rule), a selection drag extends the selection — and a
    /// motion holding no button ends a drag whose release never
    /// reached the pane. Every motion carries the platform's own
    /// button state, so that is the drag's second word on its end:
    /// a release can be lost below the pane (gpui's wayland client
    /// drops a button event that follows a pointer leave) and the
    /// drag then followed the bare pointer as if Shift were held.
    /// A free motion (no drag stands, no button held) also tracks
    /// the hovered link — before the drag branch's work, and never
    /// while a gesture is in flight — and ends a link gesture the same
    /// way it ends a lost drag.
    fn on_motion(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        pressed: Option<gpui::MouseButton>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        if self.reporting_gesture {
            self.report_pointer(PointerEvent::Moved, position, modifiers);
            return;
        }
        // The scrollbar drag's own lost-release guard (the
        // selection's shape below): a motion holding no button ends
        // it wherever its release went.
        if self.scrollbar_drag.is_some() && pressed != Some(gpui::MouseButton::Left) {
            self.scrollbar_drag = None;
            self.refresh_scrollbar_hover(self.pane_local(position), cx);
            return;
        }
        if self.dragging && pressed != Some(gpui::MouseButton::Left) {
            if std::env::var_os("DROPTERM_TRACE_KEYS").is_some() {
                println!(
                    "dropterm: motion at ({:.0},{:.0}) holds no button while a drag stands — \
                     ending the drag (its release never reached the pane)",
                    position.x.as_f32(),
                    position.y.as_f32()
                );
            }
            self.dragging = false;
            self.finalize_selection(cx);
            return;
        }
        // The hover and the drag read the strip before the
        // selection's drag path, which has nothing to do with it.
        // Both take pane-local points, like the press that armed the
        // drag; the event carries window coordinates and the pane
        // sits below the tab strip, so the unconverted y yanked the
        // thumb by the strip's own height on the first motion.
        let strip_point = self.pane_local(position);
        self.refresh_scrollbar_hover(strip_point, cx);
        if let Some((start_y, start_scroll)) = self.scrollbar_drag {
            self.drag_scrollbar(strip_point, start_y, start_scroll, cx);
            return;
        }
        if !self.dragging && pressed.is_none() {
            // A free motion while a link gesture stood: its release
            // never reached the pane, and the gesture ends with it.
            self.link_gesture = None;
            self.track_hover(position, cx);
        }
        self.on_left_drag(position, cx);
    }

    /// The lookup behind the pointer, one motion at a time: the
    /// window→pane→grid path the drag uses, then the engine's hit
    /// test. A hit change stores the hover, feeds the underline
    /// hooks (under the same engine lock the lookup took), repaints,
    /// and hands the shell one signal (the pointer left the last
    /// link when the new answer is `None`); an unchanged hit costs
    /// the lookup alone.
    fn track_hover(&mut self, window: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        self.pointer_inside = true;
        let hover = {
            let mut terminal = self.terminal.lock().expect("engine lock");
            let size = terminal.size();
            let local = self.pane_local(window);
            let (col, row) = selection::cell_in_grid(local.x.as_f32(), local.y.as_f32(), &size);
            let point =
                terminal.viewport_to_point(alacritty_terminal::index::Point::new(row, Column(col)));
            let under = terminal.link_under_point(point);
            let changed =
                under.as_ref().map(|link| &link.hit) != self.hovered.as_ref().map(|h| &h.hit);
            if changed {
                // The underline rides this same lock: the hooks hold
                // this hover now, so the frame that repaints for the
                // signal draws it.
                terminal.set_hovered_link(under.as_ref());
            }
            under.map(|link| {
                let origin = *self.viewport_origin.lock().expect("pane origin");
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a row count times one cell height: exact enough in f32, the tooltip anchors under the row"
                )]
                let row_bottom = ((row + 1) as f32) * size.cell_height;
                let anchor = gpui::point(window.x, gpui::px(row_bottom) + origin.y);
                Hover {
                    hit: link.hit,
                    anchor,
                }
            })
        };
        if self.hovered.as_ref().map(|hover| &hover.hit) != hover.as_ref().map(|hover| &hover.hit) {
            self.hovered = hover;
            let link = self.hovered.as_ref().map(|hover| hover.hit.clone());
            match &self.shell_signals {
                Some(signals) => {
                    let _ = signals.send(PaneSignal::LinkHover(self.id, link));
                }
                None => {
                    println!(
                        "dropterm: pane link hover {:?} (no shell in the walk harness)",
                        link.as_ref().map(|hit| hit.url.as_str())
                    );
                }
            }
            cx.notify();
        }
    }

    /// The pointer left the pane's frame: the hover's outside word.
    /// The cursor style hands back to whatever element sits under
    /// the pointer next frame (nothing is asked while outside).
    fn on_pointer_exit(&mut self, cx: &mut Context<Self>) {
        self.pointer_inside = false;
        // The strip's hover ends with the pointer (its flag drives the
        // widened thumb and the grab cursor), or a re-enter elsewhere
        // would keep the grab showing over text.
        if self.scrollbar_hovered || self.scrollbar_thumb_hovered {
            self.scrollbar_hovered = false;
            self.scrollbar_thumb_hovered = false;
            cx.notify();
        }
        self.clear_hover(cx);
    }

    /// The hover's tooltip ask: the address text and the window
    /// point it anchors to (the pointer's x, the hovered row's
    /// bottom edge) while a link stands hovered, `None` otherwise.
    /// Pure on purpose — the canvas's prepaint closure forwards it
    /// to the window each frame, so the decision is unit-testable
    /// where the window's own tooltip is not (link-hover spec).
    pub(crate) fn tooltip_request(&self) -> Option<(String, gpui::Point<gpui::Pixels>)> {
        self.hovered
            .as_ref()
            .map(|hover| (link_tooltip(&hover.hit), hover.anchor))
    }

    /// Clear the hover exactly once: a link leave, a pane leave, and
    /// a hide all land here, and only a standing hover sends the
    /// leave signal — and takes the underline hooks with it. The
    /// shell's hide path calls it for every pane.
    pub(crate) fn clear_hover(&mut self, cx: &mut Context<Self>) {
        if self.hovered.take().is_some() {
            self.terminal
                .lock()
                .expect("engine lock")
                .set_hovered_link(None);
            match &self.shell_signals {
                Some(signals) => {
                    let _ = signals.send(PaneSignal::LinkHover(self.id, None));
                }
                None => {
                    println!("dropterm: pane link left (no shell in the walk harness)");
                }
            }
            cx.notify();
        }
    }

    /// A drag motion while the left button holds: extend the
    /// selection to the pointer's cell (the window→pane conversion
    /// first — the position arrives in window coordinates).
    fn on_left_drag(&mut self, position: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        if !self.dragging {
            return;
        }
        let position = self.pane_local(position);
        {
            let mut terminal = self.terminal.lock().expect("engine lock");
            let size = terminal.size();
            let (col, row) =
                selection::cell_in_grid(position.x.as_f32(), position.y.as_f32(), &size);
            let location =
                terminal.viewport_to_point(alacritty_terminal::index::Point::new(row, Column(col)));
            let edge = selection::side_of(position.x.as_f32(), size.cell_width);
            {
                let mut term = terminal.term.lock();
                if let Some(ref mut standing) = term.selection {
                    standing.update(location, edge);
                }
            }
            terminal.needs_update = true;
        }
        cx.notify();
    }

    /// A release: a reported gesture ends through the encoder
    /// (whatever button it pressed); the link gesture's release opens
    /// its link where the release resolves to the link the press took
    /// (link-open), taken ahead of the reporting branch as its press
    /// was; the left button ends the selection drag through
    /// [`Self::finalize_selection`]. The libcosmic rows carry no
    /// copy-on-select — the selection stands until Copy grabs it.
    fn on_release(
        &mut self,
        button: gpui::MouseButton,
        position: gpui::Point<Pixels>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let neutral = match button {
            gpui::MouseButton::Left => PointerButton::Left,
            gpui::MouseButton::Middle => PointerButton::Middle,
            gpui::MouseButton::Right => PointerButton::Right,
            gpui::MouseButton::Navigate(_) => return,
        };
        if std::env::var_os("DROPTERM_TRACE_KEYS").is_some() {
            println!(
                "dropterm: release {neutral:?} at ({:.0},{:.0})",
                position.x.as_f32(),
                position.y.as_f32()
            );
        }
        // The link gesture's release ends the gesture either way: no
        // selection is finalized and nothing is forwarded. The open
        // goes out only when the release lands on the link the press
        // took.
        if neutral == PointerButton::Left
            && let Some(pressed) = self.link_gesture.take()
        {
            if self.link_at(position).as_ref() == Some(&pressed) {
                match &self.shell_signals {
                    Some(signals) => {
                        let _ = signals.send(PaneSignal::OpenLink(self.id, pressed));
                    }
                    None => {
                        println!(
                            "dropterm: pane open link {} (no shell in the walk harness)",
                            pressed.url
                        );
                    }
                }
            }
            return;
        }
        if self.reporting_gesture {
            self.report_pointer(PointerEvent::Released(neutral), position, modifiers);
            self.reporting_gesture = false;
            return;
        }
        if neutral != PointerButton::Left {
            return;
        }
        self.dragging = false;
        // The scrollbar drag disarms on any left release (the
        // terminal-scrollbar spec); the selection's finalize is not
        // its concern.
        if self.scrollbar_drag.take().is_some() {
            cx.notify();
            return;
        }
        self.finalize_selection(cx);
    }

    /// A left release that landed outside the pane's hitbox while a
    /// selection drag stands. gpui gates the frame's bubble-phase
    /// release listener on that hitbox, so a release landing off the
    /// pane — the tab strip over the first row, the band under the
    /// last, the desktop past the drawer's edge — never reached it
    /// and the drag stood armed for every motion after (the owner's
    /// 2026-11-27 report: the highlight "does not let go"). The
    /// capture phase sees the release wherever it lands in the
    /// window and hands it the same path. With no drag standing it is
    /// another element's release and stays untouched. A link gesture
    /// ends the same way: its open needs the release on the link
    /// itself.
    fn on_release_outside(
        &mut self,
        position: gpui::Point<Pixels>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        self.link_gesture = None;
        // A scrollbar drag's release lands here too (the capture
        // phase sees every release): disarm it and leave the
        // selection's path alone.
        if self.scrollbar_drag.take().is_some() {
            cx.notify();
            return;
        }
        if !self.dragging {
            return;
        }
        if std::env::var_os("DROPTERM_TRACE_KEYS").is_some() {
            println!(
                "dropterm: release at ({:.0},{:.0}) lands outside the pane's hitbox — \
                 ending the drag through the capture phase",
                position.x.as_f32(),
                position.y.as_f32()
            );
        }
        self.on_release(gpui::MouseButton::Left, position, modifiers, cx);
    }

    /// The selection's one finalize, the path every drag end shares
    /// — the release under the pointer, the release off the pane, the
    /// motion that reveals a lost one: expanding the selection's
    /// sides first, so every cell the drag touched is included (the
    /// boundary-cell fix), then logging the byte count a Copy would
    /// take.
    fn finalize_selection(&mut self, cx: &mut Context<Self>) {
        let selected = {
            let mut terminal = self.terminal.lock().expect("engine lock");
            let text = {
                let mut term = terminal.term.lock();
                // The release expands the standing selection's sides
                // (`Selection::include_all`): `range_simple` drops a
                // Right-anchored start's own cell and a Left-ended
                // release's own cell, so without this every drag's
                // first and last character hinged on which sub-cell
                // half the pointer landed in. The empty case is
                // skipped — a plain click's same-anchor selection must
                // stay nothing, and include_all would split its
                // anchors' sides into a one-cell "selection"
                // (selection.rs's trap pin).
                if let Some(ref mut standing) = term.selection
                    && !standing.is_empty()
                {
                    standing.include_all();
                }
                term.selection_to_string()
            };
            if let Some(text) = &text {
                println!(
                    "dropterm: selection finalized ({} bytes; Copy takes them)",
                    text.len()
                );
            }
            terminal.needs_update = text.is_some();
            text.is_some()
        };
        if selected {
            cx.notify();
        }
    }

    /// One wheel scroll: a mouse-reporting program receives its
    /// bytes (SGR wheel codes, or the arrow fallback when it did not
    /// ask for SGR); the alt screen has no scrollback so it gets the
    /// arrow keys; otherwise the wheel drives the scrollback by
    /// whole lines. The delta arrives with the desktop's
    /// natural-scrolling choice already applied (libinput inside the
    /// Wayland compositor, `AppKit`, the Windows wheel message), so all
    /// three paths take its sign as GPUI defines it, positive up, and
    /// never invert it themselves.
    fn on_wheel(
        &mut self,
        delta: gpui::ScrollDelta,
        position: gpui::Point<gpui::Pixels>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        if std::env::var_os("DROPTERM_TRACE_KEYS").is_some() {
            let (kind, y) = match delta {
                gpui::ScrollDelta::Lines(lines) => ("lines", lines.y),
                gpui::ScrollDelta::Pixels(pixels) => ("pixels", pixels.y.as_f32()),
            };
            println!("dropterm: wheel delta {kind} y={y}");
        }
        let neutral_delta = match delta {
            gpui::ScrollDelta::Lines(lines) => PointerScrollDelta::Lines {
                x: lines.x,
                y: lines.y,
            },
            gpui::ScrollDelta::Pixels(pixels) => PointerScrollDelta::Pixels {
                x: pixels.x.as_f32(),
                y: pixels.y.as_f32(),
            },
        };
        let pointer_modifiers = PointerModifiers {
            shift: modifiers.shift,
            alt: modifiers.alt,
            control: modifiers.control,
        };
        let mode = {
            let terminal = self.terminal.lock().expect("engine lock");
            let term = terminal.term.lock();
            *term.mode()
        };
        if mode.intersects(TermMode::MOUSE_MODE) {
            let position = self.pane_local(position);
            let terminal = self.terminal.lock().expect("engine lock");
            let size = terminal.size();
            let (col, row) =
                selection::cell_in_grid(position.x.as_f32(), position.y.as_f32(), &size);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "clamped cell coordinates over a grid far below the u32 row"
            )]
            let (col, row) = (col as u32, row as u32);
            mouse_reporter::scroll_mouse(
                &terminal,
                &mut self.reporter,
                neutral_delta,
                pointer_modifiers,
                col,
                row,
            );
            return;
        }
        if mode.contains(TermMode::ALT_SCREEN) {
            // The alt screen has no scrollback: core's arrow
            // fallback, three per line, app-cursor forms respected.
            let terminal = self.terminal.lock().expect("engine lock");
            mouse_reporter::scroll_as_arrows(&terminal, &mut self.reporter, neutral_delta);
            return;
        }
        let y = match delta {
            gpui::ScrollDelta::Lines(lines) => lines.y,
            gpui::ScrollDelta::Pixels(pixels) => {
                let terminal = self.terminal.lock().expect("engine lock");
                pixels.y.as_f32() / terminal.size().cell_height
            }
        };
        self.scroll_lines += y;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "whole accumulated wheel lines: a notch count far below i32::MAX"
        )]
        let lines = self.scroll_lines as i32;
        if lines == 0 {
            return;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "whole wheel lines: exact in f32"
        )]
        let consumed = lines as f32;
        self.scroll_lines -= consumed;
        let scroll = dropterm::core::terminal::TerminalScroll::Delta(lines);
        let terminal = self.terminal.lock().expect("engine lock");
        terminal.scroll(scroll);
        cx.notify();
    }
}

impl gpui::Render for TerminalPane {
    #[expect(
        clippy::too_many_lines,
        reason = "the frame registers its three buttons' press/release pairs, motion, wheel, and keys — one wiring block, uniform per button"
    )]
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        // The pane takes the keyboard when it renders into a window
        // (the drawer holds it by construction); focusing an already
        // focused handle is a no-op. A shell-owned modal outranks the
        // claim: while another handle holds the keyboard (the
        // close-confirm gate), the pane waits — its keys stay the
        // modal's to swallow.
        let another_holds = window
            .focused(cx)
            .is_some_and(|focused| focused != self.focus);
        if !another_holds {
            self.focus.focus(window, cx);
        }
        self.wire_focus(window, cx);
        // The hover's second word: while the pointer stands inside,
        // the frame's own pointer answers again before anything
        // paints — a scroll or a rewritten screen must never leave
        // an underline on dead text. An unchanged hit costs one
        // lookup; a changed one lands through track_hover's change
        // path (store, signal, repaint).
        if self.pointer_inside {
            let position = window.mouse_position();
            self.track_hover(position, cx);
        }
        let terminal = Arc::clone(&self.terminal);
        let skin = self.skin.clone();
        let walk_log = Arc::clone(&self.walk_log);
        let image_cache = Arc::clone(&self.image_cache);
        let viewport_origin = Arc::clone(&self.viewport_origin);
        let kept_rows = Arc::clone(&self.kept_rows);
        let pane = cx.entity();
        // The focusable frame: keys and the pointer route to the
        // pane, the canvas
        // paints inside it (carrying its own `size_full` — a
        // default-styled child collapses; the first walk's lesson).
        let frame = div()
            .size_full()
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_mouse_down(gpui::MouseButton::Left, {
                let pane = pane.clone();
                move |event: &gpui::MouseDownEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_press(gpui::MouseButton::Left, event.position, event.modifiers, cx);
                    });
                }
            })
            .on_mouse_down(gpui::MouseButton::Middle, {
                let pane = pane.clone();
                move |event: &gpui::MouseDownEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_press(
                            gpui::MouseButton::Middle,
                            event.position,
                            event.modifiers,
                            cx,
                        );
                    });
                }
            })
            .on_mouse_down(gpui::MouseButton::Right, {
                let pane = pane.clone();
                move |event: &gpui::MouseDownEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_press(
                            gpui::MouseButton::Right,
                            event.position,
                            event.modifiers,
                            cx,
                        );
                    });
                }
            })
            .on_mouse_move({
                let pane = pane.clone();
                move |event: &gpui::MouseMoveEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_motion(event.position, event.pressed_button, event.modifiers, cx);
                    });
                }
            })
            .on_mouse_up(gpui::MouseButton::Left, {
                let pane = pane.clone();
                move |event: &gpui::MouseUpEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_release(
                            gpui::MouseButton::Left,
                            event.position,
                            event.modifiers,
                            cx,
                        );
                    });
                }
            })
            .on_mouse_up(gpui::MouseButton::Middle, {
                let pane = pane.clone();
                move |event: &gpui::MouseUpEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_release(
                            gpui::MouseButton::Middle,
                            event.position,
                            event.modifiers,
                            cx,
                        );
                    });
                }
            })
            .on_mouse_up(gpui::MouseButton::Right, {
                let pane = pane.clone();
                move |event: &gpui::MouseUpEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_release(
                            gpui::MouseButton::Right,
                            event.position,
                            event.modifiers,
                            cx,
                        );
                    });
                }
            })
            // The release off the pane: the three bubble listeners
            // above are hover-gated on the frame's hitbox, so a left
            // release landing outside it never ended a selection
            // drag. The capture phase's out-listener sees it wherever
            // it lands in the window; with no drag standing it does
            // nothing.
            .on_mouse_up_out(gpui::MouseButton::Left, {
                let pane = pane.clone();
                move |event: &gpui::MouseUpEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_release_outside(event.position, event.modifiers, cx);
                    });
                }
            })
            .on_scroll({
                let pane = pane.clone();
                move |event: &gpui::ScrollEvent, _window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_wheel(event.delta, event.position, event.modifiers, cx);
                    });
                }
            })
            // The pointer leaving the frame: the hover's outside word
            // (the motion listener is hover-gated on the hitbox, so a
            // leave never reaches on_motion). `on_mouse_exit` needs no
            // element id, unlike `on_hover`.
            .on_mouse_exit({
                let pane = pane.clone();
                move |_event: &gpui::MouseExitEvent, _window, cx| {
                    pane.update(cx, TerminalPane::on_pointer_exit);
                }
            })
            .on_key_down({
                let pane = pane.clone();
                move |event: &gpui::KeyDownEvent, window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.on_key(&event.keystroke, window, cx);
                    });
                }
            });
        // The Kit's inspector seat: the kit binds `ctrl-shift-i`
        // globally in every debug build, and gpui's dispatch runs
        // matched keymap actions ahead of every key listener — the
        // stop-propagation-at-the-listener guard below is a phase
        // too late for the one chord the keymap claims (the second
        // hardware walk's finding: the inspector still opened). The
        // pane answers the kit's own action at the element layer,
        // which runs before the kit's app-level handler; element
        // handlers stop propagation by default, and the not-ours arm
        // propagates the seat back.
        #[cfg(debug_assertions)]
        let frame = frame.on_action({
            let pane = pane.clone();
            move |_: &gpui_component::ToggleInspector,
                  window: &mut gpui::Window,
                  cx: &mut gpui::App| {
                pane.update(cx, |pane, cx| pane.on_kit_inspector(window, cx));
            }
        });
        // The Tab claim's landing (key-delivery B3): the Root's
        // traversal binding never yields once matched, so the pane
        // answers the keystrokes in its own deeper "Terminal" context
        // (depth precedence) and forwards them into on_key as the
        // keystrokes the platform would have delivered — every
        // downstream rule then applies exactly as it does for letters.
        let frame = frame
            .on_action({
                let pane = pane.clone();
                move |_: &TerminalTab, window: &mut gpui::Window, cx: &mut gpui::App| {
                    pane.update(cx, |pane, cx| {
                        pane.on_key(&tab_keystroke(false), window, cx);
                    });
                }
            })
            .on_action({
                let pane = pane.clone();
                move |_: &TerminalBackTab, window: &mut gpui::Window, cx: &mut gpui::App| {
                    pane.update(cx, |pane, cx| pane.on_key(&tab_keystroke(true), window, cx));
                }
            });
        // The grid is the pane's one child in both modes
        // (suggest-overlay spec): the shell's line is the input, and
        // the overlays paint over its prompt row.
        // The menu chrome's toggles (suggest-overlay spec, the keys
        // rich-input RI-1 built), folded once per frame for the paint.
        let menu_chrome = suggest::MenuChrome {
            descriptions: self.options.input_descriptions,
            badges: self.options.input_badges,
            icons: self.options.input_icons,
            argument_hint: self.options.input_argument_hint,
            compact_rows: self.options.input_compact_rows,
        };
        // The thumb's width for this frame (terminal-scrollbar spec):
        // hovered or dragged expands it, the rest draws the pill.
        let scrollbar_expanded = self.scrollbar_drag.is_some() || self.scrollbar_hovered;
        // The hover's look, this frame's decision captured at render
        // (every hover change already asked for the frame): the
        // tooltip ask goes to the window in the prepaint closure
        // (set_tooltip is prepaint-phase only), the cursor style in
        // the paint closure (paint-phase only). Outside the pane
        // neither is asked, so no other element's cursor is
        // overridden. No timer stands: the ask is at once, and it
        // keeps the entry anchor until the hit changes.
        let pane_cursor = if !self.pointer_inside {
            None
        } else if self.scrollbar_drag.is_some() {
            // The held grab (terminal-scrollbar spec): the pointer may
            // leave the thumb's band mid-drag, the hand stays closed.
            Some(gpui::CursorStyle::ClosedHand)
        } else if self.scrollbar_thumb_hovered {
            // The open hand over the thumb, the platform's `grab`.
            Some(gpui::CursorStyle::OpenHand)
        } else if self.hovered.is_some() {
            Some(gpui::CursorStyle::PointingHand)
        } else {
            Some(gpui::CursorStyle::IBeam)
        };
        let grid = canvas(
            {
                let tooltip_request = self.tooltip_request();
                move |bounds, window, cx| {
                    if let Some((text, anchor)) = tooltip_request {
                        let view = gpui_component::tooltip::Tooltip::new(text).build(window, cx);
                        window.set_tooltip(gpui::AnyTooltip {
                            view,
                            mouse_position: anchor,
                            check_visible_and_update: std::rc::Rc::new(|_, _, _| true),
                        });
                    }
                    bounds
                }
            },
            move |bounds, _, window, cx| {
                if let Some(style) = pane_cursor {
                    window.set_window_cursor_style(style);
                }
                paint_pane(
                    &terminal,
                    &skin,
                    &walk_log,
                    &image_cache,
                    &viewport_origin,
                    &kept_rows,
                    menu_chrome,
                    scrollbar_expanded,
                    bounds,
                    window,
                    cx,
                );
            },
        );
        frame.child(grid.size_full())
    }
}

/// The scrollbar strip's width in px (terminal-scrollbar spec): the
/// pane's reserved right edge while the setting stands. The grid
/// renders narrower by it, so text never hides under the thumb and
/// the thumb's presses never fight the grid.
pub(crate) const SCROLLBAR_WIDTH: f32 = 8.0;

/// The scrollbar's pane-local geometry for one frame (the
/// terminal-scrollbar spec): the strip's claim over presses and the
/// thumb's band, resolved from the pane's own numbers and the
/// engine's ratios. The paint and the pointer handlers both call
/// [`Self::resolve`], so neither can drift from the other — the
/// retired widget carried its painted rect in a `Cell`; the shared
/// derivation makes the cell unnecessary. The two sides agree to a
/// resize's rounding hair at worst (the paint derives the strip from
/// the granted bounds, the handlers from the engine's requested
/// width), well inside the 8 px strip either way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ScrollbarGeometry {
    /// The pane-local x the strip starts at — the grid's right edge.
    strip_x: f32,
    /// The pane's px height the ratios were resolved against.
    pane_height: f32,
    /// The thumb band's pane-local top: the engine's `start` ratio
    /// mapped onto the pane.
    thumb_top: f32,
    /// The thumb band's pane-local height: `end − start` mapped.
    thumb_height: f32,
}

impl ScrollbarGeometry {
    /// The geometry for one frame's ratios: `None` without
    /// scrollback — the engine answers `None` and the strip stands
    /// empty, nothing to drag, jump, or hover.
    fn resolve(strip_x: f32, pane_height: f32, ratios: Option<(f32, f32)>) -> Option<Self> {
        let (start, end) = ratios?;
        Some(Self {
            strip_x,
            pane_height,
            thumb_top: start * pane_height,
            thumb_height: (end - start) * pane_height,
        })
    }

    /// Whether a pane-local x lands in the strip at all.
    fn in_strip(&self, x: f32) -> bool {
        x >= self.strip_x
    }

    /// Whether a pane-local point lands on the thumb's clickable
    /// band: the strip's whole width over the thumb's y range — the
    /// retired widget's stored rect, which hit-tested the strip's
    /// width so a hair-off press still grabbed.
    fn on_thumb(&self, x: f32, y: f32) -> bool {
        self.in_strip(x) && y >= self.thumb_top && y < self.thumb_top + self.thumb_height
    }

    /// The scroll ratio a pane-local y maps to, the track jump's
    /// input (`scroll_to` takes it): the y's share of the pane.
    fn ratio_at(&self, y: f32) -> f32 {
        y / self.pane_height
    }

    /// The thumb's painted rect, pane-local: the strip's full width
    /// while hovered or dragged, half of it centered otherwise (the
    /// retired widget's resting pill). The painter rounds it to the
    /// pill.
    fn thumb_rect(&self, expanded: bool) -> gpui::Bounds<Pixels> {
        let (x, width) = if expanded {
            (self.strip_x, SCROLLBAR_WIDTH)
        } else {
            (self.strip_x + SCROLLBAR_WIDTH / 4., SCROLLBAR_WIDTH / 2.)
        };
        gpui::Bounds {
            origin: point(px(x), px(self.thumb_top)),
            size: gpui::Size::new(px(width), px(self.thumb_height)),
        }
    }
}

/// The thumb's color (terminal-scrollbar spec): the scheme's dim set
/// (`BrightBlack` — the same color the Kit token
/// `scrollbar.thumb.background` maps in `theme_gen.rs`), full alpha
/// while hovered or dragged, 0.7 at rest (the retired widget's base).
fn scrollbar_thumb_color(colors: &Colors, active: bool) -> gpui::Hsla {
    let mut thumb = grid::hsla(grid::resolve_color(
        colors,
        alacritty_terminal::vte::ansi::Color::Named(
            alacritty_terminal::vte::ansi::NamedColor::BrightBlack,
        ),
    ));
    thumb.a = if active { 1.0 } else { 0.7 };
    thumb
}

/// One pane's paint: resize to the granted bounds, run the pin
/// funnel's settle close, drain the update flag, then walk the
/// visible grid through the projection and the shaper. One function
/// reads the whole frame together — the grid walk, the selection
/// overlay, and the evidence rows share the one lock and the one
/// geometry; splitting them re-derives the lock order per piece.
#[expect(
    clippy::too_many_lines,
    reason = "the frame reads one lock and one geometry end to end; the walk, the overlay, and the evidence rows are one pass"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the frame's shared handles each stand alone at the call site; a param struct would bundle five unrelated Arcs"
)]
fn paint_pane(
    terminal: &Arc<Mutex<Terminal>>,
    skin: &PaneSkin,
    walk_log: &Arc<Mutex<WalkLog>>,
    image_cache: &Arc<Mutex<super::images::ImageCache>>,
    viewport_origin: &Arc<Mutex<gpui::Point<Pixels>>>,
    kept_rows: &Arc<Mutex<KeptRows>>,
    menu_chrome: suggest::MenuChrome,
    scrollbar_expanded: bool,
    bounds: gpui::Bounds<Pixels>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    // The pane's window-space origin, this frame's truth: the pointer
    // handlers convert window coordinates through it (GPUI's mouse
    // events carry window coordinates; the painted bounds are the
    // slide-aware layout, the slide's `top` included).
    *viewport_origin.lock().expect("pane origin") = bounds.origin;
    let mut terminal = terminal.lock().expect("engine lock");
    let reserved = if skin.scrollbar { SCROLLBAR_WIDTH } else { 0. };
    let granted = resize_to_bounds(&mut terminal, bounds, reserved);
    // The pin funnel's settle close (the fresh-start trace's shape):
    // this frame is where a laid-out surface's granted size lands —
    // the draw resized before any granted-size echo could arrive, and
    // `resize` no-ops on unchanged sizes, so waiting for a changed
    // resize here waits forever. The close at the grid already held
    // freezes the record and arms the fresh-prompt latch; the update
    // it owes runs in this frame's own drain, so the shell's first
    // prompt adopts and the overlays answer on a fresh tab. A
    // zero-width frame makes no request and settles nothing; a
    // settled record never re-snapshots.
    if granted && terminal.settle_spawn_grid_now() {
        terminal.needs_update = true;
    }

    // The wakeup's update, on the render path (the widget's rule).
    if terminal.needs_update {
        terminal.needs_update = false;
        let _ = terminal.update();
    }

    // The scrollbar's ratios (terminal-scrollbar spec), read before
    // the term guard below: the engine's `scrollbar` takes the term
    // lock itself, and this frame's guard would deadlock it. The
    // resize above has already settled the grid the ratios describe;
    // the strip's absence makes this the paint's `None` too.
    let scrollbar_ratios = if skin.scrollbar {
        terminal.scrollbar()
    } else {
        None
    };

    // The overlays are the live rich pane's (suggest-overlay spec):
    // the fact and the menu's bundle are read once per frame here,
    // before the term guard below, because the gates take that lock
    // themselves. `native`, and a rich pane that stands aside, paint
    // neither the ghost nor the menu.
    let overlays_live = terminal.overlays_live();
    let menu = suggest::MenuPaint::capture(&terminal, menu_chrome);
    // The walk's menu evidence row: the menu's shape, once per
    // change.
    if let Some(menu) = menu.as_ref() {
        let mut log = walk_log.lock().expect("walk log");
        let shape = (menu.rows.len(), menu.selected);
        if log.menu != Some(shape) {
            println!(
                "dropterm: pane menu now {} rows (selected {}) — {:?}",
                menu.rows.len(),
                menu.selected,
                menu.rows
                    .iter()
                    .map(|row| row.label.clone())
                    .collect::<Vec<_>>()
            );
            log.menu = Some(shape);
        }
    }

    let term = terminal.term.lock();
    let grid = term.grid();
    let display_offset = grid.display_offset();
    let cols = grid.columns();
    let rows = grid.screen_lines();
    let cell = terminal.size();
    let font_size = px(terminal.with_buffer(|buffer| buffer.metrics().font_size));
    let geometry = GridGeometry {
        font_size,
        cell_width: px(cell.cell_width),
        cell_height: px(cell.cell_height),
    };

    // The walk's grid evidence row: the resting grid, once per change.
    {
        let mut log = walk_log.lock().expect("walk log");
        if log.grid != Some((cols, rows)) {
            println!(
                "dropterm: pane grid {cols}x{rows} at scroll offset {display_offset} \
                 (cell {:.2}x{:.2}, font {:.1}px)",
                cell.cell_width,
                cell.cell_height,
                geometry.font_size.as_f32()
            );
            log.grid = Some((cols, rows));
        }
    }

    // The caret: the terminal's own cursor mode, read after this
    // frame's update as ever, and always a block (the libcosmic
    // build's rule). It is the one caret on screen. Grid semantics
    // (pinned by the probe test in this module): `Line(0)` is the
    // screen's top, lines grow downward, and the cursor's line is a
    // screen row — so scrolled state `d` puts it at display row
    // `cursor.line + d`, on the display only while that lands inside
    // the rows.
    let cursor = grid.cursor.point;
    let shows_cursor = term.mode().contains(TermMode::SHOW_CURSOR);
    let cursor_row = usize::try_from(cursor.line.0).unwrap_or(0) + display_offset;
    let caret_row = shows_cursor.then_some(cursor_row);

    // The visible rows, read off `display_iter` — the same walk the
    // engine's own projection rides, top row first (hand-rolled
    // `Line` math into unheld history panics the grid's storage; the
    // iterator is the supported traversal) — into the kept rows: a
    // row that stands as it was shaped keeps its runs, and only what
    // moved is projected and shaped again this frame.
    let mut kept = kept_rows.lock().expect("kept rows lock");
    kept.sync(
        grid.display_iter(),
        rows,
        caret_row,
        cursor.column.0,
        RowKey {
            font: skin.font.clone(),
            font_size: f32::from(geometry.font_size).to_bits(),
            cell_width: f32::from(geometry.cell_width).to_bits(),
            colors: skin.colors,
        },
        |run| shape_run(run, &skin.font, &geometry, window.text_system()),
    );

    // The window background under every row.
    pane_background(skin, bounds, window);

    // Inline images, seat collection (gpui-parity Task 2; the
    // libcosmic widget's two-pass rule): every covered cell carries
    // its normalized sub-rect of the shared image — the draw clips
    // to the cell, the clip the sub-rect. A beneath-layer id (an
    // unrecorded one — every iterm image — or kitty `z<0`) draws
    // under the glyph pass; an above-layer one (kitty `z>=0`)
    // collects for the pass after the glyphs, still below the
    // cursor and the ghost overlays. An evicted id draws blank
    // (OQ-3): the cell stands, the handle dying with the pixels
    // through the store's removal report.
    let mut beneath_images: Vec<(
        gpui::Bounds<Pixels>,
        gpui::Bounds<Pixels>,
        Arc<gpui::RenderImage>,
    )> = Vec::new();
    let mut above_images: Vec<(
        gpui::Bounds<Pixels>,
        gpui::Bounds<Pixels>,
        Arc<gpui::RenderImage>,
    )> = Vec::new();
    {
        let store = Arc::clone(&terminal.images);
        let mut store = store.lock().expect("image store");
        let mut cache = image_cache.lock().expect("image cache");
        cache.sync_removals(store.take_removed());
        for (row, kept_row) in kept.rows.iter().enumerate() {
            for (col, cell) in kept_row.cells.iter().enumerate() {
                let Some(sub) = cell.image() else {
                    continue;
                };
                let Some(handle) = cache.handle_for(sub.image, || store.get(sub.image).cloned())
                else {
                    continue;
                };
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "cell indices < 2^24, exact in f32"
                )]
                let (x, y) = (
                    bounds.origin.x + geometry.cell_width * col as f32,
                    bounds.origin.y + geometry.cell_height * row as f32,
                );
                let cell_bounds = gpui::Bounds {
                    origin: point(x, y),
                    size: gpui::size(geometry.cell_width, geometry.cell_height),
                };
                let seat = (
                    super::images::image_draw_bounds(cell_bounds, sub),
                    cell_bounds,
                    handle,
                );
                if store.layer_of(sub.image) < 0 {
                    beneath_images.push(seat);
                } else {
                    above_images.push(seat);
                }
                let mut log = walk_log.lock().expect("walk log");
                if !log.placed_images.contains(&sub.image) {
                    log.placed_images.push(sub.image);
                    println!(
                        "dropterm: pane image {} placed (first covered cell col {col} row {row}, {} layer)",
                        sub.image,
                        if store.layer_of(sub.image) < 0 {
                            "beneath"
                        } else {
                            "above"
                        }
                    );
                }
            }
        }
    }
    // The beneath pass: under the glyphs.
    for (image_bounds, cell_bounds, handle) in beneath_images {
        let _ = window.paint_image(
            cell_bounds,
            image_bounds,
            gpui::Corners::default(),
            handle,
            0,
            false,
        );
    }

    for (row, kept_row) in kept.rows.iter().enumerate() {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a viewport row index: far below 2^24, exact in f32"
        )]
        let row_origin_y = bounds.origin.y + geometry.cell_height * row as f32;
        let caret_col = (caret_row == Some(row)).then_some(cursor.column.0);
        // The caret's own quad: the block is the cell's rect in the
        // cell's resolved foreground, painted under the glyphs. The
        // projected run carries the same rect as its background
        // color, but that rect rides the shaper's glyph-boundary
        // flush — the one link in the caret chain no walk ever
        // banked (the hardware walks' "no cursor" against a paint
        // that traced green up to the run); the quad's geometry is
        // the cell's own, shaper-free, so the block no longer
        // depends on it. The run keeps the inverted glyph — the
        // cut-out when the cursor sits on a character.
        if let Some(col) = caret_col
            && let Some(cell) = kept_row.cells.get(col)
        {
            let block = grid::hsla(grid::resolve_color(&skin.colors, cell.fg));
            #[expect(
                clippy::cast_precision_loss,
                reason = "a grid column is far below 2^24: exact in f32"
            )]
            let origin = point(
                bounds.origin.x + geometry.cell_width * col as f32,
                row_origin_y,
            );
            window.paint_quad(fill(
                gpui::Bounds {
                    origin,
                    size: gpui::Size::new(geometry.cell_width, geometry.cell_height),
                },
                block,
            ));
        }
        // The walk's row-0 content evidence (the spike's own check-9
        // row): what the paint actually shaped, logged once per
        // change — the compositor's pixels and this row together
        // pin which side a defect lives on.
        if row < 4 {
            let text = &kept_row.text;
            let mut log = walk_log.lock().expect("walk log");
            let changed = log.rows.get(row).is_none_or(|seen| seen != text);
            if changed {
                log.rows.resize(row + 1, String::new());
                log.rows[row].clone_from(text);
                println!("dropterm: pane row{row} now {text:?}");
            }
        }
        paint_row(
            kept_row,
            &geometry,
            point(bounds.origin.x, row_origin_y),
            window,
            cx,
        );
    }
    let row_count = kept.len();
    drop(kept);

    // The above-layer pass (kitty z>=0): over the glyphs, under the
    // cursor, the ghost, and the menu that follow.
    for (image_bounds, cell_bounds, handle) in above_images {
        let _ = window.paint_image(
            cell_bounds,
            image_bounds,
            gpui::Corners::default(),
            handle,
            0,
            false,
        );
    }

    // The scrollbar thumb (terminal-scrollbar spec): the viewport's
    // place in the scrollback, painted in the strip the resize
    // reserved — over the grid, under the overlays that follow.
    // Expanded while hovered or dragged, the pill at rest; nothing
    // while there is no scrollback to place.
    if let Some(geometry) = ScrollbarGeometry::resolve(
        bounds.size.width.as_f32() - SCROLLBAR_WIDTH,
        bounds.size.height.as_f32(),
        scrollbar_ratios,
    ) {
        let thumb = geometry.thumb_rect(scrollbar_expanded);
        let radius = px(thumb.size.width.as_f32() / 2.);
        let rect = gpui::Bounds {
            origin: point(
                bounds.origin.x + thumb.origin.x,
                bounds.origin.y + thumb.origin.y,
            ),
            size: thumb.size,
        };
        window.paint_quad(
            fill(
                rect,
                scrollbar_thumb_color(&skin.colors, scrollbar_expanded),
            )
            .corner_radii(radius),
        );
    }

    // The ghost-text overlay (suggest-overlay spec): the showing's
    // visible string as dim glyphs starting one cell past the cursor,
    // on the cursor's display row. An overlay, never the grid and
    // never the engine's own buffers, so selection, scrollback, and
    // copy see nothing. The engine's clip already guaranteed the fit,
    // and an empty visible (below the three-column draw threshold)
    // fills nothing while the showing still accepts.
    #[expect(
        clippy::cast_precision_loss,
        reason = "cell indices < 2^24, exact in f32"
    )]
    let cursor_row_top = bounds.origin.y + geometry.cell_height * cursor_row as f32;
    if overlays_live
        && let Some(visible) = terminal.suggestion().map(str::to_string)
        && !visible.is_empty()
    {
        let tint = color_hsla(terminal.ghost_color());
        let shaped = shape_overlay_line(&visible, &skin.font, tint, geometry.font_size, window);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a grid column is far below 2^24: exact in f32"
        )]
        let origin = point(
            bounds.origin.x + geometry.cell_width * (cursor.column.0 + 1) as f32,
            cursor_row_top,
        );
        let _ = shaped.paint(
            origin,
            geometry.cell_height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
        let mut log = walk_log.lock().expect("walk log");
        if log.ghost.as_deref() != Some(visible.as_str()) {
            println!(
                "dropterm: pane ghost now {:?} ({} cells past the caret)",
                visible,
                visible.chars().count()
            );
            log.ghost = Some(visible);
        }
    } else {
        // The ghost's dismissal is evidence too: the dismissal rows
        // (another keystroke, a resize, a focus loss) name it.
        let mut log = walk_log.lock().expect("walk log");
        if log.ghost.take().is_some() {
            println!("dropterm: pane ghost cleared");
        }
    }

    // The selection overlay: the range projected onto row spans,
    // the pane foreground at quarter alpha (the repo's text-selection
    // convention). Absolute line L sits at display row L + offset.
    if let Some(range) = term.selection.as_ref().and_then(|s| s.to_range(&term)) {
        let fg = hsla_fg(&skin.colors);
        let mut overlay = gpui::hsla(fg.h, fg.s, fg.l, 0.25);
        for span in selection::spans(&range, cols) {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap,
                clippy::cast_sign_loss,
                reason = "a selected line's absolute index plus the offset is a display row: bounded by the grid's own sizes"
            )]
            let row = (span.line + display_offset as i32) as usize;
            if row >= row_count {
                continue;
            }
            overlay.a = 0.25;
            #[expect(
                clippy::cast_precision_loss,
                reason = "grid columns and rows are far below 2^24: exact in f32"
            )]
            let (x, y, w) = (
                geometry.cell_width * span.start as f32,
                geometry.cell_height * row as f32,
                geometry.cell_width * (span.end - span.start) as f32,
            );
            let origin = point(bounds.origin.x + x, bounds.origin.y + y);
            let size = gpui::Size::new(w, geometry.cell_height);
            window.paint_quad(fill(gpui::Bounds { origin, size }, overlay));
        }
    }

    // The walk's caret evidence row: the caret cell, once per move.
    if let Some(row) = caret_row {
        let cell_at = (cursor.column.0, row);
        let mut log = walk_log.lock().expect("walk log");
        if log.caret != Some(cell_at) {
            println!(
                "dropterm: caret at col {} row {} (block, cell quad)",
                cell_at.0, cell_at.1
            );
            log.caret = Some(cell_at);
        }
    }

    // The completion menu over the prompt row (suggest-overlay
    // spec): the panel and its rows are issued after the grid, so
    // they float above it with no layering ceremony.
    if let Some(menu) = menu.as_ref() {
        paint_menu(menu, skin, bounds, &geometry, cursor_row_top, window, cx);
    }
}

/// A cosmic-text color as GPUI color (the ghost tint and the menu's
/// text seats — the engine hands scheme colors over in cosmic-text's
/// shape).
fn color_hsla(color: cosmic_text::Color) -> gpui::Hsla {
    gpui::rgb(u32::from(color.r()) << 16 | u32::from(color.g()) << 8 | u32::from(color.b())).into()
}

/// One text's natural shaped width in the pane's font.
fn shaped_width(
    text: &str,
    font: &gpui::Font,
    font_size: Pixels,
    window: &mut gpui::Window,
) -> f32 {
    shape_overlay_line(text, font, gpui::black(), font_size, window)
        .width
        .as_f32()
}

/// One overlay text line cut to its box (suggest-overlay SO-11): the
/// engine's own truncation, which keeps whole characters and appends
/// the marker while the result fits the width; the whole text when it
/// already fits. `None` when even the marker alone overflows the box:
/// a run never paints outside its box.
fn shape_overlay_line_fitting(
    text: &str,
    font: &gpui::Font,
    color: gpui::Hsla,
    font_size: Pixels,
    max_width: Pixels,
    window: &mut gpui::Window,
) -> Option<gpui::ShapedLine> {
    let text_system = window.text_system();
    let run = gpui::TextRun {
        len: text.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = [run];
    let mut wrapper = text_system.line_wrapper(font.clone(), font_size);
    let (text, runs) = wrapper.truncate_line(
        text.to_string().into(),
        max_width,
        "\u{2026}",
        &runs,
        gpui::TruncateFrom::End,
    );
    let shaped = text_system.shape_line(text, font_size, &runs, None);
    (shaped.width <= max_width).then_some(shaped)
}

/// Place one text run in the box the layout named: a right-aligned
/// run hugs the box's right edge, an overflowing run is cut with an
/// ellipsis, and an empty box, an empty text, or a box without the
/// room for the marker paints nothing.
fn place_run(
    text: &str,
    font: &gpui::Font,
    color: gpui::Hsla,
    run: &suggest::RunBox,
    font_size: Pixels,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    if text.is_empty() || run.width <= 0. {
        return;
    }
    let Some(shaped) =
        shape_overlay_line_fitting(text, font, color, font_size, px(run.width), window)
    else {
        return;
    };
    let align = if run.align_right {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    let _ = shaped.paint(
        point(px(run.x), px(run.y)),
        px(run.line_h),
        align,
        Some(px(run.width)),
        window,
        cx,
    );
}

/// A logical-pixel rectangle as GPUI bounds.
fn rect_of(rect: suggest::Rect) -> gpui::Bounds<Pixels> {
    gpui::Bounds {
        origin: point(px(rect.x), px(rect.y)),
        size: gpui::size(px(rect.w), px(rect.h)),
    }
}

/// The overlay menu's panel paint (suggest-overlay spec; the chrome
/// rich-input RI-7 built): the icon, the marked label (the typed
/// prefix semibold), the badge chip in its class color, the
/// description dim, the selection's tint, and the argument hint line
/// over the rows. [`suggest::layout_menu`] names every box; the paint
/// shapes each text for its width, hands the widths to the layout, and
/// places every run in its box. It holds no size of its own.
#[expect(
    clippy::too_many_lines,
    reason = "one panel painted in one pass — the measuring, the layout, and the rows' runs share the one geometry"
)]
fn paint_menu(
    menu: &suggest::MenuPaint,
    skin: &PaneSkin,
    bounds: gpui::Bounds<Pixels>,
    geometry: &GridGeometry,
    prompt_row_top: Pixels,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    let theme = cx.theme();
    let fg = theme.popover_foreground;
    let dim = gpui::hsla(fg.h, fg.s, fg.l, 0.55);
    let palette = TokenPalette::for_scheme(fg.l > 0.5);
    let cell_w = geometry.cell_width.as_f32();
    let cell_h = geometry.cell_height.as_f32();
    let font_px = geometry.font_size;
    let mut mark_font = skin.font.clone();
    mark_font.weight = FontWeight::SEMIBOLD;

    // The visible window, under the pane's row budget.
    let range = suggest::menu_visible_window(menu.scroll, menu.rows.len(), menu.visible_rows);
    if range.is_empty() {
        return;
    }
    let rows = &menu.rows[range.clone()];
    let selected = range
        .contains(&menu.selected)
        .then_some(menu.selected - range.start);

    // Every text shaped once for its natural width: the layout reads
    // the widths and names the boxes. The two fixed columns are the
    // widest glyph of the icon vocabulary and the widest word of the
    // badge vocabulary.
    let icon_column = suggest::BADGE_WORDS
        .iter()
        .map(|badge| {
            shaped_width(
                &suggest::icon_for(badge).to_string(),
                &skin.font,
                font_px,
                window,
            )
        })
        .fold(0., f32::max);
    let badge_column = suggest::BADGE_WORDS
        .iter()
        .map(|badge| shaped_width(badge, &skin.font, font_px, window))
        .fold(0., f32::max);
    let widths: Vec<suggest::MenuRowWidths> = rows
        .iter()
        .map(|row| {
            let marked_byte = row
                .label
                .char_indices()
                .nth(row.marked)
                .map_or(row.label.len(), |(byte, _)| byte);
            suggest::MenuRowWidths {
                marked: shaped_width(&row.label[..marked_byte], &mark_font, font_px, window),
                label: shaped_width(&row.label[marked_byte..], &skin.font, font_px, window),
                description: row
                    .description
                    .as_deref()
                    .map_or(0., |text| shaped_width(text, &skin.font, font_px, window)),
            }
        })
        .collect();
    let hint_widths = menu.hint.as_ref().map(|(name, description)| {
        (
            shaped_width(name, &mark_font, font_px, window),
            description
                .as_deref()
                .map(|text| shaped_width(text, &skin.font, font_px, window)),
        )
    });
    let layout = suggest::layout_menu(&suggest::MenuLayoutInput {
        cell_w,
        cell_h,
        chrome: menu.chrome,
        metrics: suggest::MenuMetrics {
            icon_column,
            badge_column,
        },
        rows,
        widths: &widths,
        hint: hint_widths,
        pane: suggest::Rect {
            x: bounds.origin.x.as_f32(),
            y: bounds.origin.y.as_f32(),
            w: bounds.size.width.as_f32(),
            h: bounds.size.height.as_f32(),
        },
        prompt_row_top: prompt_row_top.as_f32(),
        budget: menu.visible_rows,
        selected,
    });
    if layout.rows.is_empty() {
        return;
    }

    // The panel.
    let mut panel_quad = fill(rect_of(layout.panel), theme.popover);
    panel_quad.corner_radii = gpui::Corners::all(px(layout.corner_radius));
    panel_quad.border_widths = gpui::Edges::all(px(layout.border_width));
    panel_quad.border_color = theme.border;
    window.paint_quad(panel_quad);

    // The argument hint line over the rows: the command semibold,
    // its description dim.
    if let (Some((name, description)), Some((name_text, description_text))) =
        (layout.hint, menu.hint.as_ref())
    {
        place_run(name_text, &mark_font, fg, &name, font_px, window, cx);
        if let (Some(box_), Some(text)) = (description, description_text.as_deref()) {
            place_run(text, &skin.font, dim, &box_, font_px, window, cx);
        }
    }

    // The selected row's tint.
    if let Some(selection) = layout.selection {
        window.paint_quad(fill(rect_of(selection), gpui::hsla(fg.h, fg.s, fg.l, 0.12)));
    }

    // The rows: icon, the marked label, the badge, the description.
    let badge_color = |badge: &str| -> gpui::Hsla {
        match badge {
            "cmd" => palette.cmd,
            "flag" => palette.flag,
            "folder" | "file" => palette.string,
            "env" => palette.err,
            "hist" => dim,
            _ => fg,
        }
    };
    for (row, boxes) in rows.iter().zip(&layout.rows) {
        if let (Some(icon), Some(box_)) = (row.icon, boxes.icon) {
            place_run(
                &icon.to_string(),
                &skin.font,
                dim,
                &box_,
                font_px,
                window,
                cx,
            );
        }
        // The marked label: the typed prefix semibold, the rest
        // normal, split at the char mark.
        let marked_byte = row
            .label
            .char_indices()
            .nth(row.marked)
            .map_or(row.label.len(), |(byte, _)| byte);
        place_run(
            &row.label[..marked_byte],
            &mark_font,
            fg,
            &boxes.marked,
            font_px,
            window,
            cx,
        );
        if let Some(box_) = boxes.label {
            place_run(
                &row.label[marked_byte..],
                &skin.font,
                fg,
                &box_,
                font_px,
                window,
                cx,
            );
        }
        if let (Some(badge), Some(box_)) = (row.badge, boxes.badge) {
            place_run(
                badge,
                &skin.font,
                badge_color(badge),
                &box_,
                font_px,
                window,
                cx,
            );
        }
        if let (Some(description), Some(box_)) = (row.description.as_deref(), boxes.description) {
            place_run(description, &skin.font, dim, &box_, font_px, window, cx);
        }
    }
}

/// The mock's token palette (rich-input RI-6; the menu's badge
/// colors, suggest-overlay spec): the light/dark pairs keyed on the
/// scheme's foreground luminance — command, flag, string, and the
/// error red.
struct TokenPalette {
    cmd: gpui::Hsla,
    flag: gpui::Hsla,
    string: gpui::Hsla,
    err: gpui::Hsla,
}

impl TokenPalette {
    fn for_scheme(light: bool) -> Self {
        Self {
            cmd: hex_hsla(if light { 0x174_7c2 } else { 0x82b_7ff }),
            flag: hex_hsla(if light { 0x966_60a } else { 0xffd_37e }),
            string: hex_hsla(if light { 0x177_245 } else { 0x93e_6a5 }),
            err: hex_hsla(if light { 0xc03_434 } else { 0xff8_080 }),
        }
    }
}

fn hex_hsla(hex: u32) -> gpui::Hsla {
    gpui::rgb(hex).into()
}

/// One overlay text line — the ghost's visible string or a menu row
/// — shaped once in the pane's font at its color, natural width (no
/// cell-grid forcing: the overlays are not the grid).
fn shape_overlay_line(
    text: &str,
    font: &gpui::Font,
    color: gpui::Hsla,
    font_size: Pixels,
    window: &mut gpui::Window,
) -> gpui::ShapedLine {
    window.text_system().shape_line(
        text.into(),
        font_size,
        &[gpui::TextRun {
            len: text.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }],
        None,
    )
}

/// The pane's own background under a paint: the plan's layers —
/// the scheme quad, the `Contain` strips, the image (the pane is
/// the clip) — and with no backdrop the plan is the single scheme
/// quad at the window opacity, exactly the paint before a backdrop
/// landed. The decision is the pure [`super::backdrop`]; this is
/// its dumb applier.
fn pane_background(skin: &PaneSkin, bounds: gpui::Bounds<Pixels>, window: &mut gpui::Window) {
    let plan = super::backdrop::backdrop_plan(
        skin.opacity_alpha,
        &skin.colors,
        skin.backdrop.as_ref(),
        bounds,
    );
    if let Some(scheme) = plan.scheme {
        window.paint_quad(fill(bounds, scheme));
    }
    if !plan.strips.is_empty() {
        let mut strip_color = grid::window_background(&skin.colors);
        strip_color.a = plan.strips_alpha;
        for strip in &plan.strips {
            window.paint_quad(fill(*strip, strip_color));
        }
    }
    if let (Some(image_bounds), Some(shown)) = (plan.image, skin.backdrop.as_ref()) {
        // The paint itself has no headless pin: `backdrop_plan` is
        // its proof, and the task says so.
        let _ = window.paint_image(
            bounds,
            image_bounds,
            gpui::Corners::default(),
            Arc::clone(&shown.image),
            0,
            false,
        );
    }
}

/// The scheme's foreground as GPUI color (the selection overlay's
/// tint).
fn hsla_fg(colors: &Colors) -> gpui::Hsla {
    let fg = grid::resolve_color(
        colors,
        alacritty_terminal::vte::ansi::Color::Named(
            alacritty_terminal::vte::ansi::NamedColor::Foreground,
        ),
    );
    gpui::rgb(u32::from(fg.r) << 16 | u32::from(fg.g) << 8 | u32::from(fg.b)).into()
}

/// Resize the engine to the pane's granted bounds — this frame
/// already renders the new grid (SIGWINCH rides the notifier), and
/// the transition logs the walk's resize evidence row. The decision
/// is the pure `resize_px` (the testable seam); this wrapper reads
/// the engine's own cell metrics and applies the request. `true` is
/// a real request — the frame the granted size landed on; `false` is
/// the zero-width pre-configure frame, which touches nothing.
fn resize_to_bounds(
    terminal: &mut Terminal,
    bounds: gpui::Bounds<Pixels>,
    reserved_width: f32,
) -> bool {
    let size = terminal.size();
    let Some(px_size) = resize_px(bounds, size.cell_width, size.cell_height, reserved_width) else {
        return false;
    };
    if (size.width, size.height) != px_size {
        terminal.resize(px_size.0, px_size.1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px clamped above one cell and far below 2^24: exact in f32"
        )]
        let (w, h) = (px_size.0 as f32, px_size.1 as f32);
        let grid = grid::grid_of(w, h, size.cell_width, size.cell_height);
        println!("dropterm: pane resize {px_size:?} -> grid {grid:?} (Term::resize + SIGWINCH)");
    }
    true
}

/// The frame's px request: `None` when the frame must not touch the
/// engine. The pixel request is clamped to the engine's own one-cell
/// floor *before* the comparison, so a sub-cell window converges
/// (the engine's internal clamp would otherwise store one-cell
/// dimensions against a sub-cell request every frame — the first
/// walk's oscillation). A zero-width grant is never a request: a
/// freshly opened window (the surface, the keyboard-hold swap) maps
/// its first frame before the compositor's configure lands — width
/// 0, the height carried over — and resizing then drives the shell
/// through a one-column grid (SIGWINCH); bash repaints its prompt
/// wrapped, the fragments survive the configure frame's resize-back,
/// and every hide/show toggle piles another layer onto the grid (the
/// toggle corruption walk). The configure frame carries the real
/// width and resizes once.
fn resize_px(
    bounds: gpui::Bounds<Pixels>,
    cell_width: f32,
    cell_height: f32,
    reserved_width: f32,
) -> Option<(u32, u32)> {
    // The scrollbar strip (terminal-scrollbar spec) is the
    // reservation: the request's width minus what the pane keeps for
    // the strip, floored at zero — the one-cell clamp below still
    // holds the smallest pane, and a zero remainder is never a
    // request.
    let width = (bounds.size.width.as_f32() - reserved_width).max(0.);
    if width <= 0. {
        return None;
    }
    let height = bounds.size.height.as_f32().max(0.);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell and surface px are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let px_size = (
        width.max(cell_width.ceil()).round() as u32,
        height.max(cell_height.ceil()).round() as u32,
    );
    Some(px_size)
}

/// Shape one projected run onto its own cells. The snap GPUI applies
/// to a forced line steps glyphs by the FORCE WIDTH itself —
/// `forced_x = glyph_index * force_width`, the snap's own "cell
/// counter" — so the force passed here is the CELL width, never the
/// run's total span: a span-force displaces every glyph past the
/// run's half to multiples of the whole span (the overlapping-text
/// regression's mechanism). Under the per-cell force a run's glyph
/// *i* lands at `i * cell_width` from the run's origin, so the run's
/// cells and its glyphs agree.
fn shape_run(
    run: &StyledRun,
    font: &gpui::Font,
    geometry: &GridGeometry,
    text_system: &gpui::WindowTextSystem,
) -> gpui::ShapedLine {
    let mut run_font = font.clone();
    if run.bold {
        run_font.weight = FontWeight::BOLD;
    }
    if run.italic {
        run_font.style = gpui::FontStyle::Italic;
    }
    let underline = run.underline.then(|| UnderlineStyle {
        color: Some(run.fg),
        thickness: px(1.),
        wavy: false,
    });
    let strikethrough = run.strikethrough.then(|| gpui::StrikethroughStyle {
        color: Some(run.fg),
        thickness: px(1.),
    });
    let text_runs = [gpui::TextRun {
        len: run.text.len(),
        font: run_font,
        color: run.fg,
        background_color: run.bg,
        underline,
        strikethrough,
    }];
    text_system.shape_line(
        run.text.as_str().into(),
        geometry.font_size,
        &text_runs,
        Some(geometry.cell_width),
    )
}

// -- kept rows ---------------------------------------------------------------
//
// A frame used to project and shape every visible row again. GPUI's
// line cache keeps only what the last two frames shaped, so a tab's
// rows re-shaped whole at every switch back to it, and a frame that
// moved one row still paid for the rest. The pane now keeps each
// display row's shaped runs for as long as the row's cells, the caret,
// and the shaping inputs stand: a frame syncs the kept rows against
// the grid and shapes only what moved.

/// What a kept row was shaped under: the font, its size, the cell
/// width its runs are forced to, and the scheme the projection
/// resolved colors through. A change in any re-shapes every row.
#[derive(Clone)]
struct RowKey {
    font: gpui::Font,
    font_size: u32,
    cell_width: u32,
    colors: Colors,
}

impl RowKey {
    /// Whether the two keys shape a row the same way (`Colors` has no
    /// equality of its own: its entries compare by index).
    fn matches(&self, other: &Self) -> bool {
        self.font == other.font
            && self.font_size == other.font_size
            && self.cell_width == other.cell_width
            && (0..alacritty_terminal::term::color::COUNT)
                .all(|index| self.colors[index] == other.colors[index])
    }
}

/// One shaped run of a kept row, ready to paint: the cell it starts
/// at and the cells it spans, its shaped line (`None` for a spacer
/// run, which owns its cell and no glyphs), and the background the
/// paint fills behind it.
struct KeptRun {
    start_col: usize,
    cell_len: usize,
    shaped: Option<gpui::ShapedLine>,
    bg: Option<gpui::Hsla>,
}

/// One display row as its last shaping left it.
struct KeptRow {
    /// The row's cells at the shaping: a row that still compares equal
    /// is still what these runs paint.
    cells: Vec<Cell>,
    /// The caret's column in this row when it was shaped (`None`: the
    /// caret stood elsewhere) — the caret splits and inverts its own
    /// cell.
    caret: Option<usize>,
    runs: Vec<KeptRun>,
    /// The joined run text — the walk log's evidence row.
    text: String,
}

impl KeptRow {
    fn empty() -> Self {
        Self {
            cells: Vec::new(),
            caret: None,
            runs: Vec::new(),
            text: String::new(),
        }
    }
}

/// The pane's visible rows, kept across frames behind the paint's lock.
#[derive(Default)]
pub(crate) struct KeptRows {
    key: Option<RowKey>,
    rows: Vec<KeptRow>,
    /// A row's cells on their way to its settling (reused across frames).
    scratch: Vec<Cell>,
    /// Rows re-shaped since the pane's construction: the headless pins'
    /// count of the shaping a frame did.
    reshaped: u64,
}

impl KeptRows {
    /// The rows re-shaped since construction.
    pub(crate) fn reshaped(&self) -> u64 {
        self.reshaped
    }

    fn len(&self) -> usize {
        self.rows.len()
    }

    /// Brings the kept rows up to the grid's display, `display` walking
    /// it top row first: a row whose cells and caret compare equal to
    /// what it was shaped under keeps its runs, and any other row —
    /// and every row, once the key moves — is projected and shaped
    /// again through `shape`.
    fn sync<'a>(
        &mut self,
        display: impl Iterator<Item = alacritty_terminal::grid::Indexed<&'a Cell>>,
        rows: usize,
        caret_row: Option<usize>,
        caret_col: usize,
        key: RowKey,
        mut shape: impl FnMut(&StyledRun) -> gpui::ShapedLine,
    ) {
        if self.key.as_ref().is_none_or(|kept| !kept.matches(&key)) {
            self.rows.clear();
        }
        self.key = Some(key);
        self.rows.resize_with(rows, KeptRow::empty);
        let mut line: Option<Line> = None;
        let mut row = 0usize;
        self.scratch.clear();
        for indexed in display {
            if line != Some(indexed.point.line) {
                if line.is_some() {
                    self.settle(row, caret_row, caret_col, &mut shape);
                    row += 1;
                }
                line = Some(indexed.point.line);
                self.scratch.clear();
            }
            self.scratch.push(indexed.cell.clone());
        }
        if line.is_some() {
            self.settle(row, caret_row, caret_col, &mut shape);
        }
    }

    /// Settles row `row` against its gathered cells: a standing row keeps
    /// its runs, a moved one takes them and is shaped again.
    fn settle(
        &mut self,
        row: usize,
        caret_row: Option<usize>,
        caret_col: usize,
        shape: &mut impl FnMut(&StyledRun) -> gpui::ShapedLine,
    ) {
        let caret = (caret_row == Some(row)).then_some(caret_col);
        let Some(colors) = self.key.as_ref().map(|key| &key.colors) else {
            return;
        };
        let Some(kept) = self.rows.get_mut(row) else {
            return;
        };
        if kept.caret == caret && kept.cells.as_slice() == self.scratch.as_slice() {
            return;
        }
        // The row moved: its gathered cells become the kept row's, and
        // the projection and the shaper run for it once.
        let cells = std::mem::take(&mut self.scratch);
        self.scratch = Vec::with_capacity(cells.len());
        let runs = grid::project_row(&cells, colors, caret);
        let mut text = String::new();
        let runs = runs
            .iter()
            .map(|run| {
                let shaped = (!run.text.is_empty()).then(|| shape(run));
                text.push_str(&run.text);
                KeptRun {
                    start_col: run.start_col,
                    cell_len: run.cell_len,
                    shaped,
                    bg: run.bg,
                }
            })
            .collect();
        *kept = KeptRow {
            cells,
            caret,
            runs,
            text,
        };
        self.reshaped += 1;
    }
}

/// Paint one kept row: each run shaped alone onto its own cells and
/// placed at its start column — every glyph sits on its grid columns
/// whatever the wide chars before it did (the old whole-row shape
/// stacked the shaper's natural advances, so a fallback-font emoji that
/// does not advance exactly two cells pushed every glyph after it left
/// — select-accuracy S2's defect). All run backgrounds land before any
/// glyphs, so a spacer run's cell rect — the wide glyph's tail cell, at
/// its own column — never covers the glyph it overlaps.
fn paint_row(
    row: &KeptRow,
    geometry: &GridGeometry,
    origin: gpui::Point<Pixels>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    let run_origin = |run: &KeptRun| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a grid's column count is far below 2^24: exact in f32"
        )]
        let x = origin.x + geometry.cell_width * run.start_col as f32;
        point(x, origin.y)
    };
    for run in &row.runs {
        match (&run.shaped, run.bg) {
            // A spacer run owns its cell but no glyphs: its rect paints
            // straight (the shaper has nothing to place), and the run's
            // empty text keeps the joined row text — the walk-log's
            // evidence — byte-identical.
            (None, Some(bg)) => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a run's cell count is far below 2^24: exact in f32"
                )]
                let width = geometry.cell_width * run.cell_len as f32;
                window.paint_quad(fill(
                    gpui::Bounds {
                        origin: run_origin(run),
                        size: gpui::Size::new(width, geometry.cell_height),
                    },
                    bg,
                ));
            }
            // The background pass under this run's own glyphs.
            // `ShapedLine::paint` draws glyphs, underlines and strikes
            // only — a run's `background_color` reaches pixels solely
            // through this pass, without which an INVERSE span (bash's
            // bracketed-paste preview among them) paints its glyphs in
            // the swapped foreground over the pane background: text
            // present, the line reading blank until the program redraws
            // it plain. Runs without a background skip the pass and pay
            // nothing.
            (Some(shaped), Some(_)) => {
                let _ = shaped.paint_background(
                    run_origin(run),
                    geometry.cell_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            _ => {}
        }
    }
    for run in &row.runs {
        if let Some(shaped) = &run.shaped {
            let _ = shaped.paint(
                run_origin(run),
                geometry.cell_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}

/// The scheme the pane resolves for a config at boot — the effective
/// colors chain with no profile (single pane, no tabs yet) and the
/// preference's own dark/light; `System` follows the real OS mode
/// the system-mode cell holds (theme-defaults td-2). The user
/// schemes ride in from the shell's holder (theme-files F2: a
/// stored user-scheme name resolves through them).
pub(crate) fn boot_colors(
    config: &dropterm::core::config::DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) -> Colors {
    let is_dark = dropterm::core::theme_glue::effective_is_dark(
        config.theme_preference,
        dropterm::core::system_mode::is_dark(),
    );
    dropterm::core::theme_glue::effective_colors(config, None, is_dark, user_schemes)
}

// --- the test-only pane-pump hand-off (pty-gate-harness spec) ---
//
// The production pump's `recv().await` registers a tokio waker on the
// gpui executor, and the engine's senders live on foreign threads (the
// PTY reader, generator waiters): any send or drop landing inside a
// poll window schedules the pump from that thread, and the gpui *test*
// scheduler aborts the test as nondeterministic
// (docs/docs/research/pty-test-gate.md). Armed tests boot panes whose
// pump never exists: the boot trays the event receiver instead, the
// test drains it on the test thread (`drain_deferred_events`), and the
// foreign wakes have no registered waker to trip the gate with.

#[cfg(test)]
thread_local! {
    static PUMP_HANDOFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PUMP_TRAY: std::cell::RefCell<Vec<mpsc::UnboundedReceiver<(TabId, TermEvent)>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Arms the hand-off for the guard's lifetime: every pane boot on this
/// thread (a test's own `boot_pane` call, or one a shell verb makes
/// internally) skips the pump and trays its receiver. Drop disarms.
#[cfg(test)]
pub(crate) struct PanePumpHandoff;

#[cfg(test)]
impl PanePumpHandoff {
    pub(crate) fn arm() -> Self {
        PUMP_HANDOFF.with(|cell| cell.set(true));
        Self
    }
}

#[cfg(test)]
impl Drop for PanePumpHandoff {
    fn drop(&mut self) {
        PUMP_HANDOFF.with(|cell| cell.set(false));
    }
}

/// Everything the armed boots trayed, in boot order, and disarmed.
#[cfg(test)]
pub(crate) fn take_deferred_pane_events() -> Vec<mpsc::UnboundedReceiver<(TabId, TermEvent)>> {
    PUMP_TRAY.with(|tray| std::mem::take(&mut *tray.borrow_mut()))
}

#[cfg(test)]
fn pane_pump_handoff_armed() -> bool {
    PUMP_HANDOFF.with(std::cell::Cell::get)
}

/// The pane factory the walk harness and the shell wiring share:
/// pane and pump in one entity.
#[expect(
    clippy::too_many_arguments,
    reason = "the pane's construction inputs: the engine, the scheme trio, the keybind overlay, and the event channel — a param struct would hide the spawn's one-shot shape"
)]
pub(crate) fn pane_with_pump(
    cx: &mut App,
    id: TabId,
    terminal: Arc<Mutex<Terminal>>,
    colors: &Colors,
    opacity: u8,
    font: gpui::Font,
    options: TerminalOptions,
    custom_binds: &std::collections::BTreeMap<String, dropterm::core::keybinds::Binding>,
    events: mpsc::UnboundedReceiver<(TabId, TermEvent)>,
) -> Entity<TerminalPane> {
    let binds = input::effective_key_binds(custom_binds);
    let focus = cx.focus_handle();
    cx.new(|cx| {
        let mut pane =
            TerminalPane::new(id, terminal, *colors, opacity, font, binds, options, focus);
        // The armed hand-off (pty-gate-harness): no pump task exists,
        // so no waker sits on the test executor; the trayed receiver
        // is the test's to drain on the test thread.
        #[cfg(test)]
        if pane_pump_handoff_armed() {
            PUMP_TRAY.with(|tray| tray.borrow_mut().push(events));
            return pane;
        }
        pane.spawn_pump(events, cx);
        pane
    })
}

/// The per-tab appearance a spawn resolves — the profile seams'
/// `profile.override ?? global` per field (scheme, font family and
/// size, opacity, scrollback), resolved once here so the pane's boot
/// and the suggest options read one shape.
#[derive(Clone)]
pub(crate) struct PaneAppearance {
    pub colors: Colors,
    pub font_size: u16,
    pub font_name: String,
    pub opacity: u8,
    pub scrollback: u32,
}

/// The pane's spawn request (py-5): everything `boot_pane` needs
/// beyond the config, resolved from a [`SpawnCommand`] through core's
/// one spawn resolution — the PTY shape (the command-then-shell wrap,
/// the degradations, the env merge), the suggest gate's spawn truth
/// (the command's program, never the wrapper), the profile id the
/// spawn ran under (recorded on the tab, saved by the session), and
/// the per-tab appearance the id resolves.
#[derive(Clone)]
pub(crate) struct PaneRequest {
    pub program: String,
    pub args: Vec<String>,
    /// The directory the PTY execs in (`None` inherits this
    /// process's — the session restore's validated cwd rides here).
    /// A WSL row answers `None`: its folder rides the line's `--cd`,
    /// never the PTY (windows-wsl, P61).
    pub cwd: Option<std::path::PathBuf>,
    /// The env map merged over the inherited environment at exec
    /// (empty = inherit untouched).
    pub env: std::collections::HashMap<String, String>,
    /// The program word the tab is *spawned as* — the path provider's
    /// allowlist gates on the command's program, never the wrap.
    pub spawned_as: String,
    /// The profile id this spawn runs under, `None` on every plain
    /// and degraded arm.
    pub profile_id: Option<String>,
    /// The distribution's seed facts, when the spawn named WSL and
    /// the reads answered (windows-wsl, P62) — the engine's history
    /// seed reads through them.
    pub spawn_wsl: Option<dropterm::core::wsl::WslTab>,
    pub appearance: PaneAppearance,
}

impl PaneRequest {
    /// Resolves a [`SpawnCommand`] against the config into the pane's
    /// boot shape: core's `spawn_parts` (the one resolution both
    /// frontends share) plus the appearance seams re-resolving the
    /// profile id (the libcosmic `spawn_terminal`'s own chain — the
    /// preset's overrides, else the global picks; the plain arm is
    /// literally [`boot_colors`], the gm-2 one-chain pin). The
    /// injection decision reads the same profile's `shell_integration`
    /// override, else the global. The folder rides the decision
    /// (windows-wsl, P61): a WSL row's `--cd` carries it on the line
    /// and the PTY gets none.
    pub(crate) fn for_command(
        command: &dropterm::core::spawn::SpawnCommand,
        cwd: Option<std::path::PathBuf>,
        config: &dropterm::core::config::DropTermConfig,
        user_schemes: &[dropterm::core::theme_files::UserScheme],
    ) -> Self {
        let parts = dropterm::core::spawn::spawn_parts(command, config);
        // The decision, applied once here (shell-integration spec,
        // SI-6; the WSL arm through the same seam, windows-wsl P61):
        // this is the one construction path every spawn shares — the
        // app shell and the walk harness alike — so the emitters ride
        // whatever argv this request builds. A skip keeps the parts
        // byte-for-byte; the unsupported shells' silence is the
        // suite's default (`/bin/sh` never integrates, never logs).
        let decision = dropterm::core::shell_integration::decide_in(command, &parts, config, cwd);
        let parts = decision.parts;
        let profile = parts
            .profile_id
            .as_deref()
            .and_then(|id| dropterm::core::profile::find(&config.profiles, id));
        let colors = match profile {
            // The boot-time mode resolution mirrors `boot_colors`'s
            // (the one-chain pin): `System` follows the real OS mode
            // the system-mode cell holds.
            Some(profile) => {
                let is_dark = dropterm::core::theme_glue::effective_is_dark(
                    config.theme_preference,
                    dropterm::core::system_mode::is_dark(),
                );
                dropterm::core::theme_glue::effective_colors(
                    config,
                    Some(profile),
                    is_dark,
                    user_schemes,
                )
            }
            None => boot_colors(config, user_schemes),
        };
        let appearance = PaneAppearance {
            colors,
            font_size: dropterm::core::profile::effective_font_size(profile, config.font_size),
            font_name: dropterm::core::profile::effective_font_name(profile, &config.font_name)
                .to_string(),
            opacity: dropterm::core::profile::effective_opacity(profile, config.opacity),
            scrollback: dropterm::core::profile::effective_scrollback(
                profile,
                config.scrollback_lines,
            ),
        };
        Self {
            program: parts.program,
            args: parts.trailing,
            cwd: decision.cwd,
            env: parts.env,
            spawned_as: dropterm::core::spawn::spawned_as_program(command, config),
            profile_id: parts.profile_id,
            spawn_wsl: decision.spawn_wsl,
            appearance,
        }
    }
}

/// The one construction path for a pane and its engine terminal —
/// the walk harness and the app shell share it (gpui-terminal Task
/// 4's integration): request → host → PTY → engine → the pane entity
/// with its pump and the config's keybind overlay. The request is
/// core's spawn resolution applied ([`PaneRequest::for_command`] —
/// the wrap, the degradations, the env merge, the per-profile
/// appearance); the plain default spawns ride `default_spawn_command`
/// so a configured `default_profile` owns them exactly as on
/// libcosmic. The completions table is the app's shared load
/// (async-completions): `None` means the background load has not
/// landed yet, and the pane carries the empty placeholder plus the
/// loading flag until the load's `set_config` pass swaps the real
/// table in. The optional channel carries the pane's handed-up
/// signals (its Hide action, its terminal's exit request) to a shell
/// that owns the tab fleet (the walk's standalone pane passes `None`
/// and only logs).
pub(crate) fn boot_pane(
    cx: &mut App,
    config: &dropterm::core::config::DropTermConfig,
    request: PaneRequest,
    specs_table: Option<&Arc<[dropterm::core::terminal::suggest::SpecCommand]>>,
    id: TabId,
    shell_signals: Option<std::sync::mpsc::Sender<PaneSignal>>,
) -> Option<(Arc<Mutex<Terminal>>, Entity<TerminalPane>)> {
    // The view-test suite never hears the generator's landed-fetch
    // wakeup (the engine's suppression switch, core::terminal):
    // the wakeup is a foreign-thread wake the gpui test scheduler
    // aborts on. cfg(test) keeps the app's boot untouched, and the
    // call runs before any pane here spawns a worker.
    #[cfg(test)]
    dropterm::core::terminal::suppress_generator_wakeups();
    let colors = request.appearance.colors;
    // The configured family rides the boot: the host resolves
    // `font_name` against the held fonts (the fallback walk owns an
    // empty or unheld name), so a pane spawns in the picked face.
    let configured_family = config.font_name.trim();
    let host = crate::terminal::host::GpuiHost::new(
        cx,
        (!configured_family.is_empty()).then_some(configured_family),
    );
    let font = host.font();
    println!(
        "dropterm: pane pty spawning {} {:?} (spawned as {})",
        request.program, request.args, request.spawned_as
    );
    let pty_options = alacritty_terminal::tty::Options {
        shell: Some(alacritty_terminal::tty::Shell::new(
            request.program,
            request.args,
        )),
        working_directory: request.cwd,
        drain_on_exit: true,
        env: request.env,
        // The Windows shell's arguments escape by the C runtime's rules
        // (windows-boot's Amendment 1, P77); the field is Windows-only.
        #[cfg(target_os = "windows")]
        escape_args: true,
    };
    // The pane's profile, resolved from the request's recorded id
    // against the config: fifteen option keys resolve through it, so
    // a plain tab and a dangling id take the global set alike.
    let profile = request
        .profile_id
        .as_deref()
        .and_then(|id| dropterm::core::profile::find(&config.profiles, id));
    let mut options = suggest::pane_options(config, specs_table, profile);
    options.spawned_program = request.spawned_as;
    options.spawn_wsl = request.spawn_wsl;
    options.font_size = request.appearance.font_size;
    let term_config = alacritty_terminal::term::Config {
        scrolling_history: request.appearance.scrollback as usize,
        ..alacritty_terminal::term::Config::default()
    };
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let terminal = Terminal::new(
        Box::new(host),
        id,
        event_tx,
        term_config,
        &pty_options,
        &options,
        &colors,
    )
    .map_err(|err| eprintln!("dropterm: pane pty spawn failed: {err:?}"))
    .ok()?;
    let terminal = Arc::new(Mutex::new(terminal));
    let pane = pane_with_pump(
        cx,
        id,
        Arc::clone(&terminal),
        &colors,
        config.opacity,
        font,
        options,
        &config.custom_key_binds,
        event_rx,
    );
    // The profile's baked pair lands before the first frame, through
    // the arms the live config pass uses. `set_font_family` takes a
    // resolved family: the host lands its input verbatim, so an empty
    // or unheld name takes the fallback walk here, as it does for a
    // live edit.
    let baked_family = request.appearance.font_name.trim();
    let family = crate::terminal::host::resolve_family(
        cx.text_system(),
        (!baked_family.is_empty()).then_some(baked_family),
    );
    pane.update(cx, |pane, cx| {
        pane.set_opacity(request.appearance.opacity, cx);
        // The strip's bake (terminal-scrollbar spec) rides the same
        // block: the config's flag lands before the first frame
        // through the live arm, so a fresh tab opens at the setting.
        pane.set_scrollbar(config.scrollbar_visible, cx);
        pane.set_font_family(&family, cx);
        // The backdrop lands beside the opacity, before the first
        // frame: every boot site funnels through this block, and the
        // resolve is the path-keyed cache's one door (a dead or
        // undecodable path resolves `None` — the pane boots flat).
        let backdrop = config.background_image.as_ref().and_then(|path| {
            super::backdrop::resolve(
                path,
                config.background_image_mode,
                config.background_image_opacity,
                request.appearance.opacity,
            )
        });
        pane.set_background(backdrop, cx);
        pane.shell_signals = shell_signals;
    });
    Some((terminal, pane))
}

#[cfg(test)]
mod tests;
