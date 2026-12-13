// SPDX-License-Identifier: GPL-3.0-only

//! The setup wizard (onboarding-wizard spec, in the frame the
//! onboarding-popup spec gives it): a popup over the terminal asks
//! each setup question once, a page at a time, under a header of its
//! own, a step indicator, and a footer, with a final page behind
//! Finish. The summon key's page is its first; its two changes over
//! the one-step flow it replaces — **I've set the key** on every
//! desktop (R7) and the chord's confirmation inline, no landing of
//! its own (R8). The old retire box is gone (R4): an answer settles a
//! page for good and leaving answers nothing (R5).
//!
//! The view owns a [`Session`] and reports every press to its owner
//! ([`Request`], PW2) — it holds no shell and no flow logic; the
//! model decides and the owner acts. The summon page's two answers —
//! **I've set the key** and the inline chord — settle it for good.
//! Leaving is a request too ([`Request::Close`], onboarding-popup
//! spec, R3): the view has no window of its own, so it asks and the
//! shell drops it. The kept summon-page halves are unchanged in
//! behavior: the walk, the deep link, Check again's re-read, the
//! not-found line, the configure-for-me seat, the capture, the inline
//! errors.
//!
//! A sibling of `tray.rs`, which owns the About window the same way:
//! the flow is one nameable thing whose contents change together and
//! need nothing from the drawer but its `SummonSnapshot`.
//!
//! The summon page is Linux's road alone (desktop-onboarding): macOS
//! and Windows register their own global summon key at boot, so their
//! sessions carry [`SummonRoadInput::None`] and never walk the page.
//! Everything the page needs sits inside the road's Linux variant,
//! and the view itself carries no platform-conditioned field.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, px,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::stepper::{Stepper, StepperItem};
use gpui_component::switch::Switch;
use gpui_component::{IconName, Sizable, h_flex, v_flex};

use dropterm::core::onboarding::{
    Answer, Facts, Page, PageState, Session, shorten_home, start_at_login_label,
};
use dropterm::core::settings::PlannedWrite;

use crate::app_shell::Shell;
#[cfg(target_os = "linux")]
use crate::app_shell::load_summon_snapshot;
#[cfg(target_os = "linux")]
use crate::settings::SummonSnapshot;
#[cfg(target_os = "linux")]
use dropterm::core::global_shortcut as gs;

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
    /// old shell-held shape did (R8). The summon page's road alone
    /// reports it.
    #[cfg(target_os = "linux")]
    Summon(SummonSnapshot),
    /// The extension page's **Turn on**: switch the Shell extension on,
    /// by uuid, through the shell's seam (onboarding-extension R4).
    SwitchExtensionOn,
    /// Leaving the wizard (onboarding-popup spec, R3, owner ruling
    /// 2026-11-30): the page stays owed and nothing is written. The
    /// view asks; the shell owns the state, so a close is a request
    /// and never a window call.
    Close,
}

/// What the view does with a request: hand it to whoever opened the
/// wizard.
type Report = Box<dyn Fn(Request, &mut App)>;

/// The online plugin guide the plugins page's button opens
/// (onboarding-plugins R8, assumption 9, 2026-12-01): the published
/// docs site, which follows `main`.
pub(crate) const PLUGIN_GUIDE_URL: &str = "https://l1br3-io.github.io/dropterm/docs/plugins/";

/// How the summon page is backed in this session: Linux carries the
/// desktop walkthrough, the COSMIC store, and the live re-read; macOS
/// and Windows register their own global summon key and omit the page.
pub(crate) enum SummonRoadInput {
    #[cfg(target_os = "linux")]
    Linux {
        /// The Global row's snapshot: the environment, the walk, the
        /// seat.
        snapshot: SummonSnapshot,
        /// The session's custom-shortcuts store: the `setup_options`
        /// input.
        store: gs::ReadCustom,
        /// Check again's re-read (the Global row's live read). Injected
        /// so a test never touches the machine's shortcut store.
        reread: Rc<dyn Fn() -> SummonSnapshot>,
    },
    /// No summon road: the session never shows the page. Every desktop
    /// off Linux opens its wizards here, and so does a headless test
    /// that walks the other pages.
    #[cfg_attr(
        all(target_os = "linux", not(test)),
        expect(
            dead_code,
            reason = "on Linux the shell opens every wizard on the other road; only the portable tests build this one, so the walk pins with no summon page"
        )
    )]
    None,
}

