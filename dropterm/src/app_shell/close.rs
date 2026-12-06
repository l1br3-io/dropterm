// SPDX-License-Identifier: GPL-3.0-only

//! the gated close: the close paths and the close confirmation

use std::collections::HashMap;

use super::{
    App, CloseConfirmNextVerb, CloseConfirmPressVerb, CloseConfirmPrevVerb, Context,
    DismissCloseConfirm, Shell, TabId, Window, resolve_theme,
};
use dropterm::core::spawn;

use crate::tab_bar;
use crate::terminal::view;

use gpui::div;
use gpui::prelude::*;

use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
/// The modal callback shape: the dismissal paths hand the shell both
/// halves the strip's callbacks get.
pub(super) type ModalFn = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// The confirm modal's verb count — the row's shape and the keyboard
/// cycle's bound move together (0 cancel, 1 proceed).
pub(super) const CLOSE_CONFIRM_VERBS: usize = 2;

/// One close-confirm verb — the Kit's Button so hover and pressed
/// feedback come from the component instead of a hand-rolled div
/// (the press-reaction ruling the images panel's and the drawer's
/// own verb helpers already carry: bare divs give the hand nothing).
/// Cancel rides the quiet secondary style; the destructive Close Tab
/// the danger one.
pub(super) fn confirm_verb(
    id: &'static str,
    label: &'static str,
    danger: bool,
    on_press: ModalFn,
) -> Button {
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
pub(super) fn armed_verb(verb: Button, armed: bool, fg: gpui::Hsla) -> gpui::AnyElement {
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
pub(super) fn close_confirm_layer(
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

impl Shell {
    /// The hide button's door (close-button spec, R1, 2026-11-30): one
    /// press puts the terminal away through the pane-signal funnel
    /// `Ctrl+Shift+Q` itself rides, decided at the tick's window point.
    /// Never `queue_verb`: every verb passes the toggle debounce first,
    /// which can drop a hide queued right after a show. The shell keeps
    /// running; a tab, its scrollback, and its running program are
    /// intact on the next show.
    pub(super) fn request_hide(&mut self) {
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
    pub(super) fn request_close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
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
    pub(super) fn close_now(&mut self, id: TabId, cx: &mut Context<Self>) {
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
    pub(super) fn prune_orphaned_thumbs<V>(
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
    pub(super) fn cancel_pending_close(&mut self) {
        if let Some(id) = self.pending_close.take() {
            self.close_confirm_focused = None;
            println!(
                "dropterm: close {id:?} canceled (modal dismissed) at +{}ms",
                self.boot.elapsed().as_millis()
            );
        }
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
    pub(super) fn close_confirm_modal(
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
