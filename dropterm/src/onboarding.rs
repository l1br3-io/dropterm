// SPDX-License-Identifier: GPL-3.0-only

//! The setup wizard (onboarding-wizard spec): one window asks each
//! setup question once, a page at a time, under a step indicator and
//! a footer, with a final page behind Finish. The summon key's page
//! is its first; its two changes over the one-step flow it replaces —
//! **I've set the key** on every desktop (R7) and the chord's
//! confirmation inline, no landing of its own (R8). The old retire
//! box is gone (R4): an answer settles a page for good and closing
//! the window answers nothing (R5).
//!
//! The view owns a [`Session`] and reports every press to its owner
//! ([`Request`], PW2) — it holds no shell and no flow logic; the
//! model decides and the owner acts. The summon page's two answers —
//! **I've set the key** and the inline chord — settle it for good,
//! and closing the window answers nothing (R5). The kept summon-page
//! halves are unchanged in behavior: the walk, the deep link, Check
//! again's re-read, the not-found line, the configure-for-me seat,
//! the capture, the inline errors.
//!
//! A sibling of `tray.rs`, which owns the About window the same way:
//! the flow is one nameable thing whose contents change together and
//! need nothing from the drawer but its `SummonSnapshot`.

#[cfg(target_os = "linux")]
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement, Render, Styled, TitlebarOptions,
    Window, WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::stepper::{Stepper, StepperItem};
use gpui_component::{Sizable, h_flex, v_flex};

use dropterm::core::APP_ID;
// The summon key's road is a Linux-session shape (windows-build, W8):
// `core::global_shortcut` is Linux's, so everything in this file over
// it is too, today's code under the attribute. Windows keeps every
// other page; the summon page is `windows-hotkey`'s (P47).
#[cfg(target_os = "linux")]
use dropterm::core::global_shortcut as gs;
use dropterm::core::onboarding::{Answer, Facts, Page, PageState, Session};
use dropterm::core::settings::PlannedWrite;

use crate::app_shell::Shell;
#[cfg(target_os = "linux")]
use crate::app_shell::load_summon_snapshot;
#[cfg(target_os = "linux")]
use crate::settings::SummonSnapshot;

pub(crate) use dropterm::core::onboarding::Origin;

/// What the wizard asks its owner for; the view reports and does
/// nothing else (PW2): a settings write through the one write path, or
/// the Global row's snapshot to adopt.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Request {
    /// A settings write the press owes (PW1).
    Write(PlannedWrite),
    /// The Global row's snapshot to adopt — a found chord's re-read or
    /// the seat's commit, refreshing the Global row exactly as the
    /// old shell-held shape did (R8).
    // Linux's (windows-build, W8), with the snapshot it carries.
    #[cfg(target_os = "linux")]
    Summon(SummonSnapshot),
    /// The extension page's **Turn on**: switch the Shell extension on,
    /// by uuid, through the shell's seam (onboarding-extension R4).
    SwitchExtensionOn,
}

/// What the view does with a request: hand it to whoever opened the
/// wizard.
type Report = Box<dyn Fn(Request, &mut App)>;

/// Everything a session needs, read before the window opens: the
/// shell gathers it at App level (the boot consult's rule), and a
/// test builds it by hand.
pub(crate) struct WizardInput {
    /// Where the session was opened from.
    pub(crate) origin: Origin,
    /// The facts the model decides over.
    pub(crate) facts: Facts,
    /// The Global row's snapshot: the environment, the walk, the seat.
    ///
    /// The three summon inputs are Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    pub(crate) snapshot: SummonSnapshot,
    /// The session's custom-shortcuts store: the `setup_options`
    /// input.
    #[cfg(target_os = "linux")]
    pub(crate) store: gs::ReadCustom,
    /// Check again's re-read (the Global row's live read). Injected so
    /// a test never touches the machine's shortcut store.
    #[cfg(target_os = "linux")]
    pub(crate) reread: Rc<dyn Fn() -> SummonSnapshot>,
    /// The family the terminal renders with (PA2,
    /// onboarding-autocomplete): the example line borrows it, so the
    /// sketch reads as it will at a prompt.
    pub(crate) font: String,
}