/// Everything a session needs, read before the window opens: the
/// shell gathers it at App level (the boot consult's rule), and a
/// test builds it by hand.
pub(crate) struct WizardInput {
    /// Where the session was opened from.
    pub(crate) origin: Origin,
    /// The facts the model decides over.
    pub(crate) facts: Facts,
    /// How the summon page is backed.
    pub(crate) summon: SummonRoadInput,
    /// The family the terminal renders with (PA2,
    /// onboarding-autocomplete): the example line borrows it, so the
    /// sketch reads as it will at a prompt.
    pub(crate) font: String,
    /// The plugins folder as the plugins page prints it
    /// (onboarding-plugins R7, 2026-12-01): the running build's folder,
    /// read shell-side and already shortened to `~`. Injected so the
    /// view holds no shell and the model stays pure.
    pub(crate) plugins_dir: String,
    /// The guide button's opener (onboarding-plugins R8, 2026-12-01;
    /// POPL7): given a URL, it opens the browser. Injected so a test
    /// never opens one; the production opener is built only in
    /// [`open_onboarding`].
    pub(crate) open_guide: Rc<dyn Fn(&str)>,
}

/// View-side summon state, matching [`SummonRoadInput`]. The
/// Linux-only fields sit inside one enum variant, so the view carries
/// no platform-conditioned field and a portable test builds it with
/// `None` on every OS.
enum SummonRoadState {
    #[cfg(target_os = "linux")]
    Linux(LinuxSummonState),
    /// No road: the session never shows the summon page.
    None,
}

/// The wizard popup's view: the session's state and the pages' own.
/// The flow's logic lives in the session, the shell's actions live
/// behind the report.
pub(crate) struct WizardView {
    session: Session,
    report: Report,
    /// How the summon page is backed in this session.
    summon: SummonRoadState,
    /// The window's keyboard anchor: the capture reads keys through
    /// the root's `on_key_down`, which needs a focused node.
    focus: gpui::FocusHandle,
    /// The family the terminal renders with (PA2): the example line
    /// borrows it.
    example_font: String,
    /// The plugins folder the page prints, as handed in
    /// (onboarding-plugins R7): already shortened to `~`.
    plugins_dir: String,
    /// The guide button's opener (onboarding-plugins R8; POPL7).
    open_guide: Rc<dyn Fn(&str)>,
    /// The login page's switch (windows-hotkey P58, W10;
    /// desktop-onboarding): a first run ships it on, and every other
    /// origin opens it at the entry's current state, so a replay shows
    /// the setting as it stands. The confirm press reads it.
    start_at_login_on: bool,
}

impl SummonRoadState {
    /// Every advance and every confirm disarms the capture and clears
    /// the seat's error: the next page starts clean. Only the Linux
    /// road carries either.
    fn disarm(&mut self) {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(road) => road.disarm(),
            Self::None => {}
        }
    }

    /// Whether the summon page's capture waits for its next key press.
    /// Never on a road that has no page.
    fn capture_armed(&self) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(road) => road.capture_armed,
            Self::None => false,
        }
    }
}

/// The summon page over the road the session carries: Linux's
/// walkthrough where the session has one, and nothing where no road
/// has an ask to show.
#[cfg(target_os = "linux")]
impl SummonRoadState {
    fn render_page(road: &Self, session: &Session, cx: &mut Context<WizardView>) -> AnyElement {
        match road {
            Self::Linux(road) => road.render_ask(session, cx),
            Self::None => gpui::div().into_any_element(),
        }
    }
}

/// No road off Linux has an ask to show, and no session there stands
/// on the summon page: the macOS and Windows facts never make it
/// askable.
#[cfg(not(target_os = "linux"))]
impl SummonRoadState {
    fn render_page(_road: &Self, _session: &Session, _cx: &mut Context<WizardView>) -> AnyElement {
        gpui::div().into_any_element()
    }
}

