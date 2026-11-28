// SPDX-License-Identifier: GPL-3.0-only

//! The one-time ask about the GNOME Shell extension: its window and
//! its view (gnome-extension F9).
//!
//! The window is the About window's shape, a small plain toplevel with
//! the app id set, holding one question and two buttons. The view
//! reports the answer and does nothing else: the shell writes the key,
//! and the shell makes the call that switches the extension on. The
//! decision to open it at all is `core::shell_extension`'s, consulted
//! once at cold boot by the shell.

use gpui::prelude::*;
use gpui::{
    App, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, WindowBounds,
    WindowKind, WindowOptions, point, px, size,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Sizable, h_flex, v_flex};

use dropterm::core::APP_ID;

use crate::app_shell::Shell;

/// What the person answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Switch the extension on, and retire the question.
    TurnOn,
    /// Leave the extension off, and retire the question.
    NotNow,
}

/// The ask's view: one question and two buttons. It reports the answer
/// to whoever opened it and does nothing else.
pub(crate) struct AskView {
    report: Report,
}

/// What the view does with an answer: hand it to whoever opened the
/// ask.
type Report = Box<dyn Fn(Answer, &mut App)>;

impl AskView {
    fn new(report: impl Fn(Answer, &mut App) + 'static) -> Self {
        Self {
            report: Box::new(report),
        }
    }

    /// Reports one answer and closes the ask. That is all the view
    /// does: the shell writes the key and makes the call.
    fn answer(&self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        (self.report)(answer, cx);
        window.remove_window();
    }
}

impl Render for AskView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let not_now = cx.listener(|view, _, window, cx| view.answer(Answer::NotNow, window, cx));
        let turn_on = cx.listener(|view, _, window, cx| view.answer(Answer::TurnOn, window, cx));
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .p_4()
            .gap_3()
            .child(
                gpui::div()
                    .text_xl()
                    .child("Turn on the DropTerm extension?"),
            )
            .child(gpui::div().text_color(cx.theme().muted_foreground).child(
                "DropTerm found its GNOME Shell extension, and it is switched off. With it on, \
                     the terminal drops from the top or bottom edge of the screen instead of \
                     opening wherever the desktop puts it. This is asked once.",
            ))
            .child(
                // Each button sits in a div that names it for the test
                // platform's `debug_bounds`: the Kit's `Button` puts no
                // selector of its own on the frame.
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        gpui::div()
                            .debug_selector(|| "extension-ask-not-now".to_string())
                            .child(
                                Button::new("extension-ask-not-now")
                                    .label("Not now")
                                    .small()
                                    .secondary()
                                    .on_click(not_now),
                            ),
                    )
                    .child(
                        gpui::div()
                            .debug_selector(|| "extension-ask-turn-on".to_string())
                            .child(
                                Button::new("extension-ask-turn-on")
                                    .label("Turn on")
                                    .small()
                                    .primary()
                                    .on_click(turn_on),
                            ),
                    ),
            )
    }
}

/// Opens the ask over the running shell (gnome-extension F9). The
/// window is the About window's shape: a small plain toplevel
/// ([`gpui::WindowKind::Normal`]) with the app id set, which under the
/// dev identity is the `.Dev` one, like every other window. A failed
/// open logs and returns `None`: the ask is never fatal, and closing
/// it can never quit the daemon (`QuitMode::Explicit` holds).
pub(crate) fn open(
    cx: &mut App,
    shell: Entity<Shell>,
) -> Option<(gpui::WindowHandle<AskView>, Entity<AskView>)> {
    open_with(cx, move |answer, cx| {
        shell.update(cx, |shell, _| shell.answered_shell_extension_ask(answer));
    })
}

