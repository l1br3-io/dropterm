// SPDX-License-Identifier: GPL-3.0-only

//! The wizard view's headless pins (onboarding-wizard spec, the
//! spec's testing strategy): the frame is driven over a logged report
//! (PW2), every control reached through its `debug_selector` wrapper,
//! and nothing here presses the seat's commit buttons or the deep
//! link — their rows are the owner's (OW-w1, OW-w6). The capture's
//! arming button is pressed (it writes nothing); the captured chord
//! is not.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use super::*;

/// A context for the wizard's own window, after its first frame:
/// `debug_bounds` and `simulate_click` read and act on the window of
/// the context they are called on.
fn wizard_window(
    window: gpui::WindowHandle<WizardView>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    cx.run_until_parked();
    gpui::VisualTestContext::from_window(window.into(), cx)
}

/// The test's snapshot: the environment decides the walk, the seat,
/// and Check again's gate; the display is empty.
fn snapshot(environment: gs::Environment) -> SummonSnapshot {
    SummonSnapshot {
        environment,
        ..Default::default()
    }
}

/// Opens the wizard over a log of the requests it reports, with a
/// `reread` the caller chooses. The store is absent: on COSMIC the
/// seat still renders (`setup_options` turns it on for `Loaded` and
/// `Absent` alike); off COSMIC nothing but the walk offers itself.
fn opened_with_reread(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
    environment: gs::Environment,
    reread: Rc<dyn Fn() -> SummonSnapshot>,
) -> (
    gpui::WindowHandle<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let logged = Arc::clone(&log);
    let window = cx
        .update(|cx| {
            open_with(
                cx,
                WizardInput {
                    origin,
                    facts,
                    snapshot: snapshot(environment),
                    store: gs::ReadCustom::Absent,
                    reread,
                    // The tests never read the family back; the
                    // terminal's default stands in for the shell's
                    // rendered one.
                    font: "Noto Sans Mono".to_string(),
                },
                move |request, _cx| {
                    logged.lock().expect("requests lock").push(request);
                },
            )
        })
        .expect("the wizard opens headless")
        .0;
    let wizard = wizard_window(window, cx);
    (window, log, wizard)
}

/// [`opened_with_reread`] over the no-find re-read: Check again keeps
/// the ask standing. Tests that need a bound re-read build their own.
fn opened(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
    environment: gs::Environment,
) -> (
    gpui::WindowHandle<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    opened_with_reread(
        cx,
        origin,
        facts,
        environment,
        Rc::new(SummonSnapshot::default),
    )
}

/// Presses the control the selector names.
fn click(wizard: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = wizard
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} rendered no control"));
    wizard.simulate_click(bounds.center(), gpui::Modifiers::default());
}

/// The requests the wizard has reported so far.
fn requests(log: &Arc<Mutex<Vec<Request>>>) -> Vec<Request> {
    log.lock().expect("requests lock").clone()
}

/// The window is gone: its handle no longer updates.
fn gone(window: &gpui::WindowHandle<WizardView>, cx: &mut gpui::TestAppContext) -> bool {
    cx.update(|cx| window.update(cx, |_, _, _| ()).is_err())
}

#[gpui::test]
fn the_first_run_footer_offers_skip_with_neither_back_nor_close(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_window, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    assert!(
        wizard.debug_bounds("onboarding-forward").is_some(),
        "Skip renders on first run"
    );
    assert!(
        wizard.debug_bounds("onboarding-back").is_none(),
        "no Back on the first page"
    );
    assert!(
        wizard.debug_bounds("onboarding-close").is_none(),
        "no Close button on first run: the title bar's close and Escape leave"
    );
    assert!(
        wizard.debug_bounds("onboarding-finish").is_none(),
        "no Finish on a question page"
    );
}

#[gpui::test]
fn skip_settles_the_page_and_shows_the_final_page(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingDismissed(true))],
        "Skip settles the page with its one write"
    );
    // The walk's second question page: Skip settles it too, and the
    // final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the settled pages"
    );
    assert!(
        wizard.debug_bounds("onboarding-back").is_some(),
        "Back is offered from the final page on"
    );
    assert!(
        wizard.debug_bounds("onboarding-finish").is_some(),
        "Finish stands in the forward button's place"
    );
}

#[gpui::test]
fn the_final_page_offers_back_and_finish(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_window, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-back").is_some()
            && wizard.debug_bounds("onboarding-finish").is_some(),
        "the final page offers Back and Finish and no forward button"
    );
    assert!(
        wizard.debug_bounds("onboarding-forward").is_none(),
        "no forward button on the final page"
    );
}