/// The summon page's kept halves, the Linux road's own state.
#[cfg(target_os = "linux")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the summon page's view state: each bool is its own render concern (the desktop family, the writer's seat, the not-found line, the capture)"
)]
struct LinuxSummonState {
    /// Check again's re-read (the Global row's live read).
    reread: Rc<dyn Fn() -> SummonSnapshot>,
    /// The desktop's summon walk, as the page lists its steps.
    walk: &'static [&'static str],
    /// The session runs on COSMIC, where the store is the live seam.
    cosmic: bool,
    /// The session's answer from `setup_options`: the configure-for-me
    /// seat renders only while this is true (the writer's COSMIC arm
    /// over a writable store).
    configure_for_me: bool,
    /// A "Check again" that found nothing leaves the line standing
    /// under the walk.
    not_found: bool,
    /// The configure-for-me capture's armed flag: the next key press
    /// takes the verdict path (Escape cancels; a bare modifier keeps
    /// the capture armed, the keyboard page's own behavior).
    capture_armed: bool,
    /// The seat's inline error — a conflict naming its holder, an
    /// unsupported key, or a refused write. Cleared on the next
    /// attempt.
    seat_error: Option<String>,
}

/// The summon page: what it shows, and the state every advance
/// resets.
#[cfg(target_os = "linux")]
impl LinuxSummonState {
    /// Every advance and every confirm disarms the capture and clears
    /// the seat's error: the next page starts clean.
    fn disarm(&mut self) {
        self.capture_armed = false;
        self.seat_error = None;
    }

