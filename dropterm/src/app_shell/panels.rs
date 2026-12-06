// SPDX-License-Identifier: GPL-3.0-only

//! the panels: rail fields, views, the summon and float verbs, the
//! images panel, the panel paint

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::{
    App, Context, Entity, LeavePanelField, PanelFieldBackTab, PanelFieldTab, Shell, SurfaceState,
    TabId, Window,
};

use dropterm::core::lua_host::PanelSeat;

use super::rail::{REVEAL_FLASH, SectionPaint};
use crate::panels::{
    FieldKey, FieldPlan, LaidItem, LaidRow, OutputSection, PanelBounds, PanelContainer,
    PanelMember, PanelSectionVm, PanelSize, RailOrder, RailSectionRef, Summon, floating_members,
    resolve_summon,
};
use crate::terminal::view;

use gpui::Focusable as _;
use gpui::prelude::*;

use gpui_component::input::{Input, InputEvent, InputState};

/// One rail field's Kit input for the current window (panel-controls
/// spec): its state and the subscription that keeps the field ledger's
/// text current and carries each change and each Enter to the host.
/// The subscription is held, never read: it dies with the input.
pub(super) struct PanelInput {
    pub(super) state: Entity<InputState>,
    _events: gpui::Subscription,
}

/// What a parked summon waits to perform once the views report that
/// follows its wake lands (panel-float decision 7, panel-verbs default
/// 4): the Panel's declared act as the row summons it, or a float
/// whatever the declared act, as `dropterm.panels.float` asks. Each
/// carries the call's suggestion, for the float it may perform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Parked {
    Declared(Option<dropterm::core::lua_host::PanelSuggestion>),
    Float(Option<dropterm::core::lua_host::PanelSuggestion>),
}

/// What one paint of the rail's sections has in hand (panel-float
/// spec): the standing palette, the theme, and the two style nodes
/// every section shares, resolved once per paint.
/// A reveal's ring (panel-float default 5): a box shadow of one
/// pixel's spread and no blur in the theme's primary, with no border
/// and no child, so no section's size moves. gpui-pre 0.3.12 has no
/// outline style beyond the red debugging one.
pub(super) fn reveal_ring(theme: &gpui_component::Theme) -> gpui::BoxShadow {
    gpui::BoxShadow {
        color: theme.primary,
        offset: gpui::Point::default(),
        blur_radius: gpui::px(0.),
        spread_radius: gpui::px(1.),
        inset: false,
    }
}

