// SPDX-License-Identifier: GPL-3.0-only

//! The terminal pane view: the render entity that owns the engine's
//! [`Terminal`], drives it on the same paths the libcosmic widget drives
//! (resize on view-size change, `update()` on wakeup, `set_focused` for the
//! caret) and paints projected grid rows through GPUI's shaper, one shaped
//! line per row, its width forced to the cell grid, its runs carrying the
//! scheme's colors and the cell attributes.
//!
//! Damage discipline (a planning ruling): frames are demanded by content,
//! not by a clock. The event pump notifies on the engine's wakeups (PTY
//! output) and on the view's own state changes, and an idle pane paints
//! nothing new. Within a frame the per-row shaping rides GPUI's layout
//! cache, so unchanged rows re-shape as cache hits.
//!
//! The paint closures cannot hold `&mut` pane state (GPUI elements are
//! `'static`), so the walk's evidence dedup lives in a shared [`WalkLog`]
//! the closures own a handle to.

use std::sync::{Arc, Mutex};

use alacritty_terminal::event::Event as TermEvent;
#[cfg(test)]
use alacritty_terminal::grid::Dimensions as _;
#[cfg(test)]
use alacritty_terminal::index::Line;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::color::Colors;
use gpui::{
    App, Context, Entity, FontWeight, Pixels, TextAlign, UnderlineStyle, canvas, div, fill, point,
    prelude::*, px,
};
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
use dropterm::core::terminal::user_var;

use alacritty_terminal::index::Column;

use super::clipboard;
use super::grid::{self, StyledRun};
use super::input::{self, Chord, KeyInput, KeyModes, TermAction};
use super::selection::{self, ClickKind};
use super::suggest;

mod actions;
mod paint;

use paint::{KeptRows, paint_pane};

#[cfg(test)]
use paint::{
    RowKey, resize_px, shape_overlay_line, shape_overlay_line_fitting, shape_run, viewport_bounds,
};
mod pointer;

gpui::actions!(dropterm_gpui, [TerminalTab, TerminalBackTab]);