/// [`open`] over any report of the answer, so a test can watch what
/// the view reports without a shell.
fn open_with(
    cx: &mut App,
    report: impl Fn(Answer, &mut App) + 'static,
) -> Option<(gpui::WindowHandle<AskView>, Entity<AskView>)> {
    let options = WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(gpui::Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(440.), px(320.)),
        })),
        app_id: Some(APP_ID.to_string()),
        kind: WindowKind::Normal,
        ..Default::default()
    };
    let view = cx.new(|_| AskView::new(report));
    match cx.open_window(options, |_, _| view.clone()) {
        Ok(window) => Some((window, view)),
        Err(err) => {
            eprintln!("dropterm: shell extension ask open failed: {err:?}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Opens the ask over a log of the answers it reports.
    fn open_logged(
        cx: &mut gpui::TestAppContext,
        answers: &Arc<Mutex<Vec<Answer>>>,
    ) -> gpui::WindowHandle<AskView> {
        let logged = Arc::clone(answers);
        cx.update(|cx| {
            open_with(cx, move |answer, _cx| {
                logged.lock().expect("answers lock").push(answer);
            })
        })
        .expect("the ask opens headless")
        .0
    }

    fn logged(answers: &Arc<Mutex<Vec<Answer>>>) -> Vec<Answer> {
        answers.lock().expect("answers lock").clone()
    }

    /// A context for the ask's own window, after its first frame:
    /// `debug_bounds` and `simulate_click` read and act on the window
    /// of the context they are called on.
    fn ask_window(
        window: gpui::WindowHandle<AskView>,
        cx: &mut gpui::TestAppContext,
    ) -> gpui::VisualTestContext {
        cx.run_until_parked();
        gpui::VisualTestContext::from_window(window.into(), cx)
    }

    #[gpui::test]
    fn the_ask_carries_two_buttons(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let window = open_logged(cx, &Arc::new(Mutex::new(Vec::new())));
        let mut ask = ask_window(window, cx);

        for button in ["extension-ask-not-now", "extension-ask-turn-on"] {
            assert!(
                ask.debug_bounds(button).is_some(),
                "{button} rendered no button"
            );
        }
    }

    #[gpui::test]
    fn not_now_reports_not_now_and_closes_the_ask(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let answers = Arc::new(Mutex::new(Vec::new()));
        let window = open_logged(cx, &answers);
        let mut ask = ask_window(window, cx);
        let button = ask
            .debug_bounds("extension-ask-not-now")
            .expect("the Not now button rendered");

        ask.simulate_click(button.center(), gpui::Modifiers::default());
        cx.run_until_parked();

        assert_eq!(logged(&answers), vec![Answer::NotNow]);
        assert!(
            cx.update(|cx| window.update(cx, |_, _, _| ()).is_err()),
            "the ask closed"
        );
    }

    #[gpui::test]
    fn turn_on_reports_turn_on_and_closes_the_ask(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let answers = Arc::new(Mutex::new(Vec::new()));
        let window = open_logged(cx, &answers);
        let mut ask = ask_window(window, cx);
        let button = ask
            .debug_bounds("extension-ask-turn-on")
            .expect("the Turn on button rendered");

        ask.simulate_click(button.center(), gpui::Modifiers::default());
        cx.run_until_parked();

        assert_eq!(logged(&answers), vec![Answer::TurnOn]);
        assert!(
            cx.update(|cx| window.update(cx, |_, _, _| ()).is_err()),
            "the ask closed"
        );
    }

    #[gpui::test]
    fn the_compositors_close_gesture_reports_nothing(cx: &mut gpui::TestAppContext) {
        // The test platform's `simulate_close` runs a window's
        // should-close hook and nothing else: `false` means the view
        // arms none, so nothing in it answers the close, and the
        // compositor's own close simply removes the window.
        cx.update(gpui_component::init);
        let answers = Arc::new(Mutex::new(Vec::new()));
        let window = open_logged(cx, &answers);
        let mut ask = ask_window(window, cx);

        let hooked = ask.simulate_close();

        assert!(!hooked, "the view arms no close hook");
        assert_eq!(logged(&answers), vec![], "no answer is reported");
    }
}
