// SPDX-License-Identifier: GPL-3.0-only

//! The pointer events: press, link hover, the scrollbar, the selection drag, the wheel.

use super::{
    ClickKind, Column, Context, Hover, LINK_MODIFIER, LinkHit, PaneSignal, Pixels, PointerButton,
    PointerEvent, PointerModifiers, PointerScrollDelta, ScrollbarGeometry, TermMode, TerminalPane,
    link_tooltip, modifier_held, mouse_reporter, point, px, selection,
};

impl TerminalPane {
    /// A pointer event's window-space position onto the pane's own
    /// coordinates (the conversion the cell arithmetic must run on):
    /// GPUI's mouse events carry window coordinates, and the pane
    /// sits below the bands: the painted origin is the frame's truth,
    /// captured fresh every frame by the paint.
    pub(super) fn pane_local(&self, position: gpui::Point<Pixels>) -> gpui::Point<Pixels> {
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
    pub(super) fn on_press(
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
    pub(super) fn on_motion(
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
    pub(super) fn track_hover(
        &mut self,
        window: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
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
    pub(super) fn on_pointer_exit(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn on_release(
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
    pub(super) fn on_release_outside(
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
    pub(super) fn on_wheel(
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