#[gpui::test]
fn back_returns_to_the_page_and_reports_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    let after_skip = requests(&log).len();
    click(&mut wizard, "onboarding-back");
    cx.run_until_parked();
    assert_eq!(requests(&log).len(), after_skip, "back reports nothing");
    assert!(
        wizard.debug_bounds("onboarding-final").is_none(),
        "the ask page stands again"
    );
    assert!(
        wizard.debug_bounds("onboarding-forward").is_some(),
        "the forward button stands again"
    );
}

#[gpui::test]
fn the_replay_footer_offers_next_and_close(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_window, _log, mut wizard) =
        opened(cx, Origin::Replay, Facts::default(), gs::Environment::Other);
    assert!(
        wizard.debug_bounds("onboarding-forward").is_some(),
        "Next renders in replay"
    );
    assert!(
        wizard.debug_bounds("onboarding-close").is_some(),
        "Close renders in replay"
    );
    assert!(
        wizard.debug_bounds("onboarding-back").is_none(),
        "no Back on the first page"
    );
}

#[gpui::test]
fn the_summon_only_footer_offers_close_alone(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_window, _log, mut wizard) = opened(
        cx,
        Origin::SummonKey,
        Facts::default(),
        gs::Environment::Other,
    );
    assert!(
        wizard.debug_bounds("onboarding-close").is_some(),
        "Close renders in the summon-only origin"
    );
    assert!(
        wizard.debug_bounds("onboarding-forward").is_none(),
        "no forward button in the summon-only origin"
    );
    assert!(
        wizard.debug_bounds("onboarding-back").is_none(),
        "no Back in the summon-only origin"
    );
    assert!(
        wizard.debug_bounds("onboarding-finish").is_none(),
        "no Finish in the summon-only origin"
    );
}

#[gpui::test]
fn the_compositors_close_gesture_closes_and_reports_nothing(cx: &mut gpui::TestAppContext) {
    // The test platform's `simulate_close` runs a window's
    // should-close hook and nothing else: `false` means the view arms
    // none, so nothing in it answers the close, and the compositor's
    // own close simply removes the window (R5, R6).
    cx.update(gpui_component::init);
    let (_window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    let hooked = wizard.simulate_close();
    assert!(!hooked, "the view arms no close hook");
    assert_eq!(requests(&log), vec![], "no request is reported");
}

#[gpui::test]
fn escape_closes_the_window_and_reports_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    wizard.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(requests(&log), vec![], "no request is reported");
    assert!(gone(&window, cx), "Escape closed the window");
}

#[gpui::test]
fn finish_closes_the_window_and_reports_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-finish");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::OnboardingDismissed(true)),
            Request::Write(PlannedWrite::OnboardingAutocompleteSettled(true)),
        ],
        "only the walk's two Skips' writes stand"
    );
    assert!(gone(&window, cx), "Finish closed the window");
}

#[gpui::test]
fn check_again_finding_a_chord_shows_the_inline_line_and_no_second_page(
    cx: &mut gpui::TestAppContext,
) {
    // The re-read answers a bound store: the chord settles the page
    // inline (R8) — one line on the same page, the flag's write and
    // the Global row's snapshot reported in that order, and no second
    // page anywhere.
    cx.update(gpui_component::init);
    let found = SummonSnapshot {
        environment: gs::Environment::Cosmic,
        display: vec!["F12".to_string()],
        ..Default::default()
    };
    let expected = found.clone();
    let (_window, log, mut wizard) = opened_with_reread(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Cosmic,
        Rc::new(move || expected.clone()),
    );
    click(&mut wizard, "onboarding-check-again");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::OnboardingDismissed(true)),
            Request::Summon(found),
        ],
        "the flag's write, then the Global row's snapshot"
    );
    assert!(
        wizard.debug_bounds("onboarding-confirmed").is_some(),
        "the inline line renders on the same page"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_none(),
        "no second page exists for the confirmation"
    );
}

#[gpui::test]
fn check_again_finding_nothing_keeps_the_ask_with_the_not_found_line(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_window, log, mut wizard) = opened_with_reread(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Cosmic,
        Rc::new(SummonSnapshot::default),
    );
    click(&mut wizard, "onboarding-check-again");
    cx.run_until_parked();
    // The re-read's adoption is kept behavior: every press refreshes
    // the Global row's snapshot, found or not, exactly as the flow it
    // replaced did.
    assert_eq!(
        requests(&log),
        vec![Request::Summon(SummonSnapshot::default())],
        "nothing found adopts the fresh snapshot and writes nothing"
    );
    assert!(
        wizard.debug_bounds("onboarding-not-found").is_some(),
        "the not-found line stands under the walk"
    );
    assert!(
        wizard.debug_bounds("onboarding-confirmed").is_none(),
        "no inline line without a chord"
    );
}