/// The pane's Tab claim: the Kit Root registers a global-path
/// `"tab"`/`"shift-tab"` focus-traversal binding in its own Root context
/// (gpui-base `root.rs:44`), and a consumed binding returns before any key
/// listener runs, so a pane that claims nothing never sees bare Tab,
/// whatever the compositor delivered (A1's ten silent presses). The pane is
/// a text surface over a shell: it answers by binding the same keystrokes
/// in its own deeper "Terminal" context and forwarding them into
/// [`TerminalPane::on_key`], the exact path letters take, so the suggest
/// menu's Accept-first routing, the chord table, and every other rule apply
/// unchanged, while non-terminal surfaces (settings inputs, dialogs) keep
/// the Root's traversal.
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
    /// The hovered link changed: `Some` is the new hit, `None` the pointer
    /// left the last link. The tab rides the signal because the shell
    /// drains one shared channel for every pane; telling plugins about the
    /// hover is link-hooks' work, so the shell only logs for now.
    LinkHover(TabId, Option<LinkHit>),
    /// A link was opened from the pane: the Ctrl+click's release on the
    /// link its press took. The tab rides for `LinkHover`'s reason; the
    /// shell asks the plugins, then the core rules.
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
    /// The inline-image pixels-to-handles cache: one `RenderImage` per
    /// engine image id, shared into the paint closure like the walk log.
    image_cache: Arc<Mutex<super::images::ImageCache>>,
    /// The viewport's window-space origin the last frame painted, the
    /// grid's top-left under the pane's top padding — the pointer
    /// handlers' window→pane conversion input. GPUI's mouse events
    /// carry window coordinates (the status band's own conversion is
    /// the precedent), and the pane sits below the bands; zero until
    /// the first frame paints.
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
    /// release: `Some` for exactly one press-to-release, and the release
    /// opens it only where it resolves to this same link.
    link_gesture: Option<LinkHit>,
    /// The link under the pointer, with its tooltip anchor (`None` when no
    /// link sits under it). Set on a hit change only: one lookup per
    /// motion, and the work (repaint, pane signal) happens only when the
    /// hit changed.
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
    /// The Lua bus inlet, handed by the shell only when the plugins dir
    /// stood at boot. `None`, the no-plugins norm, means the pane's engine
    /// events never reach the channel at all: engine events arrive
    /// constantly, and nobody drains a channel whose host never spawned.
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
    /// Whether a suggest-reveal timer sleeps in the task queue (the
    /// libcosmic `reveal_armed` shape): one at a time; the fire drives one
    /// update and re-syncs against then-current truth.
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
    /// The standing scrollbar drag: the press's y and the ratios it started
    /// from, the retired widget's `Dragging::Scrollbar` shape. `None`
    /// whenever no drag is armed; a press on the strip is the only armer.
    scrollbar_drag: Option<(f32, (f32, f32))>,
    /// Whether the pointer hovers the scrollbar strip (the thumb's
    /// widened draw), updated on every motion over the pane — the
    /// paint reads it beside the drag to pick the thumb's width.
    scrollbar_hovered: bool,
    /// Whether that hover sits on the thumb's own band rather than the
    /// track: the cursor's grab, and nothing else, reads it.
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

    /// What a context-menu open learns about the click: the word under the
    /// cell the pointer is on, the standing selection as Copy takes it, the
    /// pane's working directory, and the link under the cell when one
    /// stands there, the site the shell freezes into each plugin row's
    /// pick. `position` is the pointer's window point.
    pub(crate) fn menu_site(&self, position: gpui::Point<Pixels>) -> MenuSite {
        let (word, selection, cwd) = {
            let local = self.pane_local(position);
            let terminal = self.terminal.lock().expect("engine lock");
            let size = terminal.size();
            let (col, row) = selection::cell_in_grid(local.x.as_f32(), local.y.as_f32(), &size);
            // The rows lock the term themselves, so they are read first and
            // the selection in a block of its own: no term guard is ever
            // held across the other read's lock, which would hang the pane
            // on its first right-click.
            let word = word_at(&terminal.visible_rows(), col, row);
            let selection = {
                let term = terminal.term.lock();
                term.selection_to_string()
            };
            let cwd = terminal
                .working_directory()
                .map(|path| path.to_string_lossy().into_owned());
            (word, selection, cwd)
        };
        // The link takes the gesture's own door, which locks the
        // engine itself: the guard above is gone by here (link-open).
        let link = self.link_at(position);
        MenuSite {
            selection,
            word,
            cwd,
            link,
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
                // Change-gated onto the bus: title reports fire on every
                // prompt, and the tap speaks only when the latched title
                // actually moves, because a repeat of the standing report
                // forwards nothing.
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
                // OSC 52 load: a program asking for the clipboard. The
                // reply applies the engine's format closure to the loaded
                // text and lands in the asking PTY. An empty clipboard
                // still answers, formatted, never silence (the
                // clipboard-ownership spec's row).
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
                // OSC 1337 carries the image opcodes and SetUserVar down
                // one event, so the arm sorts them: a report forwards or
                // is refused with one line, and every other body stays
                // with the engine's image note.
                match user_var::parse(&params) {
                    user_var::Parsed::Var { name, value } => forward_to_lua(
                        self.lua_bus.as_ref(),
                        self.id,
                        "user-var-changed",
                        serde_json::json!({ "name": name, "value": value }),
                    ),
                    user_var::Parsed::Refused(reason) => {
                        println!("dropterm: user var refused - {reason}");
                    }
                    user_var::Parsed::NotAVar => {
                        self.terminal
                            .lock()
                            .expect("engine lock")
                            .note_inline_image(&params);
                    }
                }
            }
            TermEvent::ApcPayload(payload) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_apc_payload(&payload);
            }
            // The zone marks (shell-integration spec, SI-4): the
            // prompt-start mark stays an engine note; the
            // command-start mark below forwards beside its own note.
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
                // OSC 133;C onto the bus: the command-started report, the start
                // half of `child-exit`. The mark carries no command text.
                forward_to_lua(
                    self.lua_bus.as_ref(),
                    self.id,
                    "command-started",
                    serde_json::json!({}),
                );
            }
            TermEvent::PromptExit(code) => {
                self.terminal
                    .lock()
                    .expect("engine lock")
                    .note_prompt_exit(code);
                // OSC 133;D onto the bus: the command-finished report. The
                // fork's arm carries its code unconditionally
                // (`PromptExit(u32)`, verified against the carried fork at
                // plan).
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
        // The Tab claim's landing: the Root's traversal binding never
        // yields once matched, so the pane answers the keystrokes in its
        // own deeper "Terminal" context (depth precedence) and forwards
        // them into on_key as the keystrokes the platform would have
        // delivered, and every downstream rule then applies exactly as it
        // does for letters.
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
        // The grid is the pane's one child in both modes: the shell's line
        // is the input, and the overlays paint over its prompt row. The
        // menu chrome's toggles, folded once per frame for the paint.
        let menu_chrome = suggest::MenuChrome {
            descriptions: self.options.input_descriptions,
            badges: self.options.input_badges,
            icons: self.options.input_icons,
            argument_hint: self.options.input_argument_hint,
            compact_rows: self.options.input_compact_rows,
        };
        // The thumb's width for this frame: hovered or dragged expands it,
        // the rest draws the pill.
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
            // The held grab: the pointer may leave the thumb's band
            // mid-drag, and the hand stays closed.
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

/// The scrollbar strip's width in px: the pane's reserved right edge while
/// the setting stands. The grid renders narrower by it, so text never hides
/// under the thumb and the thumb's presses never fight the grid.
pub(crate) const SCROLLBAR_WIDTH: f32 = 8.0;

/// The scrollbar's pane-local geometry for one frame (the
/// terminal-scrollbar spec): the strip's claim over presses and the
/// thumb's band, resolved from the pane's own numbers and the
/// engine's ratios. The paint and the pointer handlers both call
/// [`Self::resolve`], so neither can drift from the other — the
/// retired widget carried its painted rect in a `Cell`; the shared
/// derivation makes the cell unnecessary. The two sides agree to a
/// resize's rounding hair at worst (the paint derives the strip from
/// the viewport's bounds, the handlers from the engine's requested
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

/// The thumb's color: the scheme's dim set (`BrightBlack`, the same color
/// the Kit token `scrollbar.thumb.background` maps in `theme_gen.rs`), full
/// alpha while hovered or dragged, 0.7 at rest (the retired widget's base).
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
    /// The directory the PTY execs in (`None` inherits this process's, and
    /// the session restore's validated cwd rides here). A WSL row answers
    /// `None`: its folder rides the line's `--cd`, never the PTY.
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
    /// The distribution's seed facts, when the spawn named WSL and the
    /// reads answered: the engine's history seed reads through them.
    pub spawn_wsl: Option<dropterm::core::wsl::WslTab>,
    pub appearance: PaneAppearance,
}

impl PaneRequest {
    /// Resolves a [`SpawnCommand`] against the config into the pane's boot
    /// shape: core's `spawn_parts` (the one resolution both frontends
    /// share) plus the appearance seams re-resolving the profile id (the
    /// libcosmic `spawn_terminal`'s own chain: the preset's overrides, else
    /// the global picks; the plain arm is literally [`boot_colors`], the
    /// gm-2 one-chain pin). The injection decision reads the same profile's
    /// `shell_integration` override, else the global. The folder rides the
    /// decision: a WSL row's `--cd` carries it on the line and the PTY gets
    /// none.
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
    // wakeup nor the path worker's landed-answer wakeup (the engine's
    // two suppression switches, core::terminal): the wakeup is a
    // foreign-thread wake the gpui test scheduler aborts on. cfg(test)
    // keeps the app's boot untouched, and the calls run before any
    // pane here spawns a worker.
    #[cfg(test)]
    {
        dropterm::core::terminal::suppress_generator_wakeups();
        dropterm::core::terminal::suppress_path_wakeups();
    }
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
        // The strip's bake rides the same block: the config's flag lands
        // before the first frame through the live arm, so a fresh tab opens
        // at the setting.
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