/// The wizard window's view: the session's state plus the summon
/// page's kept halves. The flow's logic lives in the session, the
/// shell's actions live behind the report.
// The bools are the summon page's, Linux's (windows-build, W8): the
// expectation rides with them.
#[cfg_attr(
    target_os = "linux",
    expect(
        clippy::struct_excessive_bools,
        reason = "view state: each bool is its own render concern (the session family, the writer's seat, the not-found line)"
    )
)]
pub(crate) struct WizardView {
    session: Session,
    report: Report,
    // The seven summon fields (windows-build, W8).
    #[cfg(target_os = "linux")]
    reread: Rc<dyn Fn() -> SummonSnapshot>,
    #[cfg(target_os = "linux")]
    walk: &'static [&'static str],
    #[cfg(target_os = "linux")]
    cosmic: bool,
    /// The session's answer from `setup_options`: the configure-for-me
    /// seat renders only while this is true (the writer's COSMIC arm
    /// over a writable store).
    #[cfg(target_os = "linux")]
    configure_for_me: bool,
    /// A "Check again" that found nothing leaves the line standing
    /// under the walk.
    #[cfg(target_os = "linux")]
    not_found: bool,
    /// The configure-for-me capture's armed flag: the next key press
    /// takes the verdict path (Escape cancels; a bare modifier keeps
    /// the capture armed, the keyboard page's own behavior).
    #[cfg(target_os = "linux")]
    capture_armed: bool,
    /// The seat's inline error — a conflict naming its holder, an
    /// unsupported key, or a refused write. Cleared on the next
    /// attempt.
    #[cfg(target_os = "linux")]
    seat_error: Option<String>,
    /// The window's keyboard anchor: the capture reads keys through
    /// the root's `on_key_down`, which needs a focused node.
    focus: gpui::FocusHandle,
    /// The family the terminal renders with (PA2): the example line
    /// borrows it.
    example_font: String,
}

impl WizardView {
    fn new(
        input: WizardInput,
        report: impl Fn(Request, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(target_os = "linux")]
        let options = gs::setup_options(input.snapshot.environment, &input.store);
        Self {
            session: Session::new(input.origin, &input.facts),
            report: Box::new(report),
            #[cfg(target_os = "linux")]
            reread: input.reread,
            #[cfg(target_os = "linux")]
            walk: gs::summon_walk(input.snapshot.environment),
            #[cfg(target_os = "linux")]
            cosmic: input.snapshot.environment == gs::Environment::Cosmic,
            #[cfg(target_os = "linux")]
            configure_for_me: options.configure_for_me,
            #[cfg(target_os = "linux")]
            not_found: false,
            #[cfg(target_os = "linux")]
            capture_armed: false,
            #[cfg(target_os = "linux")]
            seat_error: None,
            focus: cx.focus_handle(),
            example_font: input.font,
        }
    }

    /// Every advance and every confirm disarms the capture and clears
    /// the seat's error: the next page starts clean.
    #[cfg(target_os = "linux")]
    fn disarm(&mut self) {
        self.capture_armed = false;
        self.seat_error = None;
    }