#[gpui::test]
fn escape_with_the_capture_armed_cancels_the_capture_and_the_window_stays(
    cx: &mut gpui::TestAppContext,
) {
    // COSMIC with an absent store: the seat renders (`setup_options`
    // turns the arm on for `Loaded` and `Absent` alike). The arming
    // button writes nothing, so the press is allowed; the commit
    // buttons never are (the standing rule).
    cx.update(gpui_component::init);
    let (window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Cosmic,
    );
    click(&mut wizard, "onboarding-choose-key");
    cx.run_until_parked();
    wizard.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(requests(&log), vec![], "the cancel reports nothing");
    assert!(
        !gone(&window, cx),
        "the capture cancels and the window stays"
    );
    wizard.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(gone(&window, cx), "the second Escape closes the window");
}

#[test]
fn the_window_carries_a_title_bar_named_set_up() {
    let title = window_options()
        .titlebar
        .and_then(|bar| bar.title)
        .expect("the window carries a title bar");
    assert_eq!(&*title, "Set up - DropTerm", "the title names the window");
}

#[gpui::test]
fn the_indicator_renders_and_a_click_on_it_navigates_nowhere(cx: &mut gpui::TestAppContext) {
    // Criterion 11: the indicator reports position and never
    // navigates — the Kit's Stepper is built disabled, so no item
    // carries a working click handler (the chunk's mechanism facts:
    // the Stepper installs on_click on every item otherwise).
    cx.update(gpui_component::init);
    let (_window, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    assert!(
        wizard.debug_bounds("onboarding-indicator").is_some(),
        "the indicator renders on the summon page"
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    let bounds = wizard
        .debug_bounds("onboarding-indicator")
        .expect("the indicator still renders on the final page");
    wizard.simulate_click(bounds.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some()
            && wizard.debug_bounds("onboarding-finish").is_some(),
        "the click navigates nowhere"
    );
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::OnboardingDismissed(true)),
            Request::Write(PlannedWrite::OnboardingAutocompleteSettled(true)),
        ],
        "the click writes nothing"
    );
}

#[gpui::test]
fn the_final_page_renders_each_outcome_line(cx: &mut gpui::TestAppContext) {
    // Criterion 10's view half: the lines the model computes actually
    // render — the loop cannot silently render zero of them.
    cx.update(gpui_component::init);
    let (_window, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-outcome-0").is_some(),
        "the final page renders the summon page's outcome line"
    );
}

#[gpui::test]
fn no_indicator_renders_in_the_summon_only_origin(cx: &mut gpui::TestAppContext) {
    // PW4: one item reports nothing, so the summon-only origin
    // renders no indicator at all.
    cx.update(gpui_component::init);
    let (_window, _log, mut wizard) = opened(
        cx,
        Origin::SummonKey,
        Facts::default(),
        gs::Environment::Other,
    );
    assert!(
        wizard.debug_bounds("onboarding-indicator").is_none(),
        "no indicator in the summon-only origin"
    );
}

#[gpui::test]
fn ive_set_the_key_renders_on_every_desktop(cx: &mut gpui::TestAppContext) {
    // R7: the summon page is answered on every desktop — the button
    // sits outside the COSMIC gate, beside Check again on COSMIC and
    // alone under the walk everywhere else.
    cx.update(gpui_component::init);
    for environment in [gs::Environment::Cosmic, gs::Environment::Other] {
        let (_window, _log, mut wizard) =
            opened(cx, Origin::FirstRun, Facts::default(), environment);
        assert!(
            wizard.debug_bounds("onboarding-set-key").is_some(),
            "I've set the key renders on {environment:?}"
        );
    }
}

#[gpui::test]
fn ive_set_the_key_settles_the_page_and_advances(cx: &mut gpui::TestAppContext) {
    // The press takes the user's word: it reads nothing (R7) — the
    // re-read closure below panics if it is ever called — settles the
    // page with its one write, and advances.
    cx.update(gpui_component::init);
    let reread =
        Rc::new(|| -> SummonSnapshot { panic!("the press must not read the shortcut store") })
            as Rc<dyn Fn() -> SummonSnapshot>;
    let (_window, log, mut wizard) = opened_with_reread(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
        reread,
    );
    click(&mut wizard, "onboarding-set-key");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingDismissed(true))],
        "the press settles the page with its one write"
    );
    // The walk continues on the suggestions page; Skip settles it and
    // the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the walk"
    );
}

