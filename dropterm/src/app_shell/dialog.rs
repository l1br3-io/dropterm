// SPDX-License-Identifier: GPL-3.0-only

//! the dialog slot: the mounts, the modal-focus repairs, the closes

use super::{App, Context, Shell, Window, resolve_theme};

use gpui::div;
use gpui::prelude::*;
impl Shell {
    /// The slot-event's one emit (dialog-slot): the shell routes the
    /// dialog's press and dismissal over the bus — the SL3-proven
    /// path, the payload the contract's own type serializes.
    pub(super) fn emit_slot_event(&self, event: &dropterm::core::slots::SlotEvent) {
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
    pub(super) fn mount_pending_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn mount_dialog(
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
    pub(super) fn repair_modal_focus(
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
    pub(super) fn repair_modal_focus_many(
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

    pub(super) fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if self.close_dialog_quiet() {
            cx.notify();
        }
    }

    pub(super) fn close_dialog_quiet(&mut self) -> bool {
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

    pub(super) fn dialog_overlay(&self, band: impl IntoElement) -> gpui::AnyElement {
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
}