    // Windows has no capture to disarm and no seat error to clear
    // (windows-build, W8): nothing arms there.
    #[cfg(not(target_os = "linux"))]
    #[expect(
        clippy::unused_self,
        reason = "Windows no-op twin of the Linux method that clears summon capture state"
    )]
    fn disarm(&mut self) {}

    /// "I've set the key" (R7): the user's word that the key is bound.
    /// Its press settles the page and advances, reading nothing; in
    /// replay over a settled page it answers no write (PW1). Wrapped
    /// for the test platform's selector.
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn render_set_key(cx: &mut Context<Self>) -> gpui::Div {
        let set_key = cx.listener(
            move |view: &mut Self,
                  _: &gpui::ClickEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                view.set_key_by_word(window, cx);
            },
        );
        wrapped(
            "onboarding-set-key",
            Button::new("onboarding-set-key")
                .label("I've set the key")
                .small()
                .secondary()
                .on_click(set_key),
        )
    }

    /// "I've set the key" (R7): the user's word settles the page —
    /// nothing is read or verified — and the session advances. In
    /// replay over a settled page the same press answers no write
    /// (PW1): seen once means asked once, whatever origin. In the
    /// summon-only origin no page follows, so the window closes
    /// (PW5).
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn set_key_by_word(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.disarm();
        if let Some(write) = self.session.complete(Answer::SummonSetByHand) {
            (self.report)(Request::Write(write), cx);
        }
        if self.session.ended() {
            window.remove_window();
        }
        cx.notify();
    }

    /// The footer's forward press: one session step, its write
    /// reported, the capture disarmed; the summon-only origin's end
    /// closes the window (PW5).
    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.disarm();
        if let Some(write) = self.session.forward() {
            (self.report)(Request::Write(write), cx);
        }
        if self.session.ended() {
            window.remove_window();
        }
        cx.notify();
    }

    /// **Turn on** (onboarding-extension R4, assumption 5): the page
    /// settles with its flag's write, the switch-on is reported to the
    /// owner — whose seam calls the Shell off the UI thread — and the
    /// session advances. The press never waits on the Shell and shows
    /// no outcome line. Over a settled page the same press calls the
    /// seam and writes no flag (PW1).
    fn turn_on(&mut self, cx: &mut Context<Self>) {
        self.disarm();
        if let Some(write) = self.session.complete(Answer::ExtensionTurnOn) {
            (self.report)(Request::Write(write), cx);
        }
        (self.report)(Request::SwitchExtensionOn, cx);
        cx.notify();
    }

    /// **Turn on suggestions** (onboarding-autocomplete R4): the
    /// page's own write — the global mode — is reported first, then
    /// the flag the answer settles, and the session advances. The
    /// echo applies the mode live, exactly as the Settings page's
    /// dropdown does. Skip is the footer's forward button (R7): it
    /// settles the question alone.
    fn turn_on_suggestions(&mut self, cx: &mut Context<Self>) {
        self.disarm();
        (self.report)(
            Request::Write(PlannedWrite::InputMode(
                dropterm::core::config::InputMode::Rich,
            )),
            cx,
        );
        if let Some(write) = self.session.complete(Answer::SuggestionsOn) {
            (self.report)(Request::Write(write), cx);
        }
        cx.notify();
    }

    /// The GNOME Shell extension's page (onboarding-extension, the
    /// approved copy): the found-and-off sentence, the ask-once and
    /// experimental lines, and **Turn on**, the page's one press.
    /// Skip is the footer's forward button, as on every page.
    fn render_extension(cx: &mut Context<Self>) -> AnyElement {
        let turn_on = cx.listener(
            |view: &mut Self,
             _: &gpui::ClickEvent,
             _window: &mut Window,
             cx: &mut Context<Self>| {
                view.turn_on(cx);
            },
        );
        v_flex()
            .gap_2()
            .child(
                gpui::div()
                    .text_xl()
                    .child("Turn on the DropTerm extension?"),
            )
            .child(gpui::div().text_color(cx.theme().muted_foreground).child(
                "DropTerm found its GNOME Shell extension, and it is switched off. \
                         With it on, the terminal drops from the top or bottom edge of the \
                         screen instead of opening wherever the desktop puts it. This is \
                         asked once. The extension is experimental.",
            ))
            .child(wrapped(
                "onboarding-extension-turn-on",
                Button::new("onboarding-extension-turn-on")
                    .label("Turn on")
                    .small()
                    .primary()
                    .on_click(turn_on),
            ))
            .into_any_element()
    }

    /// The suggestions page's question (onboarding-autocomplete, the
    /// approved copy): what the mode does in the user's terms, which
    /// two keys gain a meaning, where to change it later — and one
    /// static example line in the terminal's family (PA2), a typed
    /// word and its dim remainder. **Turn on suggestions** is the
    /// page's one completing press. Skip is the footer's forward
    /// button, as on every page.
    fn render_suggestions(&self, cx: &mut Context<Self>) -> AnyElement {
        let turn_on = cx.listener(
            |view: &mut Self,
             _: &gpui::ClickEvent,
             _window: &mut Window,
             cx: &mut Context<Self>| {
                view.turn_on_suggestions(cx);
            },
        );
        let font = self.example_font.clone();
        v_flex()
            .gap_2()
            .child(
                gpui::div()
                    .text_xl()
                    .child("Turn on suggestions as you type?"),
            )
            .child(gpui::div().child(
                "DropTerm can finish your command line as you type. The rest of a \
                 command you ran before shows as dim text after the cursor, and a menu \
                 lists what matches what you have typed. Your shell keeps its own line \
                 and its keys. Two keys gain a meaning at a prompt: Right accepts the \
                 dim text, and Tab opens the menu when something matches. Change this \
                 any time in Settings, on the Auto complete page.",
            ))
            .child(
                gpui::div()
                    .debug_selector(|| "onboarding-example".to_string())
                    .font_family(font)
                    .child("git che")
                    .child(
                        gpui::div()
                            .text_color(cx.theme().muted_foreground)
                            .child("ckout"),
                    ),
            )
            .child(wrapped(
                "onboarding-suggestions-turn-on",
                Button::new("onboarding-suggestions-turn-on")
                    .label("Turn on suggestions")
                    .small()
                    .primary()
                    .on_click(turn_on),
            ))
            .into_any_element()
    }

    /// The replay page's already-on arm (onboarding-autocomplete R8):
    /// one line says the mode is on, and no button renders — a control
    /// that cannot act does not render. Next (the footer) settles the
    /// page's question (assumption 9).
    fn render_suggestions_on(cx: &mut Context<Self>) -> AnyElement {
        gpui::div()
            .debug_selector(|| "onboarding-suggestions-on".to_string())
            .text_color(cx.theme().muted_foreground)
            .child("Suggestions are on.")
            .into_any_element()
    }

    /// The summon page: the intro, the walk, the deep link, the
    /// check, the not-found line, and the seat — or, once a chord is
    /// confirmed, the inline line in their place (R8).
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn render_ask(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(PageState::Answered(Answer::SummonConfirmed(chord))) =
            self.session.state_of(Page::SummonKey)
        {
            return gpui::div()
                .debug_selector(|| "onboarding-confirmed".to_string())
                .text_color(cx.theme().muted_foreground)
                .child(format!("DropTerm is summoned with {chord}."))
                .into_any_element();
        }
        let check = cx.listener(
            move |view: &mut Self,
                  _: &gpui::ClickEvent,
                  _window: &mut Window,
                  cx: &mut Context<Self>| {
                // The same re-read the boot decision and the Global
                // row read: a found chord settles the page inline
                // (R8) and refreshes the Global row's display in the
                // same pass; nothing found leaves the ask standing
                // with the not-found line.
                let snapshot = (view.reread)();
                let found = (!snapshot.display.is_empty()).then(|| snapshot.display.join(" / "));
                view.not_found = found.is_none();
                if let Some(chord) = found {
                    view.disarm();
                    if let Some(write) = view.session.confirm(Answer::SummonConfirmed(chord)) {
                        (view.report)(Request::Write(write), cx);
                    }
                }
                // The re-read's adoption is kept behavior: every press
                // refreshes the Global row's snapshot, found or not.
                (view.report)(Request::Summon(snapshot), cx);
                cx.notify();
            },
        );
        let mut ask = v_flex()
            .gap_2()
            .child(gpui::div().text_xl().child("Set a summon key"))
            .child(
                gpui::div()
                    .text_color(cx.theme().muted_foreground)
                    .child("DropTerm is summoned with a global key — a chord that works while the terminal is hidden."),
            );
        for step in self.walk {
            ask = ask.child(
                gpui::div()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(*step),
            );
        }
        if self.cosmic {
            ask = ask.child(small_button(
                "onboarding-open-keyboard",
                "Open keyboard settings",
                |_, _| {
                    if let Err(err) = std::process::Command::new("cosmic-settings")
                        .arg("keyboard")
                        .spawn()
                    {
                        eprintln!("dropterm: cosmic-settings spawn failed: {err}");
                    }
                },
            ));
            // The store is COSMIC's live seam; off-COSMIC the check
            // could never find anything, so the button stays a real
            // control. "I've set the key" stands beside it, in one
            // row (R7).
            ask = ask.child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(wrapped(
                        "onboarding-check-again",
                        Button::new("onboarding-check-again")
                            .label("Check again")
                            .small()
                            .secondary()
                            .on_click(check),
                    ))
                    .child(Self::render_set_key(cx)),
            );
        } else {
            // Alone under the walk, everywhere else (R7): the page is
            // answered on every desktop.
            ask = ask.child(Self::render_set_key(cx));
        }
        if self.not_found {
            ask = ask.child(
                gpui::div()
                    .debug_selector(|| "onboarding-not-found".to_string())
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child("No summon key was found yet."),
            );
        }
        if let Some(seat) = self.render_seat(cx) {
            ask = ask.child(seat);
        }
        ask.into_any_element()
    }

    /// The "Configure for me" seat (the writer's contents): the two
    /// buttons, the armed capture's hint, and the inline error —
    /// rendered only while the arm is on, never a dead control.
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn render_seat(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.configure_for_me {
            return None;
        }
        let use_f12 = cx.listener(
            move |view: &mut Self,
                  _: &gpui::ClickEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                // Yakuake's assign-F12 consent model: the default
                // chord, one press away.
                match gs::captured_chord(gs::Modifiers::new(), "f12") {
                    gs::CapturedChord::Binding(binding) => {
                        view.commit_chord(&binding, window, cx);
                    }
                    _ => {
                        view.seat_error =
                            Some("F12 could not be read; choose another key.".to_string());
                    }
                }
            },
        );
        let arm = cx.listener(
            move |view: &mut Self,
                  _: &gpui::ClickEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                view.capture_armed = true;
                view.seat_error = None;
                view.focus.focus(window, cx);
            },
        );
        let mut seat = v_flex().gap_2().child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("onboarding-use-f12")
                        .label("Use F12")
                        .small()
                        .primary()
                        .on_click(use_f12),
                )
                .child(wrapped(
                    "onboarding-choose-key",
                    Button::new("onboarding-choose-key")
                        .label(if self.capture_armed {
                            "Press a key… (Esc cancels)"
                        } else {
                            "Choose another key…"
                        })
                        .small()
                        .secondary()
                        .on_click(arm),
                )),
        );
        if self.capture_armed {
            seat = seat.child(
                gpui::div()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child("Press the chord to summon DropTerm with."),
            );
        }
        if let Some(error) = &self.seat_error {
            seat = seat.child(
                gpui::div()
                    .text_size(px(13.))
                    .text_color(cx.theme().danger)
                    .child(error.clone()),
            );
        }
        Some(seat.into_any_element())
    }

    /// The seat's whole commit path, from a captured chord to the
    /// confirmation: the verdict over the effective map, the write
    /// through the seam, the snapshot refresh, the answer. Nothing
    /// writes except on this path's button presses.
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn commit_chord(
        &mut self,
        binding: &gs::Binding,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.capture_armed = false;
        self.seat_error = None;
        // The session's own stem and binary: recognition keys off the
        // stem, the marker command off the path.
        let Some(exe_stem) = gs::own_exe_stem() else {
            self.seat_error =
                Some("DropTerm could not locate its own binary. Use Set up manually.".to_string());
            cx.notify();
            return;
        };
        let Ok(exe) = std::env::current_exe() else {
            self.seat_error =
                Some("DropTerm could not locate its own binary. Use Set up manually.".to_string());
            cx.notify();
            return;
        };
        let command = gs::marker_spawn_command(&exe);
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
            self.seat_error = Some("The home directory could not be read.".to_string());
            cx.notify();
            return;
        };
        let store_path = gs::custom_shortcuts_path(&home);

        // The verdict reads the effective map: the system defaults
        // overridden by the store as it stands (a broken store here
        // only degrades the answer's inputs — the seam's own fresh
        // read gates the write).
        let store = gs::read_custom(&store_path);
        let empty = gs::CustomShortcuts::default();
        let custom = match &store {
            gs::ReadCustom::Loaded(custom) => custom,
            _ => &empty,
        };
        let effective = gs::effective_shortcuts(&gs::load_defaults(&gs::defaults_paths()), custom);
        match gs::capture_verdict(binding, &effective, &exe_stem) {
            gs::CaptureVerdict::Commit => {}
            gs::CaptureVerdict::Own => {
                // Already the writer's own marker: straight to the
                // confirmation, nothing writes.
                self.finish(binding, cx);
                return;
            }
            gs::CaptureVerdict::Conflict(holder) => {
                self.seat_error = Some(format!("{holder} already uses this key."));
                cx.notify();
                return;
            }
            gs::CaptureVerdict::Unsupported => {
                self.seat_error = Some(
                    "That key cannot summon DropTerm on its own. Add a modifier, or pick a key like F12."
                        .to_string(),
                );
                cx.notify();
                return;
            }
        }
        match gs::write_custom(&store_path, |custom| {
            gs::commit_plan(custom, binding, &exe_stem, &command)
        }) {
            gs::WriteOutcome::Written(_) => self.finish(binding, cx),
            gs::WriteOutcome::Refused(reason) => {
                eprintln!("dropterm: summon write refused: {reason:?}");
                self.seat_error = Some(
                    "The shortcuts store refused the change, so nothing was written.".to_string(),
                );
            }
            gs::WriteOutcome::Io(err) => {
                self.seat_error = Some(format!("Writing the shortcut failed: {err}"));
            }
        }
        cx.notify();
    }

    /// The commit's landing: the Global row's snapshot refresh
    /// reported to the owner and the inline confirmation set (R8).
    // The summon key's road is a Linux-session shape (windows-build, W8).
    #[cfg(target_os = "linux")]
    fn finish(&mut self, binding: &gs::Binding, cx: &mut Context<Self>) {
        let snapshot = (self.reread)();
        let chord = gs::binding_display(binding);
        if let Some(write) = self.session.confirm(Answer::SummonConfirmed(chord)) {
            (self.report)(Request::Write(write), cx);
        }
        (self.report)(Request::Summon(snapshot), cx);
        cx.notify();
    }

    /// The wizard's tail: "You're set" over one line per question page
    /// shown in the session (the spec's "The final page"). It carries
    /// no control of its own (assumption 11); Back and Finish live in
    /// the footer.
    fn render_final(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut page = v_flex()
            .gap_2()
            .child(gpui::div().text_xl().child("You're set"));
        for (index, line) in self.session.outcome_lines().into_iter().enumerate() {
            page = page.child(
                gpui::div()
                    .debug_selector(move || format!("onboarding-outcome-{index}"))
                    .text_color(cx.theme().muted_foreground)
                    .child(line),
            );
        }
        gpui::div()
            .size_full()
            .debug_selector(|| "onboarding-final".to_string())
            .child(page)
            .into_any_element()
    }

    /// The page the wizard stands on, for the boot offer's open log:
    /// the line names the page that actually opened, and with the
    /// summon page still owed the landing is the summon page, not the
    /// extension one.
    pub(crate) fn current_page(&self) -> Option<Page> {
        self.session.current()
    }

    /// The shell's offer of a page to the standing session
    /// (onboarding-extension R6): the model decides under the cursor
    /// rule; a page that joined re-renders the wizard. Answers whether
    /// the page joined.
    pub(crate) fn offer(&mut self, page: Page, facts: Facts, cx: &mut Context<Self>) -> bool {
        let joined = self.session.join(page, &facts);
        if joined {
            cx.notify();
        }
        joined
    }

    /// The origin's footer (the origin table): Back at the left when a
    /// previous page exists; at the right, Close beside the forward
    /// button in the Settings origins, and Finish in the forward
    /// button's place on the final page. First run carries neither
    /// Close nor anything else: the title bar's close and Escape leave.
    fn render_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut left = h_flex().gap_2();
        if self.session.can_back() {
            let back = cx.listener(
                |view: &mut Self,
                 _: &gpui::ClickEvent,
                 _window: &mut Window,
                 cx: &mut Context<Self>| {
                    // Back returns to the previous page and writes
                    // nothing; a page settled earlier stays settled.
                    view.session.back();
                    cx.notify();
                },
            );
            left = left.child(wrapped(
                "onboarding-back",
                Button::new("onboarding-back")
                    .label("Back")
                    .small()
                    .secondary()
                    .on_click(back),
            ));
        }
        let mut right = h_flex().gap_2();
        if matches!(self.session.origin(), Origin::Replay | Origin::SummonKey) {
            let close = cx.listener(
                |_: &mut Self,
                 _: &gpui::ClickEvent,
                 window: &mut Window,
                 _cx: &mut Context<Self>| {
                    // Closing answers nothing (R5).
                    window.remove_window();
                },
            );
            right = right.child(wrapped(
                "onboarding-close",
                Button::new("onboarding-close")
                    .label("Close")
                    .small()
                    .secondary()
                    .on_click(close),
            ));
        }
        if self.session.at_tail() {
            let finish = cx.listener(
                |_: &mut Self,
                 _: &gpui::ClickEvent,
                 window: &mut Window,
                 _cx: &mut Context<Self>| {
                    // Finish closes and writes nothing (the spec's
                    // "The final page").
                    window.remove_window();
                },
            );
            right = right.child(wrapped(
                "onboarding-finish",
                Button::new("onboarding-finish")
                    .label("Finish")
                    .small()
                    .primary()
                    .on_click(finish),
            ));
        } else if let Some(label) = self.session.forward_label() {
            let forward = cx.listener(
                |view: &mut Self,
                 _: &gpui::ClickEvent,
                 window: &mut Window,
                 cx: &mut Context<Self>| {
                    view.advance(window, cx);
                },
            );
            right = right.child(wrapped(
                "onboarding-forward",
                Button::new("onboarding-forward")
                    .label(label)
                    .small()
                    .secondary()
                    .on_click(forward),
            ));
        }
        h_flex()
            .justify_between()
            .child(left)
            .child(right)
            .into_any_element()
    }
}