/// [`opened`] plus the view's entity, for pins that offer a page to
/// the standing session (the shell's action path). The window handle
/// is not returned: the pins drive the wizard through the context.
fn opened_with_view(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
    environment: gs::Environment,
) -> (
    Entity<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let logged = Arc::clone(&log);
    let (window, view) = cx
        .update(|cx| {
            open_with(
                cx,
                WizardInput {
                    origin,
                    facts,
                    snapshot: snapshot(environment),
                    store: gs::ReadCustom::Absent,
                    reread: Rc::new(SummonSnapshot::default),
                    font: "Noto Sans Mono".to_string(),
                },
                move |request, _cx| {
                    logged.lock().expect("requests lock").push(request);
                },
            )
        })
        .expect("the wizard opens headless");
    let wizard = wizard_window(window, cx);
    (view, log, wizard)
}

#[gpui::test]
fn the_extension_page_renders_turn_on(cx: &mut gpui::TestAppContext) {
    // R2: the page exists only where the Shell said askable — the
    // facts below are that word.
    cx.update(gpui_component::init);
    let facts = Facts {
        extension_askable: true,
        ..Facts::default()
    };
    let (_window, _log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page renders its one press"
    );
}

#[gpui::test]
fn turn_on_settles_the_page_and_advances(cx: &mut gpui::TestAppContext) {
    // R4: the press settles the page with the flag's write, reports
    // the switch-on, and advances to the final page. The session
    // walks the extension page alone: the summon page settled on an
    // earlier run.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        extension_askable: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-extension-turn-on");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::GnomeExtensionAsked(true)),
            Request::SwitchExtensionOn,
        ],
        "the flag's write, then the switch-on"
    );
    // The walk continues on the suggestions page; Skip settles it and
    // the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the walk"
    );
}

#[gpui::test]
fn skip_on_the_extension_page_reports_the_flag_alone(cx: &mut gpui::TestAppContext) {
    // R4: Skip is the footer's forward button; it settles the page and
    // calls nothing.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        extension_askable: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::GnomeExtensionAsked(true))],
        "Skip writes the flag and switches nothing on"
    );
    // The walk continues on the suggestions page; Skip settles it and
    // the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the walk"
    );
}

#[gpui::test]
fn the_suggestions_page_renders_turn_on_suggestions_and_the_example(cx: &mut gpui::TestAppContext) {
    // The page's face (onboarding-autocomplete): the title, the body,
    // one static example line — `git che` with its dim `ckout` — and
    // **Turn on suggestions**, the page's one completing press.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        ..Facts::default()
    };
    let (_window, _log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    assert!(
        wizard.debug_bounds("onboarding-example").is_some(),
        "the example line renders"
    );
    assert!(
        wizard
            .debug_bounds("onboarding-suggestions-turn-on")
            .is_some(),
        "Turn on suggestions renders"
    );
}

#[gpui::test]
fn turn_on_suggestions_writes_the_mode_then_the_flag_and_advances(cx: &mut gpui::TestAppContext) {
    // R4: the completing press's contract — the page's own write (the
    // global mode), then the flag its answer settles, then the
    // advance to the final page.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-suggestions-turn-on");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::InputMode(
                dropterm::core::config::InputMode::Rich
            )),
            Request::Write(PlannedWrite::OnboardingAutocompleteSettled(true)),
        ],
        "the mode's write, then the flag's, in that order"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the press advances to the final page"
    );
}

#[gpui::test]
fn skip_on_the_suggestions_page_writes_the_flag_and_not_the_mode(cx: &mut gpui::TestAppContext) {
    // R7: Skip is the footer's forward button; it settles the page's
    // question alone — the mode is untouched, nothing changes without
    // a press on Turn on.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingAutocompleteSettled(
            true
        ))],
        "the flag's write alone"
    );
}

#[gpui::test]
fn the_replay_page_says_suggestions_are_on_and_renders_no_button(cx: &mut gpui::TestAppContext) {
    // R8: "Run setup again" shows the page while the mode is already
    // on — one line says so, and no Turn on button renders: a control
    // that cannot act does not render.
    cx.update(gpui_component::init);
    let facts = Facts {
        suggestions_on: true,
        suggestions_settled: true,
        ..Facts::default()
    };
    let (_window, _log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-suggestions-on").is_some(),
        "the on line renders"
    );
    assert!(
        wizard
            .debug_bounds("onboarding-suggestions-turn-on")
            .is_none(),
        "no Turn on button while the mode is already on"
    );
}