impl Shell {
    /// The rail row's press (panel-slot PS3): the registry is the
    /// truth about who answers — a registered view's press routes
    /// its slot-event, a reloaded-away view's press costs one line
    /// and nothing else.
    pub(super) fn panel_row_pressed(&self, view_id: &str, row_id: &str) {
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
    pub(super) fn panel_ask_tick(&mut self) {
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
    pub(super) fn mount_panel_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    pub(super) fn view_paints(&self, view: &str) -> bool {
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
    pub(super) fn move_panel_field_focus(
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
    pub(super) fn release_field_keyboard(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_pane() {
            Some(pane) => pane.read(cx).focus_handle().focus(window, cx),
            None => window.blur(cx),
        }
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
    pub(super) fn write_panels_state(&self) {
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
    pub(super) fn open_images_panel(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn close_images_panel(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn system_open_landed(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn paste_landed(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn note_pasted_image(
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
    pub(super) fn images_verb(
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

    /// The rail's titled sections' truth (panel-slot): the registry
    /// report lands here; the drain-side close rides it the dialog's
    /// way — a reload cleared the interpreter's seats.
    pub(super) fn note_panel_views(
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

    /// One rail view's section (panel-float spec): the `rail_column`
    /// painter as a `Shell` method, so a floating Panel builds the
    /// same section. `shared` carries what the rail's paint had in
    /// hand: the engine, the standing palette, the color resolve, the
    /// theme, and the shell entity.
    #[expect(
        clippy::too_many_lines,
        reason = "one view's whole section: its node's resolve, the rows, the fields, the chips, each with its own painter"
    )]
    pub(super) fn paint_panel_view(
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
    pub(super) fn paint_output_section(
        shared: &SectionPaint<'_>,
        section: OutputSection<'_>,
    ) -> gpui::Div {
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
    pub(super) fn pop_out(&mut self, id: &str, cx: &mut Context<Self>) {
        self.floating.float(id);
        cx.notify();
    }

    /// Float the Panel `id` with a plugin's suggestion for its first
    /// open (panel-verbs decision 8): a Panel that does not float
    /// takes the suggestion first, and an applied one goes to the
    /// state file through the one write path; a floating Panel skips
    /// it and comes to the front, as [`Self::pop_out`] brings it. A
    /// window the user is looking at never moves under a call.
    pub(super) fn pop_out_at(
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
    pub(super) fn dock_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.floating.dock(id);
        cx.notify();
    }

    /// The drop-down's size the floating windows are placed, dragged,
    /// and resized against: what `Shell::render` stamps before its
    /// tail composes, with the images panel's standing fallback.
    pub(super) fn float_window(&self) -> PanelSize {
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
    pub(super) fn float_verb_fired(
        &mut self,
        verb: crate::panel_float::FloatVerb,
        cx: &mut Context<Self>,
    ) {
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
    pub(super) fn float_release(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn float_raise(&mut self, pointer: (f32, f32), cx: &mut Context<Self>) {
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
    pub(super) fn float_verb(shell: &Entity<Shell>) -> crate::panel_float::FloatVerbFn {
        let shell = shell.clone();
        Rc::new(move |verb, _window, cx| {
            shell.update(cx, |shell, cx| shell.float_verb_fired(verb, cx));
        })
    }

    /// Summon the Panel `id`, from its row or from its chord
    /// (panel-float): [`resolve_summon`] decides before anything
    /// moves, and nothing is written to the user's config. A Panel
    /// that does not stand costs one line and moves nothing; the
    /// answer is that line.
    pub(super) fn summon_panel(&mut self, id: &str, cx: &mut Context<Self>) -> Option<String> {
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
    pub(super) fn wake_declarers(
        &mut self,
        id: &str,
        declared_memberless: bool,
        parked: Parked,
    ) -> bool {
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
    pub(super) fn apply_panel_verb(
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
    pub(super) fn raise_panel(&mut self, id: &str, cx: &mut Context<Self>) {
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
    pub(super) fn summon_decision(&self, panel: &crate::panels::PanelRow) -> Summon {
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
    pub(super) fn perform_summon(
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
    pub(super) fn reveal_panel(&mut self, id: &str, cx: &mut Context<Self>) {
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
    pub(super) fn refresh_reveal_flash(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn rail_paintable<'a>(
        &'a self,
        order: &'a RailOrder<'a>,
    ) -> Vec<RailSectionRef<'a>> {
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
    pub(super) fn reveal_scroll_index(&self, panel: &str) -> Option<(PanelSeat, usize)> {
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
    pub(super) fn flash_addresses(&self) -> Vec<String> {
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
    pub(super) fn section_flashes(&self, view: &str) -> bool {
        self.flash_addresses().iter().any(|address| address == view)
    }

    /// Derive the standing Panels (decision 1) and drop every floating
    /// Panel whose Panel left (ruling 9). Answers whether one left,
    /// since its window goes with it.
    pub(super) fn derive_panels(&mut self) -> bool {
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
    pub(super) fn floating_overlay(
        &mut self,
        band: impl IntoElement,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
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

    /// The pasted-images panel's overlay mount (py-6): the live band
    /// beneath the module's own composition — the rows over the
    /// active tab's ledger with the armed cluster per row, the verb
    /// routed through the shell handler — at the drawer's width rule.
    pub(super) fn images_overlay(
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