/// Names a control for the test platform's `debug_bounds`: the Kit's
/// `Button` puts no selector of its own on the frame.
fn wrapped(selector: &'static str, button: Button) -> gpui::Div {
    gpui::div()
        .debug_selector(move || selector.to_string())
        .child(button)
}

/// The window shape (the spec's "The window"): a plain toplevel
/// (`WindowKind::Normal`, app id set) with a title bar, whose
/// compositor close can never quit the daemon (`QuitMode::Explicit`
/// holds). A failed open logs and drops — the flow is guidance, never
/// fatal.
pub(crate) fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Set up - DropTerm".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(gpui::Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(540.), px(560.)),
        })),
        app_id: Some(APP_ID.to_string()),
        kind: WindowKind::Normal,
        ..Default::default()
    }
}

/// Opens the wizard over the running shell, in one of the three
/// origins. The reads happen at App level (the boot consult's rule):
/// the facts, the Global row's snapshot, and the session's store. A
/// failed open logs and answers `None`.
pub(crate) fn open_onboarding(
    cx: &mut App,
    shell: &Entity<Shell>,
    origin: Origin,
) -> Option<(gpui::WindowHandle<WizardView>, Entity<WizardView>)> {
    // One wizard stands at a time (PE2): a second opener closes the
    // standing one before opening its own. The handle is read alone
    // and the removal runs at App level with no shell borrow on the
    // stack — the close watcher fires inside it and clears the record.
    if let Some(standing) = shell.read(cx).standing_wizard() {
        let _ = standing.update(cx, |_, window, _| window.remove_window());
    }
    let facts = shell.read(cx).onboarding_facts();
    #[cfg(target_os = "linux")]
    let snapshot = shell.read(cx).settings.summon.clone();
    let font = shell.read(cx).rendered_font_family().to_string();
    #[cfg(target_os = "linux")]
    let store = read_session_store();
    let reporting = shell.clone();
    let opened = open_with(
        cx,
        WizardInput {
            origin,
            facts,
            #[cfg(target_os = "linux")]
            snapshot,
            #[cfg(target_os = "linux")]
            store,
            #[cfg(target_os = "linux")]
            reread: Rc::new(load_summon_snapshot),
            font,
        },
        move |request, cx| match request {
            Request::Write(write) => reporting.update(cx, |shell, _| shell.write_settings(&write)),
            #[cfg(target_os = "linux")]
            Request::Summon(snapshot) => {
                reporting.update(cx, |shell, _| shell.settings.summon = snapshot);
            }
            Request::SwitchExtensionOn => {
                reporting.update(cx, |shell, _| shell.switch_extension_on());
            }
        },
    );
    if let Some((window, view)) = &opened {
        let any: gpui::AnyWindowHandle = (*window).into();
        shell.update(cx, |shell, _| shell.record_wizard(any, view.clone()));
    }
    if origin == Origin::Replay {
        // R7: the replay open starts a look of its own, whose offer
        // joins this wizard under the cursor rule. "Set up the summon
        // key…" never does.
        crate::app_shell::start_shell_extension_look(
            cx,
            shell,
            crate::app_shell::LookPurpose::Replay,
        );
    }
    opened
}