#[gpui::test]
fn next_on_the_replay_page_while_already_on_writes_the_flag(cx: &mut gpui::TestAppContext) {
    // Assumption 9: Next on the replay page while the mode is on
    // writes the flag — the page is then settled, and the write
    // changes nothing a cold boot does not already skip.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        suggestions_on: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
    // Next over the settled-earlier summon page answers no write
    // (PW1); Next on the suggestions page settles its question.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingAutocompleteSettled(
            true
        ))],
        "the flag's write, and no mode write"
    );
}

#[gpui::test]
fn back_after_turn_on_renders_no_button(cx: &mut gpui::TestAppContext) {
    // The Never list's letter: no Turn on button while the mode is
    // already on — including the instant after this session's own
    // press. Back from the final page shows the answered page saying
    // so, with no button; Next there writes nothing (PW1).
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-suggestions-turn-on");
    cx.run_until_parked();
    assert_eq!(requests(&log).len(), 2, "the press's two writes stand");
    click(&mut wizard, "onboarding-back");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-suggestions-on").is_some(),
        "the answered page says the mode is on"
    );
    assert!(
        wizard
            .debug_bounds("onboarding-suggestions-turn-on")
            .is_none(),
        "no Turn on button while the mode is already on"
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log).len(),
        2,
        "Next over the answered page writes nothing (PW1)"
    );
}

#[gpui::test]
fn a_page_joining_a_standing_wizard_shows_the_page(cx: &mut gpui::TestAppContext) {
    // R6: the answer that lands on the final page joins the page
    // before it and shows it — the page is current and its forward
    // button renders. (The indicator's three items are the model's
    // pin.)
    cx.update(gpui_component::init);
    let (view, _log, mut wizard) = opened_with_view(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the wizard stands on the final page"
    );
    let joined = cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.offer(Page::GnomeExtension, Facts::default(), cx)
        })
    });
    assert!(joined, "the page joins");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page is current"
    );
    assert!(
        wizard.debug_bounds("onboarding-forward").is_some(),
        "its forward button renders"
    );
}

#[gpui::test]
fn an_offer_landing_on_an_earlier_page_joins_without_moving_the_cursor(
    cx: &mut gpui::TestAppContext,
) {
    // R6: the page joins after the summon page, which stays current.
    cx.update(gpui_component::init);
    let (view, _log, mut wizard) = opened_with_view(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    let joined = cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.offer(Page::GnomeExtension, Facts::default(), cx)
        })
    });
    assert!(joined, "the page joins");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-set-key").is_some(),
        "the summon page stays current"
    );
    assert!(
        wizard
            .debug_bounds("onboarding-extension-turn-on")
            .is_none(),
        "the extension page is not current"
    );
}

#[gpui::test]
fn turn_on_over_a_settled_page_calls_the_seam_and_writes_no_flag(cx: &mut gpui::TestAppContext) {
    // PW1: a page settled on an earlier run is never rewritten; the
    // press still calls the seam — "run it again" means run it. Both
    // pages stand settled-earlier, so neither forward writes.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        extension_askable: true,
        extension_settled: true,
        ..Facts::default()
    };
    let (_window, log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-extension-turn-on");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::SwitchExtensionOn],
        "the seam is called and the flag is not written"
    );
}

#[gpui::test]
fn the_extension_page_offers_turn_on_in_replay_while_the_flag_is_set(
    cx: &mut gpui::TestAppContext,
) {
    // What "Run setup again shows it" means headless (OE-w2): the
    // walk holds the page settled-earlier, and Turn on renders there —
    // the flag never hides a page the origin asks for on purpose.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        extension_askable: true,
        extension_settled: true,
        ..Facts::default()
    };
    let (_window, _log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "Turn on renders over the settled page"
    );
}

#[gpui::test]
fn ive_set_the_key_in_the_summon_only_origin_closes_the_window(cx: &mut gpui::TestAppContext) {
    // PW5: no page follows and that origin has no final page, so the
    // press closes the window.
    cx.update(gpui_component::init);
    let (window, log, mut wizard) = opened(
        cx,
        Origin::SummonKey,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-set-key");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingDismissed(true))],
        "the press settles the page"
    );
    assert!(gone(&window, cx), "the window closes");
}
