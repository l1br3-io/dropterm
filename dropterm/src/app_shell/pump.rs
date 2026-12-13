// SPDX-License-Identifier: GPL-3.0-only

//! the tick: the pump, the pane signals, the slide, the activation and
//! focus polls, the drains

use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::{Action, Pumped, STATUS_REFUSAL_FLASH, Shell};

use dropterm::core::config::Edge;
use dropterm::core::dbus_state::{Placement, SurfacePhase};
use dropterm::core::slide::{self, SLIDE_DURATION_MS};
use dropterm::core::surface_lifecycle::SurfaceState;
use dropterm::core::tabs::TabId;

use crate::cli;
use crate::terminal::view::{self, TerminalPane};

use gpui::{Animation, AnimationExt, Context, Entity, div, prelude::*, px};

/// The machine state as the served contract's phase vocabulary.
pub(super) fn phase_of(state: &SurfaceState) -> SurfacePhase {
    match state {
        SurfaceState::Hidden => SurfacePhase::Hidden,
        SurfaceState::Measuring(_) => SurfacePhase::Measuring,
        SurfaceState::Shown(_) => SurfacePhase::Shown,
        SurfaceState::Hiding(_) => SurfacePhase::Hiding,
    }
}

/// The activation transition's loss queueing: a LOST that follows a
/// GAINED on the watched window queues the focus-loss decision; the
/// seatless rest state (`None` — a fresh show's pre-grant inactive
/// frame) and every stay-put read queue nothing.
pub(super) fn activation_loss_queues(prev: Option<bool>, now: bool) -> bool {
    !now && prev == Some(true)
}

impl Shell {
    /// Publishes the machine's phase for the served-state mirror (the
    /// drainer reads it on its own tick and emits `PropertiesChanged`
    /// on the change).
    pub(super) fn publish_phase(&self) {
        let phase = phase_of(&self.machine.state);
        if let Ok(mut published) = self.phase.lock() {
            *published = phase;
        }
    }

    /// Hands the shell the cell the dbus mirror reads `Edge` and
    /// `HAlign` from, and publishes the placement the shell holds now.
    pub(super) fn serve_placement(&mut self, placement: &Arc<Mutex<Placement>>) {
        self.served_placement = Some(Arc::clone(placement));
        self.publish_placement();
    }

    /// Queues a verb for the tick's dispatch from a callback that has
    /// the shell but no `Context` for it.
    pub(super) fn queue_verb(&mut self, verb: cli::Action) {
        self.queued_verbs.push(verb);
    }