/// [`open_onboarding`] over any input and any report, so a test can
/// watch what the view reports without a shell (PW2).
fn open_with(
    cx: &mut App,
    input: WizardInput,
    report: impl Fn(Request, &mut App) + 'static,
) -> Option<(gpui::WindowHandle<WizardView>, Entity<WizardView>)> {
    let view = cx.new(|cx| WizardView::new(input, report, cx));
    match cx.open_window(window_options(), |_, _| view.clone()) {
        Ok(window) => Some((window, view)),
        Err(err) => {
            eprintln!("dropterm: onboarding open failed: {err:?}");
            None
        }
    }
}

/// The session's custom-shortcuts store as it stands right now — the
/// `setup_options` input. Absent off-COSMIC (the file is COSMIC's);
/// every degrade answers guidance, never an error surface.
// The summon key's road is a Linux-session shape (windows-build, W8).
#[cfg(target_os = "linux")]
fn read_session_store() -> gs::ReadCustom {
    match std::env::var_os("HOME").map(std::path::PathBuf::from) {
        Some(home) => gs::read_custom(&gs::custom_shortcuts_path(&home)),
        None => gs::ReadCustom::Absent,
    }
}

/// `drawer.rs`'s secondary small button, local to this module: the
/// flow's guidance verbs (the deep link).
// The summon key's road is a Linux-session shape (windows-build, W8).
#[cfg(target_os = "linux")]
fn small_button(
    id: impl Into<gpui::ElementId>,
    label: &str,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .label(label)
        .small()
        .secondary()
        .on_click(move |_: &gpui::ClickEvent, window, cx| on_press(window, cx))
}