    /// The summon page: the intro, the walk, the deep link, the
    /// check, the not-found line, and the seat — or, once a chord is
    /// confirmed, the inline line in their place (R8). The page's
    /// presses land on the view ([`WizardView`]), which owns the
    /// session and the report.
    fn render_ask(&self, session: &Session, cx: &mut Context<WizardView>) -> AnyElement {
        if let Some(PageState::Answered(Answer::SummonConfirmed(chord))) =
            session.state_of(Page::SummonKey)
        {
            return gpui::div()
                .debug_selector(|| "onboarding-confirmed".to_string())
                .text_color(cx.theme().muted_foreground)
                .child(format!("DropTerm is summoned with {chord}."))
                .into_any_element();
        }
        let check = cx.listener(
            move |view: &mut WizardView,
                  _: &gpui::ClickEvent,
                  _: &mut Window,
                  cx: &mut Context<WizardView>| {
                // The same re-read the boot decision and the Global
                // row read: a found chord settles the page inline
                // (R8) and refreshes the Global row's display in the
                // same pass; nothing found leaves the ask standing
                // with the not-found line.
                let snapshot = (view.summon_road().reread)();
                let found = (!snapshot.display.is_empty()).then(|| snapshot.display.join(" / "));
                view.summon_road_mut().not_found = found.is_none();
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
            // The wrapper opts out of the column's cross-axis stretch
            // (`self_start`): a bare Kit Button under the page's
            // v_flex, or one under a Block wrapper, lays the whole
            // page wide, its label centered. `wrapped` alone would
            // name the button for the test platform and keep the
            // stretch.
            ask = ask.child(
                h_flex()
                    .self_start()
                    .debug_selector(|| "onboarding-open-keyboard".to_string())
                    .child(small_button(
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
                    )),
            );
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
                    .child(WizardView::render_set_key(cx)),
            );
        } else {
            // Alone under the walk, everywhere else (R7): the page is
            // answered on every desktop.
            ask = ask.child(WizardView::render_set_key(cx));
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
    fn render_seat(&self, cx: &mut Context<WizardView>) -> Option<AnyElement> {
        if !self.configure_for_me {
            return None;
        }
        let use_f12 = cx.listener(
            move |view: &mut WizardView,
                  _: &gpui::ClickEvent,
                  _window: &mut Window,
                  cx: &mut Context<WizardView>| {
                // Yakuake's assign-F12 consent model: the default
                // chord, one press away.
                match gs::captured_chord(gs::Modifiers::new(), "f12") {
                    gs::CapturedChord::Binding(binding) => {
                        view.commit_chord(&binding, cx);
                    }
                    _ => {
                        view.summon_road_mut().seat_error =
                            Some("F12 could not be read; choose another key.".to_string());
                    }
                }
            },
        );
        let arm = cx.listener(
            move |view: &mut WizardView,
                  _: &gpui::ClickEvent,
                  window: &mut Window,
                  cx: &mut Context<WizardView>| {
                let road = view.summon_road_mut();
                road.capture_armed = true;
                road.seat_error = None;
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
}

impl WizardView {
    fn new(
        input: WizardInput,
        report: impl Fn(Request, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let summon = match input.summon {
            #[cfg(target_os = "linux")]
            SummonRoadInput::Linux {
                snapshot,
                store,
                reread,
            } => {
                let options = gs::setup_options(snapshot.environment, &store);
                SummonRoadState::Linux(LinuxSummonState {
                    reread,
                    walk: gs::summon_walk(snapshot.environment),
                    cosmic: snapshot.environment == gs::Environment::Cosmic,
                    configure_for_me: options.configure_for_me,
                    not_found: false,
                    capture_armed: false,
                    seat_error: None,
                })
            }
            SummonRoadInput::None => SummonRoadState::None,
        };
        Self {
            session: Session::new(input.origin, &input.facts),
            report: Box::new(report),
            summon,
            focus: cx.focus_handle(),
            example_font: input.font,
            plugins_dir: input.plugins_dir,
            open_guide: input.open_guide,
            start_at_login_on: match input.origin {
                Origin::FirstRun => true,
                Origin::Replay | Origin::SummonKey => input.facts.start_at_login_on,
            },
        }
    }

    /// The plugins folder the page was handed (onboarding-plugins R7,
    /// criterion 7): the test platform reads bounds, not text, so this
    /// is where the printed line is pinned.
    #[cfg(test)]
    pub(crate) fn plugins_dir(&self) -> &str {
        &self.plugins_dir
    }

    /// The login page's switch as it stands (desktop-onboarding): a
    /// Kit switch lays out as bounds alone, so the state it opens at
    /// is read here.
    #[cfg(test)]
    pub(crate) fn start_at_login_on(&self) -> bool {
        self.start_at_login_on
    }

    /// Every advance and every confirm disarms the capture and clears
    /// the seat's error: the next page starts clean. Only the Linux
    /// road carries either.
    fn disarm(&mut self) {
        self.summon.disarm();
    }

    /// Leaving the wizard (onboarding-popup spec, R3, owner ruling
    /// 2026-11-30): the page stays owed and nothing is written. The
    /// view asks; the shell owns the state, so a close is a request
    /// and never a window call.
    fn leave(&mut self, cx: &mut Context<Self>) {
        (self.report)(Request::Close, cx);
        cx.notify();
    }

    /// The footer's forward press: one session step, its write
    /// reported, the capture disarmed; the summon-only origin's end
    /// asks to leave (PW5).
    fn advance(&mut self, cx: &mut Context<Self>) {
        self.disarm();
        if let Some(write) = self.session.forward() {
            (self.report)(Request::Write(write), cx);
        }
        if self.session.ended() {
            self.leave(cx);
            return;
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

    /// The Start with Windows page's confirming press
    /// (windows-hotkey task 6): the entry's flag write first — the
    /// seam the model owns — then the settled flag the answer
    /// carries, and the session advances. Skip is the footer's
    /// forward button: it settles the question alone.
    fn answer_start_with_windows(&mut self, cx: &mut Context<Self>) {
        self.disarm();
        let answer = Answer::StartAtLogin(self.start_at_login_on);
        if let Some(write) = answer.own_write() {
            (self.report)(Request::Write(write), cx);
        }
        if let Some(write) = self.session.complete(answer) {
            (self.report)(Request::Write(write), cx);
        }
        cx.notify();
    }

    /// The login page (windows-hotkey P58): the ask-once sentence, the
    /// switch, and the page's one completing press. The switch row
    /// reads the platform's label (desktop-onboarding: "Start at
    /// login" on macOS, "Start with Windows" on Windows). Skip is the
    /// footer's forward button, as on every page.
    fn render_start_with_windows(&self, cx: &mut Context<Self>) -> AnyElement {
        let confirm = cx.listener(
            |view: &mut Self,
             _: &gpui::ClickEvent,
             _window: &mut Window,
             cx: &mut Context<Self>| {
                view.answer_start_with_windows(cx);
            },
        );
        let switch = cx.listener(
            |view: &mut Self, next: &bool, _window: &mut Window, cx: &mut Context<Self>| {
                view.start_at_login_on = *next;
                cx.notify();
            },
        );
        v_flex()
            .gap_2()
            .child(
                gpui::div()
                    .text_xl()
                    .child("Start DropTerm when you sign in?"),
            )
            .child(gpui::div().text_color(cx.theme().muted_foreground).child(
                "With this on, DropTerm starts hidden when you sign in, so the summon \
                         key works right away after a reboot. Asked once; change your mind \
                         later in Settings, on the General page.",
            ))
            .child(
                h_flex()
                    .justify_between()
                    .child(gpui::div().child(start_at_login_label(cfg!(target_os = "macos"))))
                    // The Kit's `Switch` puts no selector of its own on
                    // the frame, as its `Button` does not: the row's
                    // wrapper names it for the test platform, the
                    // `wrapped` rule over a control that is no button.
                    .child(
                        h_flex()
                            .debug_selector(|| "onboarding-start-at-login-switch".to_string())
                            .child(
                                Switch::new("onboarding-start-at-login-switch")
                                    .checked(self.start_at_login_on)
                                    .on_click(switch),
                            ),
                    ),
            )
            .child(wrapped(
                "onboarding-start-at-login-confirm",
                Button::new("onboarding-start-at-login-confirm")
                    .label("Confirm")
                    .small()
                    .primary()
                    .on_click(confirm),
            ))
            .into_any_element()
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

    /// The plugins page (onboarding-plugins R3, R7, R8, 2026-12-01;
    /// the approved copy, POPL6): a heads-up that `DropTerm` takes Lua
    /// plugins, the folder they go in on its own line in the terminal's
    /// family, the full access a plugin runs with, and **Read the
    /// plugin guide**, which opens the online guide through the
    /// injected opener and changes nothing here. No completing button:
    /// the footer's forward button is the page's only answer (R9).
    fn render_plugins(&self, cx: &mut Context<Self>) -> AnyElement {
        let open_guide = cx.listener(
            |view: &mut Self, _: &gpui::ClickEvent, _: &mut Window, _: &mut Context<Self>| {
                (view.open_guide)(PLUGIN_GUIDE_URL);
            },
        );
        let font = self.example_font.clone();
        v_flex()
            .gap_2()
            .child(
                gpui::div()
                    .debug_selector(|| "onboarding-plugins-title".to_string())
                    .text_xl()
                    .child("Plugins: small scripts that extend DropTerm"),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "onboarding-plugins-body".to_string())
                    .child(
                        "A plugin is a small script, written in Lua, that adds something to \
                         DropTerm: a chip in the chips band, a command you can bind to a key, a \
                         view in the side panel, or a small dialog. Plugins are optional extras, \
                         and nothing needs switching on. To add one, put its folder here:",
                    ),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "onboarding-plugins-dir".to_string())
                    .font_family(font)
                    .child(self.plugins_dir.clone()),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "onboarding-plugins-trust".to_string())
                    .child(
                        "A plugin runs with the same access as you, your files included, so \
                         add only one you have read and trust, the same as a line you paste \
                         into your shell's config.",
                    ),
            )
            .child(wrapped(
                "onboarding-plugins-guide",
                Button::new("onboarding-plugins-guide")
                    .label("Read the plugin guide")
                    .small()
                    .secondary()
                    .on_click(open_guide),
            ))
            .into_any_element()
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

    /// The wizard's keyboard handle (onboarding-popup spec, POP4): the
    /// shell's top-popup rules read it, while the view's render
    /// re-claims it whenever focus sits outside the wizard's subtree —
    /// the pages' Kit buttons carry focus handles, so their traversal
    /// never fights the claim.
    pub(crate) fn focus_handle(&self) -> gpui::FocusHandle {
        self.focus.clone()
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
    /// Close nor anything else: the header's close and Escape leave.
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
                |view: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    // Leaving answers nothing (R5).
                    view.leave(cx);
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
                |view: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    // Finish leaves and writes nothing (the spec's
                    // "The final page").
                    view.leave(cx);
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
                |view: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    view.advance(cx);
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

    /// The wizard's header (onboarding-popup spec, R2, owner ruling
    /// 2026-11-30): a bar across the top, the title "Set up" at its
    /// left and the close button at its right end, in the Settings
    /// header's shape (POP5). It shows in every origin: it is the
    /// leave door the compositor's close was, and its press writes
    /// nothing (R3).
    fn render_header(cx: &mut Context<Self>) -> AnyElement {
        let leave = cx.listener(
            |view: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                view.leave(cx);
            },
        );
        h_flex()
            .debug_selector(|| "onboarding-header".to_string())
            .h_10()
            .flex_none()
            .justify_between()
            .px_4()
            .child(
                gpui::div()
                    .debug_selector(|| "onboarding-title".to_string())
                    .text_size(px(16.))
                    .child("Set up"),
            )
            .child(wrapped(
                "onboarding-header-close",
                Button::new("onboarding-header-close")
                    .icon(IconName::Close)
                    .small()
                    .on_click(leave),
            ))
            .into_any_element()
    }
}

/// The summon page's presses. Each lands on the view because it owns
/// the session and the report, and each reaches the page's own state
/// through the road's Linux half.
#[cfg(target_os = "linux")]
impl WizardView {
    /// The road's Linux half. The summon page's controls render only
    /// from it, so every listener that reaches this stands on it.
    fn summon_road(&self) -> &LinuxSummonState {
        match &self.summon {
            SummonRoadState::Linux(road) => Some(road),
            SummonRoadState::None => None,
        }
        .expect("the summon page's controls render only on the Linux road")
    }

    /// [`Self::summon_road`], for the presses that change the page's
    /// state.
    fn summon_road_mut(&mut self) -> &mut LinuxSummonState {
        match &mut self.summon {
            SummonRoadState::Linux(road) => Some(road),
            SummonRoadState::None => None,
        }
        .expect("the summon page's controls render only on the Linux road")
    }

    /// "I've set the key" (R7): the user's word that the key is bound.
    /// Its press settles the page and advances, reading nothing; in
    /// replay over a settled page it answers no write (PW1). Wrapped
    /// for the test platform's selector.
    fn render_set_key(cx: &mut Context<Self>) -> gpui::Div {
        let set_key = cx.listener(
            move |view: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                view.set_key_by_word(cx);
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
    /// summon-only origin no page follows, so the wizard asks to
    /// leave (PW5).
    fn set_key_by_word(&mut self, cx: &mut Context<Self>) {
        self.disarm();
        if let Some(write) = self.session.complete(Answer::SummonSetByHand) {
            (self.report)(Request::Write(write), cx);
        }
        if self.session.ended() {
            self.leave(cx);
            return;
        }
        cx.notify();
    }

    /// The seat's whole commit path, from a captured chord to the
    /// confirmation: the verdict over the effective map, the write
    /// through the seam, the snapshot refresh, the answer. Nothing
    /// writes except on this path's button presses.
    fn commit_chord(&mut self, binding: &gs::Binding, cx: &mut Context<Self>) {
        self.disarm();
        // The session's own stem and binary: recognition keys off the
        // stem, the marker command off the path.
        let Some(exe_stem) = gs::own_exe_stem() else {
            self.summon_road_mut().seat_error =
                Some("DropTerm could not locate its own binary. Use Set up manually.".to_string());
            cx.notify();
            return;
        };
        let Ok(exe) = std::env::current_exe() else {
            self.summon_road_mut().seat_error =
                Some("DropTerm could not locate its own binary. Use Set up manually.".to_string());
            cx.notify();
            return;
        };
        let command = gs::marker_spawn_command(&exe);
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
            self.summon_road_mut().seat_error =
                Some("The home directory could not be read.".to_string());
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
                self.summon_road_mut().seat_error =
                    Some(format!("{holder} already uses this key."));
                cx.notify();
                return;
            }
            gs::CaptureVerdict::Unsupported => {
                self.summon_road_mut().seat_error = Some(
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
                self.summon_road_mut().seat_error = Some(
                    "The shortcuts store refused the change, so nothing was written.".to_string(),
                );
            }
            gs::WriteOutcome::Io(err) => {
                self.summon_road_mut().seat_error =
                    Some(format!("Writing the shortcut failed: {err}"));
            }
        }
        cx.notify();
    }

    /// The commit's landing: the Global row's snapshot refresh
    /// reported to the owner and the inline confirmation set (R8).
    fn finish(&mut self, binding: &gs::Binding, cx: &mut Context<Self>) {
        let snapshot = (self.summon_road().reread)();
        let chord = gs::binding_display(binding);
        if let Some(write) = self.session.confirm(Answer::SummonConfirmed(chord)) {
            (self.report)(Request::Write(write), cx);
        }
        (self.report)(Request::Summon(snapshot), cx);
        cx.notify();
    }

    /// The armed capture's key press (the keyboard page's own
    /// listener behavior): Escape cancels, a bare modifier keeps the
    /// capture armed, a chord that will not resolve errors, and
    /// anything else takes the verdict path.
    fn capture_key(&mut self, event: &gpui::KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "escape" {
            self.summon_road_mut().capture_armed = false;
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
            gs::CapturedChord::Binding(binding) => self.commit_chord(&binding, cx),
            // Still arming: the press was only a modifier.
            gs::CapturedChord::BareModifier => {}
            gs::CapturedChord::Unresolvable => {
                let road = self.summon_road_mut();
                road.capture_armed = false;
                road.seat_error = Some(format!(
                    "'{}' cannot be used as a summon key.",
                    keystroke.key
                ));
                cx.notify();
            }
        }
    }
}

/// Names a control for the test platform's `debug_bounds`: the Kit's
/// `Button` puts no selector of its own on the frame.
fn wrapped(selector: &'static str, button: Button) -> gpui::Div {
    gpui::div()
        .debug_selector(move || selector.to_string())
        .child(button)
}

/// Opens the wizard over the running shell, in one of the three
/// origins, as a popup the shell's render mounts (onboarding-popup
/// spec, R1, R4; POP2). The reads happen at App level (the boot
/// consult's rule): the facts, the Global row's snapshot, and the
/// session's store. One wizard stands at a time (PE2): a second opener
/// closes the standing one first, through the shell's one close. A
/// cold boot records the wizard here, and the render mounts it with
/// the terminal's first show, because `boot` opens no window. Answers
/// the view it opened: an entity cannot fail to open, so there is no
/// `Option`.
pub(crate) fn open_onboarding(
    cx: &mut App,
    shell: &Entity<Shell>,
    origin: Origin,
) -> Entity<WizardView> {
    if shell.read(cx).wizard_view().is_some() {
        shell.update(cx, Shell::close_wizard);
    }
    let facts = shell.read(cx).onboarding_facts();
    let font = shell.read(cx).rendered_font_family().to_string();
    // The plugins page's folder (onboarding-plugins R7, POPL3): the
    // running host's, with the home folder shortened the way a prompt
    // prints it. Both reads are the shell's and the environment's; the
    // view only shows the result. The home comes from `dirs`, which
    // reads the user profile folder on Windows as `$HOME` on Unix, so
    // the page shortens `~\...` there too (desktop-onboarding).
    let home = dirs::home_dir();
    let plugins_dir = shorten_home(shell.read(cx).plugins_dir(), home.as_deref());
    #[cfg(target_os = "linux")]
    let summon = SummonRoadInput::Linux {
        snapshot: shell.read(cx).settings.summon.clone(),
        store: read_session_store(),
        reread: Rc::new(load_summon_snapshot),
    };
    // macOS and Windows register their own global summon key, so their
    // wizards walk no summon page and need no road.
    #[cfg(not(target_os = "linux"))]
    let summon = SummonRoadInput::None;
    let reporting = shell.clone();
    let view = open_with(
        cx,
        WizardInput {
            origin,
            facts,
            summon,
            font,
            plugins_dir,
            // POPL7: the one production opener, the About card's call
            // (onboarding-plugins R8). A failed open prints one line
            // and changes nothing; the press writes nothing.
            open_guide: Rc::new(|url: &str| {
                if let Err(err) = open::that_detached(url) {
                    eprintln!("dropterm: opening the plugin guide failed: {err}");
                }
            }),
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
            // The shell applies the close at App level, outside any
            // shell update (onboarding-popup spec, R3; POP1).
            Request::Close => reporting.update(cx, Shell::close_wizard),
        },
    );
    shell.update(cx, |shell, cx| shell.record_wizard(view.clone(), cx));
    // R7: the replay open starts a look of its own, whose offer joins
    // this wizard under the cursor rule. "Set up the summon key…"
    // never does. The GNOME Shell is Linux's.
    #[cfg(target_os = "linux")]
    if origin == Origin::Replay {
        crate::app_shell::start_shell_extension_look(
            cx,
            shell,
            crate::app_shell::LookPurpose::Replay,
        );
    }
    view
}

/// [`open_onboarding`] over any input and any report, so a test can
/// watch what the view reports without a shell (PW2).
fn open_with(
    cx: &mut App,
    input: WizardInput,
    report: impl Fn(Request, &mut App) + 'static,
) -> Entity<WizardView> {
    cx.new(|cx| WizardView::new(input, report, cx))
}

/// The session's custom-shortcuts store as it stands right now — the
/// `setup_options` input. Absent off-COSMIC (the file is COSMIC's);
/// every degrade answers guidance, never an error surface.
#[cfg(target_os = "linux")]
fn read_session_store() -> gs::ReadCustom {
    match std::env::var_os("HOME").map(std::path::PathBuf::from) {
        Some(home) => gs::read_custom(&gs::custom_shortcuts_path(&home)),
        None => gs::ReadCustom::Absent,
    }
}

/// `drawer.rs`'s secondary small button, local to this module: the
/// flow's guidance verbs (the deep link).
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
        // armed. The wizard's own handle re-claims the keyboard
        // whenever focus sits outside the wizard's subtree (the
        // onboarding-popup spec's keyboard rules; POP3 keeps the top
        // popup over Settings) — and only then: the pages' Kit
        // buttons carry focus handles of their own, and a claim that
        // ignored the subtree reverted Tab the instant it reached
        // one, leaving every footer button mouse-only.
        if !self.focus.contains_focused(window, cx) {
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
                // The plugins page (onboarding-plugins R3): a
                // heads-up with no completing press, the same in
                // every origin.
                Some(Page::Plugins) => self.render_plugins(cx),
                // The Start with Windows page (windows-hotkey P58):
                // the switch and its confirm, the walk's last
                // question.
                Some(Page::StartWithWindows) => self.render_start_with_windows(cx),
                // The summon page; also the summon-only origin's ended
                // instant, whose window is already on its way out.
                _ => SummonRoadState::render_page(&self.summon, &self.session, cx),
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
        // The popup's root (onboarding-popup spec, R1): absolute
        // against the shell's popup layer, so it covers the terminal
        // whole, the Settings popup's own shape. Top to bottom: the
        // header, then a column holding the indicator, the page body,
        // and the footer (R2).
        v_flex()
            .debug_selector(|| "onboarding-root".to_string())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .absolute()
            .inset_0()
            // The popup covers the terminal whole and stops the
            // mouse, so nothing beneath it takes a press, a drag, or
            // the band's right-click menu, the way every full-cover
            // overlay does.
            .occlude()
            .min_w_0()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(Self::render_header(cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    // The wizard's column (inner-popup-padding): 24 px
                    // of air, clamped to libadwaita's 600 px AdwClamp
                    // default and centered, so on the full-width
                    // surface the pages read as a wizard column, not
                    // a stretched form.
                    .max_w(px(600.))
                    .mx_auto()
                    .gap_2()
                    .p_6()
                    .when(self.session.origin() != Origin::SummonKey, |column| {
                        column.child(indicator)
                    })
                    // The body (R7): fills the space between the
                    // indicator and the footer, and scrolls only when
                    // the page is taller than that space. The id makes
                    // it stateful, which a scroll container is: its
                    // offset is element state.
                    .child(
                        v_flex()
                            .id("onboarding-body")
                            .debug_selector(|| "onboarding-body".to_string())
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(body),
                    )
                    .child(self.render_footer(cx)),
            )
    }
}

impl WizardView {
    /// The wizard's key press: with no capture armed an Escape asks to
    /// leave (R3, R5), and any other key does nothing. An armed
    /// capture takes every press instead ([`Self::capture_key`], the
    /// Linux road alone).
    fn on_key(&mut self, event: &gpui::KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "linux")]
        if self.summon.capture_armed() {
            self.capture_key(event, cx);
            return;
        }
        if event.keystroke.key == "escape" {
            self.leave(cx);
        }
    }
}

#[cfg(test)]
mod tests;