    /// The mouse dispatch's queued window actions (the drag edge),
    /// handed to pump's returned actions — the tick's App-level
    /// apply point, outside any input dispatch. Logged so a walk
    /// sees the deferral working.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn take_deferred_actions(&mut self) -> Vec<Action> {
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
    pub(super) fn slide_park_tick(&mut self, actions: &mut Vec<Action>) {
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
    pub(super) fn focus_loss_tick(&mut self, actions: &mut Vec<Action>) {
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

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn pump(&mut self, cx: &mut Context<Self>) -> Pumped {
        let slide_before = self.machine.slide.map(|playing| playing.epoch);
        self.tick_mem_watch(cx);
        self.tick_system_mode();
        self.tick_wsl_list(cx);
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
        // The summon key's fired events, drained
        // beside the verbs.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.hotkey_fire_tick(cx, &mut actions, &mut tab_verbs);
        // The tray's polled events: the
        // crate's two channels drain into the shell's own tray
        // channel here, one line beside the mac hotkey's, so their
        // actions ride `drain_tray_actions`'s one funnel below.
        #[cfg(target_os = "windows")]
        crate::tray::poll_windows();
        // The tray's activations, drained beside the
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
        // The Lua host's outbound stream: one
        // try_recv drain beside the tray/pane channels — the log
        // lines sink to println, the surface every other dropterm:
        // line already uses, and the segment replies land in the
        // shell's live state (status-segments spec, task SG2). Either
        // way the drain never blocks; try_recv on the tick is the
        // pty-test-gate pin: no waker ever crosses the host thread
        // into the foreground executor's pump.
        // The queued focus flips ride the same apply point,
        // forwarded before the drain so a handler's own print lands
        // in this tick's drain.
        self.forward_lua_focus_flips();
        // The dialog's focus escape: the dialog's own
        // render latched it, the pump closes — the seat and the
        // repair, never a render-time state change. The close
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
        // `TabCount`: one write per pump, the mirror's poller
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
    pub(super) fn ask_slide_frame(&self, slide_before: Option<u64>, cx: &mut Context<Self>) {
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
    pub(super) fn apply_pane_signal(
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
                // The click reaches the one door every open walks
                // (link-open Task 4): the plugins are asked and the
                // open settles once. The signal's tab is the pane's,
                // which is the active one for a click on screen; the
                // door reads the active tab itself.
                println!(
                    "dropterm: pane {id:?} open link {} at +{}ms",
                    hit.url,
                    self.boot.elapsed().as_millis()
                );
                self.open_link(dropterm::core::links::LinkVia::Click, hit, cx);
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
                // The paste verdict: the band's
                // flash channel narrates the refusal for its 3 s
                // window; the log warn already fired at the read.
                println!("dropterm: paste refused ({refusal:?}) -> the band's verdict chip");
                self.paste_refusal = Some((refusal, Instant::now() + STATUS_REFUSAL_FLASH));
            }
        }
    }

    /// The render poll's activation transition (event-hooks spec,
    /// EH2, rides it): the keyboard/focus-loss wiring the render
    /// always owned, plus one queued Lua flip per real transition —
    /// `focus-gained` with the newly active tab, `focus-lost` with
    /// the one that lost — captured here at the flip and forwarded
    /// on the tick ([`Self::forward_lua_focus_flips`]), never from
    /// render itself. A first-ever LOST is no flip of anything
    /// gained (the seatless rest state reads LOST every frame
    /// without ever having gained).
    pub(super) fn note_activation(&mut self, active: bool) {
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
            self.focus_lost = false;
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
    pub(super) fn forward_lua_focus_flips(&mut self) {
        for (gained, tab) in std::mem::take(&mut self.lua_focus_flips) {
            if let Some(bus) = self.lua_bus.as_ref() {
                bus.emit(
                    if gained { "focus-gained" } else { "focus-lost" },
                    serde_json::json!({ "tab": tab.0 }),
                );
            }
        }
    }

    /// The RAM watch's beat: every 10th tick of
    /// the 100 ms loop is the 1 Hz sample — the tick's own cadence
    /// divided, no new timer, no new thread.
    pub(super) fn tick_mem_watch(&mut self, cx: &mut Context<Self>) {
        self.tick_n = self.tick_n.saturating_add(1);
        if dropterm::core::mem::tick_samples(self.tick_n) {
            self.sample_memory(cx);
        }
    }

    /// The tick's system-mode check, beside
    /// [`Self::tick_mem_watch`]: a portal-read revision bump is an OS
    /// dark/light flip. The bump arms the fleet pass itself, never an
    /// identity gate: every plain pane follows the OS mode, while
    /// under a profile's tab the chrome does not move (its scheme is
    /// mode-independent), so a gate on the chrome would swallow the
    /// flip for every plain pane. The pass's own gate still keeps the
    /// chrome as applied when the active tab's theme did not move.
    /// The revision bumps only on a real flip, so an idle tick arms
    /// nothing.
    pub(super) fn tick_system_mode(&mut self) {
        let revision = dropterm::core::system_mode::revision();
        if revision != self.system_mode_revision {
            self.system_mode_revision = revision;
            self.pending_theme = true;
        }
    }

    pub(super) fn tick_wsl_list(&mut self, cx: &mut Context<Self>) {
        let revision = dropterm::core::wsl::list_revision();
        if revision != self.wsl_list_revision {
            self.wsl_list_revision = revision;
            if let Some(view) = self.settings_view.clone() {
                view.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// One RAM sample: the panes' tracked PTY child
    /// pids feed the children columns — one bounded status read per
    /// pane, a dead shell reads nothing — beside the own-process
    /// reading, landing as one row in the rotating log under XDG
    /// state.
    pub(super) fn sample_memory(&mut self, cx: &mut Context<Self>) {
        let children: Vec<u32> = self
            .panes
            .values()
            .filter_map(|pane| pane.read(cx).shell_pid())
            .collect();
        // The RAM figure stays dashed on Windows:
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
    pub(super) fn poll_tab_attention(&mut self, cx: &mut Context<Self>) {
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
                //, armed here at the poll the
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

    /// The Lua host's outbound drain: log lines
    /// print, every registry's sync lands in its own state, and a
    /// translated dirty request pulls the rail's re-ask. Never
    /// blocks — [`LuaHost::try_event`] on the tick, the
    /// pty-test-gate pin.
    /// Hand one pane the Lua bus inlet: the
    /// shell's side of the dir-gate — a no-plugins boot holds no
    /// inlet, so the pane never gets one and its engine events stay
    /// off the channel entirely.
    pub(super) fn arm_pane_lua_bus(&self, pane: &Entity<TerminalPane>, cx: &mut Context<Self>) {
        if let Some(bus) = self.lua_bus.clone() {
            pane.update(cx, |pane, _| pane.set_lua_bus(bus));
        }
    }

    /// The tick's drain: every event off the Lua host lands here, one
    /// arm per event.
    pub(super) fn drain_lua_host(&mut self, cx: &mut Context<Self>) {
        while self.drain_one_lua_host_event(cx) {}
    }

    /// Apply the next queued Lua host event, returning `false` when the
    /// channel is empty. Stepping one event at a time lets tests observe
    /// intermediate states before later events in the same channel undo
    /// them.
    #[expect(
        clippy::too_many_lines,
        reason = "the host's whole out-arm in one walk: every event's own arm, the pump's shape"
    )]
    pub(super) fn drain_one_lua_host_event(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(event) = self.lua_host.try_event() else {
            return false;
        };
        match event {
            dropterm::core::lua_host::HostEvent::Log(line) => println!("{line}"),
            dropterm::core::lua_host::HostEvent::SegmentsDirty => {
                // A script pulled its own refresh through the
                // reserved emit: the pull is the one cadence's
                // second trigger, and the rail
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
                //. An empty list closes the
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
                // The caller's whole sheet, replacing: the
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
                // with the old one — the shell drops all
                // runtime sheets, manifest sheets standing.
                let dropped = self.style_engine.borrow_mut().clear_runtime_sheets();
                if dropped > 0 {
                    println!("dropterm: plugins: {dropped} runtime style rules dropped at reload");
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
                            && let Some(tab) = self.tabs.records().iter().find(|tab| tab.id == id)
                        {
                            println!("dropterm: tab {id:?} script title -> {}", tab.title);
                        }
                    }
                    cx.notify();
                }
            }
            dropterm::core::lua_host::HostEvent::LinkAnswer {
                token,
                answer,
                stale,
            } => {
                // The link-open ask's reply (link-open Task 4). A
                // stale answer drops whole at the drain, like every
                // ask's: the open's own timer is what settles it,
                // with the floor. A live one settles the open
                // under its token; an answer late for an open that
                // already settled, or a second one, changes
                // nothing.
                if !stale {
                    self.settle_link(token, Some(answer), cx);
                }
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
                        // The opener's text can carry the address back.
                        let (url, err) = (
                            dropterm::core::links::printable(&url),
                            dropterm::core::links::printable(&err),
                        );
                        println!("dropterm: plugins: open_url refused '{url}': {err}");
                    }
                }
            }
            // The hide request rides the funnel the user's own
            // hide takes: one signal on the wire, decided at the
            // tick's window point.
            dropterm::core::lua_host::HostEvent::Hide => self.request_hide(),
            // The run request: the palette row by id, on the
            // dispatch's own ctx tab, through `run_palette_row`'s
            // one road.
            dropterm::core::lua_host::HostEvent::RunRow { tab, name, args } => {
                self.run_palette_row(TabId(tab), &name, &args, cx);
            }
        }
        true
    }

    /// The slide offset's window-space sign — the draw site's half of
    /// the slide model's edge-space rule: the content exits through
    /// the surface's *anchored* screen edge. A top drawer drops down
    /// in from the top and retracts up into it; a bottom one rises up
    /// in from the bottom and sinks back into it. The bounce walk's
    /// root cause: these arms were crossed — each drawer played the
    /// mirror motion of its edge, rising in and sinking out through
    /// the free edge, which read as bouncing on the mid-screen line.
    pub(super) fn slide_top_offset(edge: Edge, offset_px: f32) -> f32 {
        match edge {
            Edge::Top => -offset_px,
            Edge::Bottom => offset_px,
        }
    }

    /// The slide over whatever the column became (settings-popup spec,
    /// R7): applied after the popup layer, so the translation carries
    /// the terminal and its popup as one, the same slide moving both.
    pub(super) fn slide(&self, element: impl IntoElement) -> gpui::AnyElement {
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