impl Render for WizardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The keyboard anchor: the window's keys route through the
        // root's handler, which only acts while the seat's capture is
        // armed. The focus lands once here — the render is the one
        // place that already reseeds this window's state.
        if !self.focus.is_focused(window) {
            self.focus.focus(window, cx);
        }
        let body = if self.session.shows_final() {
            self.render_final(cx)
        } else {
            match self.session.current() {
                Some(Page::GnomeExtension) => Self::render_extension(cx),
                // R8 (onboarding-autocomplete) and the Never list's
                // letter: no Turn on button while the mode is already
                // on — at entry, and equally after this session's own
                // press (Back shows the answered page saying so).
                Some(Page::Suggestions)
                    if self.session.suggestions_on()
                        || self.session.state_of(Page::Suggestions)
                            == Some(&PageState::Answered(Answer::SuggestionsOn)) =>
                {
                    Self::render_suggestions_on(cx)
                }
                Some(Page::Suggestions) => self.render_suggestions(cx),
                // The summon page; also the summon-only origin's ended
                // instant, whose window is already on its way out.
                #[cfg(target_os = "linux")]
                _ => self.render_ask(cx),
                // No summon page off Linux (windows-build, W8): the
                // hotkey is `windows-hotkey`'s (P47), and the model
                // never lands here once `windows-boot`'s
                // `summon_askable` is in. An empty element.
                #[cfg(not(target_os = "linux"))]
                _ => gpui::div().into_any_element(),
            }
        };
        // The step indicator (PW4): one item per question page and one
        // for the final page, the current one selected; built
        // disabled, the one switch that removes the Kit items' click
        // handler and hover, so a click navigates nowhere (criterion
        // 11). The summon-only origin renders none: one item reports
        // nothing.
        let indicator = gpui::div()
            .debug_selector(|| "onboarding-indicator".to_string())
            .child(
                Stepper::new("onboarding-steps")
                    .disabled(true)
                    .selected_index(self.session.indicator_index())
                    .items(
                        self.session
                            .indicator()
                            .into_iter()
                            .map(|label| StepperItem::new().child(label)),
                    ),
            );
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .gap_2()
            .p_4()
            .when(self.session.origin() != Origin::SummonKey, |root| {
                root.child(indicator)
            })
            .child(body)
            .child(self.render_footer(cx))
    }
}

