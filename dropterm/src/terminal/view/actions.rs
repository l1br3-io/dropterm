// SPDX-License-Identifier: GPL-3.0-only

//! What reaches the pane from outside: the shell's option setters, the actions, pastes and keys.

use super::{
    Arc, Backdrop, Chord, Colors, Context, KeyInput, KeyModes, PaneSignal, TermAction,
    TerminalOptions, TerminalPane, clipboard, input, opacity_alpha, suggest,
};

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

    /// The live config pass: fresh options from a config echo re-apply
    /// through the engine's `set_config` (spawn truth stays the pane's own,
    /// because it is read once at construction and never rewritten), so a
    /// Behavior toggle or a delay edit applies at the next update with no
    /// respawn, the libcosmic config echo's own shape.
    pub(crate) fn apply_options(&mut self, options: TerminalOptions, cx: &mut Context<Self>) {
        // Spawn truth is fixed at pane construction (`Terminal::set_config`
        // ignores these fields); keep it on the pane's stored copy too so
        // `spawn_program()` stays accurate after a live config or
        // completions pass.
        let options = TerminalOptions {
            spawned_program: self.options.spawned_program.clone(),
            spawn_wsl: self.options.spawn_wsl.clone(),
            spawn_home: self.options.spawn_home.clone(),
            spawn_path: self.options.spawn_path.clone(),
            hostname: self.options.hostname.clone(),
            spawn_env_names: self.options.spawn_env_names.clone(),
            ..options
        };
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

    /// The overlay lane's routing, before the byte translation: in rich
    /// mode with the overlays live, a showing menu's keys, the ghost's
    /// accepts, and the ghost's dismiss (Escape, the owner's 2026-11-30
    /// ruling) are claimed here; every other press returns false and
    /// becomes the shell's bytes. The list's chord, plain Ctrl+Space (the
    /// owner's 2026-11-29 ruling), is claimed ahead of a showing menu's
    /// keys, so the closing press is consumed too; a declined open returns
    /// false like any other press. `native` and a stood-aside rich pane
    /// return false at once: no overlay claims a key there, whatever the
    /// engine's suggest state holds. True when the press is consumed.
    fn route_overlay_and_claim(
        &mut self,
        keystroke: &gpui::Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let (overlays_live, menu_open, equal_line) = {
            let engine = self.terminal.lock().expect("engine lock");
            // The two-stage Enter's pre-check, scraped only for a bare
            // Enter: the typed line already equals the selection, and the
            // routing then closes-and-processes so the Enter bytes run the
            // line.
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

    /// One press against the showing menu: the restored table's decision
    /// applied over the lane, meaning the navigation, the two-stage Enter,
    /// Tab's fill (letters typed, or the menu closed and the press yielded
    /// to the shell), and the close paths, with `KeepOpen`, `FillOrYield`
    /// on nothing to type, and `CloseThenProcess` falling through to the
    /// byte translation after their own side effects. True when the press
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
    pub(super) fn perform_action(&mut self, action: TermAction, cx: &mut Context<Self>) {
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
    pub(super) fn dispatch_shell_verb(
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
    pub(super) fn on_key(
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