impl WizardView {
    /// The armed capture's key press: Escape cancels, a bare
    /// modifier keeps the capture armed (the keyboard page's own
    /// listener behavior), a chord that will not resolve errors, and
    /// anything else takes the verdict path. With no capture armed an
    /// Escape closes the window (R5), and any other key does nothing.
    #[cfg_attr(
        not(target_os = "linux"),
        expect(
            clippy::unused_self,
            reason = "cx.listener requires &mut self; off Linux only the unarmed escape path stands"
        )
    )]
    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "linux")]
        if !self.capture_armed {
            if event.keystroke.key == "escape" {
                window.remove_window();
            }
            return;
        }
        // The capture is Linux's (windows-build, W8): off Linux the
        // unarmed half alone stands, nothing ever arms, and `cx` has
        // nothing to notify.
        #[cfg(not(target_os = "linux"))]
        {
            let _ = cx;
            if event.keystroke.key == "escape" {
                window.remove_window();
            }
        }
        #[cfg(target_os = "linux")]
        {
            let keystroke = &event.keystroke;
            if keystroke.key == "escape" {
                self.capture_armed = false;
                cx.notify();
                return;
            }
            let modifiers = gs::Modifiers {
                ctrl: keystroke.modifiers.control,
                alt: keystroke.modifiers.alt,
                shift: keystroke.modifiers.shift,
                logo: keystroke.modifiers.platform,
            };
            match gs::captured_chord(modifiers, &keystroke.key) {
                gs::CapturedChord::Binding(binding) => self.commit_chord(&binding, window, cx),
                // Still arming: the press was only a modifier.
                gs::CapturedChord::BareModifier => {}
                gs::CapturedChord::Unresolvable => {
                    self.capture_armed = false;
                    self.seat_error = Some(format!(
                        "'{}' cannot be used as a summon key.",
                        keystroke.key
                    ));
                    cx.notify();
                }
            }
        }
    }
}

#[cfg(test)]
// Every pin opens the wizard through `gs::Environment` (windows-build, W8):
// the portable ones are `windows-tests`'s to keep.
#[cfg(target_os = "linux")]
mod tests;
