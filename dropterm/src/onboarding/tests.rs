// SPDX-License-Identifier: GPL-3.0-only

//! The wizard view's headless pins (onboarding-wizard spec, the
//! spec's testing strategy): the frame is driven over a logged report
//! (PW2), every control reached through its `debug_selector` wrapper,
//! and nothing here presses the seat's commit buttons or the deep
//! link — their rows are the owner's (OW-w1, OW-w6). The capture's
//! arming button is pressed (it writes nothing); the captured chord
//! is not.
//!
//! The view is a popup (onboarding-popup spec): the rig hosts it in a
//! test window the way the shell's popup layer does (POP6), and "the
//! wizard is gone" is a `Request::Close` in the log.
//!
//! Two roads run through one view. The summon page's pins stand on
//! the Linux road (`SummonRoadInput::Linux`) and compile on Linux
//! alone, where the page exists. The desktop walk macOS and Windows
//! take stands on `SummonRoadInput::None` and compiles and runs on
//! every target (desktop-onboarding).

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use super::*;

/// Hosts `wizard` in a test window of the given height and the old
/// window's width, and answers the window's context: `debug_bounds`
/// and `simulate_click` read and act on the window of the context they
/// are called on. The window roots in the Kit's [`gpui_component::Root`]
/// — the shell's own window root — because the Kit's Tab traversal
/// lives there; a bare host cannot walk the pages' buttons.
fn wizard_window(
    wizard: Entity<WizardView>,
    height: f32,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(540.), gpui::px(height)),
                })),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| gpui_component::Root::new(wizard, window, cx)),
        )
        .expect("the wizard window opens")
    });
    gpui::VisualTestContext::from_window(window.into(), cx)
}

/// The test's snapshot: the environment decides the walk, the seat,
/// and Check again's gate; the display is empty.
#[cfg(target_os = "linux")]
fn snapshot(environment: gs::Environment) -> SummonSnapshot {
    SummonSnapshot {
        environment,
        ..Default::default()
    }
}

/// Opens the wizard over any input, logging the requests it reports
/// and hosting it in a window of the given height: the one place the
/// log and the host are built, so every opener below shares them.
fn opened_input(
    cx: &mut gpui::TestAppContext,
    input: WizardInput,
    height: f32,
) -> (
    Entity<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let logged = Arc::clone(&log);
    let view = cx.update(|cx| {
        open_with(cx, input, move |request, _cx| {
            logged.lock().expect("requests lock").push(request);
        })
    });
    let wizard = wizard_window(view.clone(), height, cx);
    (view, log, wizard)
}

/// The guide's opener for every page but the plugins page's own pins:
/// it panics if pressed, since only [`opened_with_plugins`] hands the
/// page a real recorder, and no test may open a browser
/// (onboarding-plugins POPL7).
fn unpressed_guide() -> Rc<dyn Fn(&str)> {
    Rc::new(|_: &str| panic!("only the plugins page's pins press the guide"))
}

/// Opens the wizard over a log of the requests it reports, hosted in a
/// window of the given height, with a `reread` the caller chooses. The
/// store is absent: on COSMIC the seat still renders (`setup_options`
/// turns it on for `Loaded` and `Absent` alike); off COSMIC nothing
/// but the walk offers itself. The plugins page's two injections are
/// placeholders a walk through that page never presses; the page's own
/// pins open through [`opened_with_plugins`].
#[cfg(target_os = "linux")]
fn opened_sized(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
    environment: gs::Environment,
    reread: Rc<dyn Fn() -> SummonSnapshot>,
    height: f32,
) -> (
    Entity<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    opened_input(
        cx,
        WizardInput {
            origin,
            facts,
            summon: SummonRoadInput::Linux {
                snapshot: snapshot(environment),
                store: gs::ReadCustom::Absent,
                reread,
            },
            // The tests never read the family back; the
            // terminal's default stands in for the shell's
            // rendered one.
            font: "Noto Sans Mono".to_string(),
            plugins_dir: "~/.local/share/dropterm/plugins".to_string(),
            open_guide: unpressed_guide(),
        },
        height,
    )
}

/// [`opened`] for the plugins page (onboarding-plugins R7, R8): the
/// folder the page prints and the guide's opener, both the caller's,
/// so a press is observed without a browser. Off COSMIC, over the
/// no-find re-read.
#[cfg(target_os = "linux")]
fn opened_with_plugins(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
    plugins_dir: &str,
    open_guide: Rc<dyn Fn(&str)>,
) -> (
    Entity<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    opened_input(
        cx,
        WizardInput {
            origin,
            facts,
            summon: SummonRoadInput::Linux {
                snapshot: snapshot(gs::Environment::Other),
                store: gs::ReadCustom::Absent,
                reread: Rc::new(SummonSnapshot::default),
            },
            font: "Noto Sans Mono".to_string(),
            plugins_dir: plugins_dir.to_string(),
            open_guide,
        },
        // 576: the old 560 plus the 16 px the wizard's 24 px air
        // added, so the plugins page keeps every row above the body's
        // fold (inner-popup-padding).
        576.,
    )
}

/// [`opened_sized`] over the no-find re-read, in a window the old
/// window's height: Check again keeps the ask standing, and every page
/// fits as it did there. Tests that need a bound re-read build their
/// own.
#[cfg(target_os = "linux")]
fn opened(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
    environment: gs::Environment,
) -> (
    Entity<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    opened_sized(
        cx,
        origin,
        facts,
        environment,
        Rc::new(SummonSnapshot::default),
        560.,
    )
}

/// The facts of a macOS or Windows session (desktop-onboarding): no
/// summon page, because the platform registers its own global summon
/// key, no extension page, and the login page askable, with the
/// entry's state the caller's.
fn desktop_facts(start_at_login_on: bool) -> Facts {
    Facts {
        summon_askable: false,
        start_at_login_askable: true,
        start_at_login_on,
        ..Facts::default()
    }
}

/// Opens the wizard the way macOS and Windows do: no summon road, so
/// the walk never reaches the summon page, over a log of the requests
/// it reports, in a window the old window's height. The plugins
/// page's two injections are placeholders a walk through that page
/// never presses.
fn opened_without_a_summon_road(
    cx: &mut gpui::TestAppContext,
    origin: Origin,
    facts: Facts,
) -> (
    Entity<WizardView>,
    Arc<Mutex<Vec<Request>>>,
    gpui::VisualTestContext,
) {
    opened_input(
        cx,
        WizardInput {
            origin,
            facts,
            summon: SummonRoadInput::None,
            font: "Noto Sans Mono".to_string(),
            plugins_dir: "~/.local/share/dropterm/plugins".to_string(),
            open_guide: unpressed_guide(),
        },
        560.,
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

/// The wizard asked to leave: the log holds a `Close`.
fn closed(log: &Arc<Mutex<Vec<Request>>>) -> bool {
    requests(log).contains(&Request::Close)
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_keyboard_claim_is_a_first_paint_not_a_per_frame_steal(cx: &mut gpui::TestAppContext) {
    // POP4's claim is a first-paint repair (the tray card's pattern),
    // not a per-frame re-claim: every page's Kit buttons carry focus
    // handles of their own, and a per-frame claim reverted Tab the
    // instant it reached one — the buttons were mouse-only while the
    // claim stood.
    cx.update(gpui_component::init);
    let (view, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    wizard.update(|window, cx| {
        assert!(
            view.read(cx).focus.is_focused(window),
            "the first paint takes the keyboard"
        );
    });
    // Tab reaches a footer button; the next frame must not steal it
    // back.
    wizard.simulate_keystrokes("tab");
    wizard.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(
            !view.read(cx).focus.is_focused(window),
            "the claim is once: a button keeps focus across the next frame"
        );
    });
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_first_run_footer_offers_skip_with_neither_back_nor_close(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, _log, mut wizard) = opened(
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
        "no Close button on first run: the header's close and Escape leave"
    );
    assert!(
        wizard.debug_bounds("onboarding-finish").is_none(),
        "no Finish on a question page"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn skip_settles_the_page_and_shows_the_final_page(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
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
    // The walk's second and third question pages: Skip settles them
    // too, and the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_final_page_offers_back_and_finish(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn back_returns_to_the_page_and_reports_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_replay_footer_offers_next_and_close(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, _log, mut wizard) =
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_summon_only_footer_offers_close_alone(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, _log, mut wizard) = opened(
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_headers_close_reports_close_and_nothing_else(cx: &mut gpui::TestAppContext) {
    // The header's close is the leave door the title bar's was
    // (onboarding-popup spec, R2, R3): one request, `Close`, and no
    // write before it, so the page stays owed.
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-header-close");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Close],
        "the header's close reports Close and nothing else"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn escape_reports_close_and_nothing_else(cx: &mut gpui::TestAppContext) {
    // R3: Escape with no capture armed leaves the wizard and writes
    // nothing.
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    wizard.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Close],
        "Escape reports Close and nothing else"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn finish_reports_the_walks_writes_then_close(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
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
            Request::Write(PlannedWrite::OnboardingPluginsSettled(true)),
            Request::Close,
        ],
        "the walk's three Skips' writes stand, then Close: Finish writes nothing of its own"
    );
}

#[cfg(target_os = "linux")]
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
    let (_view, log, mut wizard) = opened_sized(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Cosmic,
        Rc::new(move || expected.clone()),
        560.,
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn check_again_finding_nothing_keeps_the_ask_with_the_not_found_line(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened_sized(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Cosmic,
        Rc::new(SummonSnapshot::default),
        560.,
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn escape_with_the_capture_armed_reports_nothing_and_the_wizard_stays(
    cx: &mut gpui::TestAppContext,
) {
    // COSMIC with an absent store: the seat renders (`setup_options`
    // turns the arm on for `Loaded` and `Absent` alike). The arming
    // button writes nothing, so the press is allowed; the commit
    // buttons never are (the standing rule). The first Escape cancels
    // the capture alone (the keyboard page's own behavior), and the
    // view stays usable: Skip still settles the page. The second
    // Escape, with nothing armed, asks to leave (R3).
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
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
    assert!(!closed(&log), "the capture cancels and the wizard stays");
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-suggestions-turn-on")
            .is_some(),
        "the view stays usable: Skip still settles the page and the walk stands on the suggestions page"
    );
    wizard.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::OnboardingDismissed(true)),
            Request::Close,
        ],
        "Skip's one write, then the second Escape's Close"
    );
}

/// The lowest control the page shows, by the selectors every page's
/// controls carry: the body's content reaches down to it.
#[cfg(target_os = "linux")]
fn lowest_control(wizard: &mut gpui::VisualTestContext) -> Option<gpui::Bounds<gpui::Pixels>> {
    [
        "onboarding-open-keyboard",
        "onboarding-check-again",
        "onboarding-set-key",
        "onboarding-choose-key",
        "onboarding-extension-turn-on",
        "onboarding-example",
        "onboarding-suggestions-turn-on",
        "onboarding-suggestions-on",
        "onboarding-confirmed",
        "onboarding-plugins-guide",
    ]
    .into_iter()
    .filter_map(|selector| wizard.debug_bounds(selector))
    .max_by(|a, b| a.bottom().as_f32().total_cmp(&b.bottom().as_f32()))
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_body_scrolls_at_a_short_height_and_not_at_a_tall_one(cx: &mut gpui::TestAppContext) {
    // R7 (onboarding-popup spec, owner ruling 2026-11-30): on a
    // terminal shorter than a page needs, the page body scrolls
    // between the indicator and the footer, and the header, the
    // indicator, and the footer stay where they are; where the page
    // fits, nothing scrolls. The first-run walk on COSMIC is the
    // tallest: its summon page carries the walk, the deep link, the
    // check, and the seat. Measured, not guessed (POP9): every
    // question page's lowest control against the body's bottom edge.
    cx.update(gpui_component::init);
    for height in [384., 540.] {
        let (_view, _log, mut wizard) = opened_sized(
            cx,
            Origin::FirstRun,
            Facts::default(),
            gs::Environment::Cosmic,
            Rc::new(SummonSnapshot::default),
            height,
        );
        cx.run_until_parked();
        let window = wizard.update(|window, _| window.bounds());
        assert_eq!(window.size.height, gpui::px(height), "the host's height");
        let header = wizard
            .debug_bounds("onboarding-header")
            .expect("the header lays");
        let indicator = wizard
            .debug_bounds("onboarding-indicator")
            .expect("the indicator lays");
        let footer = wizard
            .debug_bounds("onboarding-forward")
            .expect("the footer lays");
        let body = wizard
            .debug_bounds("onboarding-body")
            .expect("the body lays");
        assert_eq!(
            header.origin.y,
            gpui::px(0.),
            "the header stays at the top edge at {height} px"
        );
        assert!(
            indicator.origin.y >= header.bottom() && body.origin.y >= indicator.bottom(),
            "the indicator stays between the header and the body at {height} px"
        );
        assert!(
            footer.bottom() <= window.bottom() && body.bottom() <= footer.origin.y,
            "the footer stays at the bottom edge, under the body, at {height} px"
        );
        let scrolls =
            lowest_control(&mut wizard).is_some_and(|control| control.bottom() > body.bottom());
        if height < 540. {
            assert!(
                scrolls,
                "the tallest page overflows the body at {height} px, so the body scrolls:\n\
                 body {body:?}, lowest control {:?}",
                lowest_control(&mut wizard)
            );
        } else {
            assert!(
                !scrolls,
                "the tallest page fits the body at {height} px, so nothing scrolls:\n\
                 body {body:?}, lowest control {:?}",
                lowest_control(&mut wizard)
            );
        }
    }
}

#[test]
fn the_view_opens_no_window_and_declares_no_window_options() {
    // Criterion 1 (onboarding-popup spec): no wizard window exists.
    // The view is a popup the shell mounts, so its source names no
    // window of its own, in either direction.
    let source = include_str!("../onboarding.rs");
    for token in [
        "open_window(",
        "remove_window(",
        "WindowOptions",
        "TitlebarOptions",
    ] {
        assert!(
            !source.contains(token),
            "the wizard view must never open, hold, or close a window of its own; the source names `{token}`"
        );
    }
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_header_reads_set_up_and_offers_a_close_in_every_origin(cx: &mut gpui::TestAppContext) {
    // The header (onboarding-popup spec, R2; assumptions 1 and 2): the
    // title reads "Set up" at the left and the close button stands at
    // the right, in every origin, first run included.
    cx.update(gpui_component::init);
    for origin in [Origin::FirstRun, Origin::Replay, Origin::SummonKey] {
        let (_view, _log, mut wizard) =
            opened(cx, origin, Facts::default(), gs::Environment::Other);
        let header = wizard
            .debug_bounds("onboarding-header")
            .unwrap_or_else(|| panic!("the header renders in {origin:?}"));
        let title = wizard
            .debug_bounds("onboarding-title")
            .unwrap_or_else(|| panic!("the title renders in {origin:?}"));
        let close = wizard
            .debug_bounds("onboarding-header-close")
            .unwrap_or_else(|| panic!("the close button renders in {origin:?}"));
        assert!(
            header.contains(&title.center()) && header.contains(&close.center()),
            "the title and the close sit in the header in {origin:?}"
        );
        assert!(
            title.origin.x < close.origin.x,
            "the title at the header's left, the close at its right, in {origin:?}"
        );
    }
    let source = include_str!("../onboarding.rs");
    let header = source
        .split("fn render_header(")
        .nth(1)
        .expect("the header's builder")
        .split("\n    fn ")
        .next()
        .expect("the builder's own body");
    assert!(
        header.contains(".child(\"Set up\")"),
        "the header's title reads \"Set up\":\n{header}"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_indicator_renders_and_a_click_on_it_navigates_nowhere(cx: &mut gpui::TestAppContext) {
    // Criterion 11: the indicator reports position and never
    // navigates — the Kit's Stepper is built disabled, so no item
    // carries a working click handler (the chunk's mechanism facts:
    // the Stepper installs on_click on every item otherwise).
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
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
            Request::Write(PlannedWrite::OnboardingPluginsSettled(true)),
        ],
        "the click writes nothing"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_final_page_renders_each_outcome_line(cx: &mut gpui::TestAppContext) {
    // Criterion 10's view half: the lines the model computes actually
    // render — the loop cannot silently render zero of them.
    cx.update(gpui_component::init);
    let (_view, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-outcome-0").is_some(),
        "the final page renders the summon page's outcome line"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn no_indicator_renders_in_the_summon_only_origin(cx: &mut gpui::TestAppContext) {
    // PW4: one item reports nothing, so the summon-only origin
    // renders no indicator at all.
    cx.update(gpui_component::init);
    let (_view, _log, mut wizard) = opened(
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn ive_set_the_key_renders_on_every_desktop(cx: &mut gpui::TestAppContext) {
    // R7: the summon page is answered on every desktop — the button
    // sits outside the COSMIC gate, beside Check again on COSMIC and
    // alone under the walk everywhere else.
    cx.update(gpui_component::init);
    for environment in [gs::Environment::Cosmic, gs::Environment::Other] {
        let (_view, _log, mut wizard) = opened(cx, Origin::FirstRun, Facts::default(), environment);
        assert!(
            wizard.debug_bounds("onboarding-set-key").is_some(),
            "I've set the key renders on {environment:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn ive_set_the_key_settles_the_page_and_advances(cx: &mut gpui::TestAppContext) {
    // The press takes the user's word: it reads nothing (R7) — the
    // re-read closure below panics if it is ever called — settles the
    // page with its one write, and advances.
    cx.update(gpui_component::init);
    let reread =
        Rc::new(|| -> SummonSnapshot { panic!("the press must not read the shortcut store") })
            as Rc<dyn Fn() -> SummonSnapshot>;
    let (_view, log, mut wizard) = opened_sized(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
        reread,
        560.,
    );
    click(&mut wizard, "onboarding-set-key");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingDismissed(true))],
        "the press settles the page with its one write"
    );
    // The walk continues on the suggestions page and then the plugins
    // page; Skip settles each, and the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the walk"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_extension_page_renders_turn_on(cx: &mut gpui::TestAppContext) {
    // R2: the page exists only where the Shell said askable — the
    // facts below are that word.
    cx.update(gpui_component::init);
    let facts = Facts {
        extension_askable: true,
        ..Facts::default()
    };
    let (_view, _log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page renders its one press"
    );
}

#[cfg(target_os = "linux")]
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
    let (_view, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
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
    // The walk continues on the suggestions page and then the plugins
    // page; Skip settles each, and the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the walk"
    );
}

#[cfg(target_os = "linux")]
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
    let (_view, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::GnomeExtensionAsked(true))],
        "Skip writes the flag and switches nothing on"
    );
    // The walk continues on the suggestions page and then the plugins
    // page; Skip settles each, and the final page follows the walk.
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the final page follows the walk"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_start_at_login_confirm_writes_the_entry_then_the_flag(cx: &mut gpui::TestAppContext) {
    // The press's contract (windows-hotkey task 6): the entry's flag
    // first, by the seam the model owns, then the settled flag, then
    // the advance to the final page. The switch ships on, so the
    // untouched press writes `true`.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        suggestions_settled: true,
        plugins_settled: true,
        start_at_login_askable: true,
        ..Facts::default()
    };
    let (_view, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-start-at-login-confirm");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::StartAtLogin(true)),
            Request::Write(PlannedWrite::OnboardingStartAtLoginSettled(true)),
        ],
        "the entry's write, then the flag's, in that order"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the press advances to the final page"
    );
}

#[cfg(target_os = "linux")]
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
    let (_view, _log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn turn_on_suggestions_writes_the_mode_then_the_flag_and_advances(cx: &mut gpui::TestAppContext) {
    // R4: the completing press's contract — the page's own write (the
    // global mode), then the flag its answer settles, then the
    // advance to the final page. The plugins page is settled in the
    // fixture, so the walk holds the suggestions page alone and the
    // two writes stay the whole log.
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        plugins_settled: true,
        ..Facts::default()
    };
    let (_view, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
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
    let (_view, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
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
    let (_view, _log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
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
    let (_view, log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn back_after_turn_on_renders_no_button(cx: &mut gpui::TestAppContext) {
    // The Never list's letter: no Turn on button while the mode is
    // already on — including the instant after this session's own
    // press. Back from the next page (the plugins page) shows the
    // answered page saying so, with no button; Next there writes
    // nothing (PW1).
    cx.update(gpui_component::init);
    let facts = Facts {
        summon_settled: true,
        ..Facts::default()
    };
    let (_view, log, mut wizard) = opened(cx, Origin::FirstRun, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn a_page_joining_a_standing_wizard_shows_the_page(cx: &mut gpui::TestAppContext) {
    // R6: the answer that lands on the final page joins the page
    // before it and shows it — the page is current and its forward
    // button renders. (The indicator's four items are the model's
    // pin.)
    cx.update(gpui_component::init);
    let (view, _log, mut wizard) = opened(
        cx,
        Origin::FirstRun,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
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

#[cfg(target_os = "linux")]
#[gpui::test]
fn an_offer_landing_on_an_earlier_page_joins_without_moving_the_cursor(
    cx: &mut gpui::TestAppContext,
) {
    // R6: the page joins after the summon page, which stays current.
    cx.update(gpui_component::init);
    let (view, _log, mut wizard) = opened(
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

#[cfg(target_os = "linux")]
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
    let (_view, log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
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

#[cfg(target_os = "linux")]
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
    let (_view, _log, mut wizard) = opened(cx, Origin::Replay, facts, gs::Environment::Other);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "Turn on renders over the settled page"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn ive_set_the_key_in_the_summon_only_origin_writes_once_then_reports_close(
    cx: &mut gpui::TestAppContext,
) {
    // PW5: no page follows and that origin has no final page, so the
    // press settles the page with its one write and asks to leave.
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened(
        cx,
        Origin::SummonKey,
        Facts::default(),
        gs::Environment::Other,
    );
    click(&mut wizard, "onboarding-set-key");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::OnboardingDismissed(true)),
            Request::Close,
        ],
        "the press settles the page, then reports Close"
    );
}

/// The facts that make the plugins page a first run's only owed page:
/// the summon and suggestions pages settled on earlier runs, the
/// extension not askable, the plugins flag false.
fn plugins_page_alone() -> Facts {
    Facts {
        summon_settled: true,
        suggestions_settled: true,
        ..Facts::default()
    }
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_plugins_page_renders_its_copy_the_folder_and_the_guide_button_with_no_completing_button(
    cx: &mut gpui::TestAppContext,
) {
    // onboarding-plugins R3, R7, R8 (2026-12-01; POPL8): the page is a
    // heads-up. It prints the folder it was handed in the terminal's
    // family, says a plugin runs with full access, and offers the
    // guide — and no completing button: the footer's forward button is
    // its only answer. Every row sits in the body.
    cx.update(gpui_component::init);
    let (view, _log, mut wizard) = opened_with_plugins(
        cx,
        Origin::FirstRun,
        plugins_page_alone(),
        "~/.local/share/dropterm/plugins",
        Rc::new(|_: &str| {}),
    );
    cx.update(|cx| {
        assert_eq!(
            view.read(cx).plugins_dir(),
            "~/.local/share/dropterm/plugins",
            "the page holds the folder it was handed"
        );
    });
    let body = wizard
        .debug_bounds("onboarding-body")
        .expect("the body lays");
    for row in [
        "onboarding-plugins-title",
        "onboarding-plugins-body",
        "onboarding-plugins-dir",
        "onboarding-plugins-trust",
        "onboarding-plugins-guide",
    ] {
        let bounds = wizard
            .debug_bounds(row)
            .unwrap_or_else(|| panic!("{row} renders"));
        assert!(
            body.contains(&bounds.center()),
            "{row} sits in the body: {bounds:?} in {body:?}"
        );
    }
    for completing in [
        "onboarding-set-key",
        "onboarding-extension-turn-on",
        "onboarding-suggestions-turn-on",
        "onboarding-use-f12",
    ] {
        assert!(
            wizard.debug_bounds(completing).is_none(),
            "no completing button on the plugins page: {completing}"
        );
    }
    // The copy (POPL6): the test platform reads bounds, not text, so
    // the source is where the words are pinned.
    let source = include_str!("../onboarding.rs");
    let page = source
        .split("fn render_plugins(")
        .nth(1)
        .expect("the page's builder")
        .split("\n    fn ")
        .next()
        .expect("the builder's own body");
    for words in [
        "Plugins: small scripts that extend DropTerm",
        "A plugin is a small script, written in Lua",
        "chip in the chips band",
        "A plugin runs with the same access as you",
        "Read the plugin guide",
    ] {
        assert!(page.contains(words), "the page says {words:?}:\n{page}");
    }
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn skip_on_the_plugins_page_writes_the_flag_and_shows_the_final_page(
    cx: &mut gpui::TestAppContext,
) {
    // onboarding-plugins R9 (2026-12-01): the footer's Skip is the
    // page's only answer. It writes the flag and advances to "You're
    // set", which lists the page.
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) = opened_with_plugins(
        cx,
        Origin::FirstRun,
        plugins_page_alone(),
        "~/plugins",
        Rc::new(|_: &str| {}),
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_none(),
        "the walk stands on the plugins page"
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingPluginsSettled(true))],
        "Skip writes the flag, and nothing else"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_some()
            && wizard.debug_bounds("onboarding-outcome-0").is_some(),
        "the final page follows, with its outcome line"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_guide_button_calls_the_opener_once_writes_nothing_and_stays_on_the_page(
    cx: &mut gpui::TestAppContext,
) {
    // onboarding-plugins R8 (2026-12-01; POPL7): the guide button opens
    // the online guide through the injected opener — once, with the
    // guide's URL — and writes nothing, answers nothing, and leaves
    // the page standing. The opener is a recorder: no test opens a
    // browser.
    cx.update(gpui_component::init);
    let opened = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&opened);
    let (_view, log, mut wizard) = opened_with_plugins(
        cx,
        Origin::FirstRun,
        plugins_page_alone(),
        "~/plugins",
        Rc::new(move |url: &str| {
            recorder.lock().expect("opener lock").push(url.to_string());
        }),
    );
    click(&mut wizard, "onboarding-plugins-guide");
    cx.run_until_parked();
    assert_eq!(
        *opened.lock().expect("opener lock"),
        vec!["https://l1br3-io.github.io/dropterm/docs/plugins/"],
        "the opener ran once, with the guide's URL"
    );
    assert!(
        requests(&log).is_empty(),
        "the press writes nothing and reports nothing"
    );
    assert!(
        wizard.debug_bounds("onboarding-plugins-dir").is_some()
            && wizard.debug_bounds("onboarding-forward").is_some(),
        "the wizard stays on the plugins page"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn leaving_from_the_plugins_page_writes_nothing(cx: &mut gpui::TestAppContext) {
    // onboarding-plugins criterion 4 (2026-12-01): only the footer's
    // forward button writes. The header's close and Escape on a first
    // run, and the footer's Close in replay, each report `Close` alone
    // — the flag stays unset and the page stays owed.
    cx.update(gpui_component::init);
    for door in ["onboarding-header-close", "onboarding-close"] {
        let origin = if door == "onboarding-close" {
            // The footer's Close stands in the Settings origins only.
            Origin::Replay
        } else {
            Origin::FirstRun
        };
        let (_view, log, mut wizard) = opened_with_plugins(
            cx,
            origin,
            plugins_page_alone(),
            "~/plugins",
            Rc::new(|_: &str| {}),
        );
        if origin == Origin::Replay {
            // Next over the two settled pages reaches the plugins page.
            for _ in 0..2 {
                click(&mut wizard, "onboarding-forward");
            }
            cx.run_until_parked();
        }
        assert!(
            wizard.debug_bounds("onboarding-plugins-dir").is_some(),
            "{origin:?} stands on the plugins page"
        );
        assert!(
            requests(&log).is_empty(),
            "nothing was written reaching the page in {origin:?}"
        );
        click(&mut wizard, door);
        cx.run_until_parked();
        assert_eq!(requests(&log), vec![Request::Close], "{door} in {origin:?}");
    }

    let (_view, log, mut wizard) = opened_with_plugins(
        cx,
        Origin::FirstRun,
        plugins_page_alone(),
        "~/plugins",
        Rc::new(|_: &str| {}),
    );
    wizard.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Close],
        "Escape on a first run"
    );
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_plugins_page_in_replay_offers_next_and_back_returns_without_writing(
    cx: &mut gpui::TestAppContext,
) {
    // onboarding-plugins R9 and assumption 7 (2026-12-01): replay shows
    // the page as first run does, with Next and Back. Back returns to
    // the suggestions page and writes nothing; Next with the page open
    // writes the flag and reaches "You're set", and over a page settled
    // on an earlier run it writes nothing (PW1).
    cx.update(gpui_component::init);
    let open = plugins_page_alone();
    let (view, log, mut wizard) =
        opened_with_plugins(cx, Origin::Replay, open, "~/plugins", Rc::new(|_: &str| {}));
    for _ in 0..2 {
        click(&mut wizard, "onboarding-forward");
    }
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-plugins-guide").is_some()
            && wizard.debug_bounds("onboarding-forward").is_some()
            && wizard.debug_bounds("onboarding-back").is_some(),
        "replay reaches the plugins page with Next and Back"
    );
    assert!(
        requests(&log).is_empty(),
        "Next over the two settled pages wrote nothing (PW1)"
    );

    click(&mut wizard, "onboarding-back");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| view.read(cx).current_page()),
        Some(Page::Suggestions),
        "Back returns to the suggestions page"
    );
    assert!(requests(&log).is_empty(), "Back writes nothing");
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-plugins-guide").is_some(),
        "the walk stands on the plugins page again"
    );

    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingPluginsSettled(true))],
        "Next with the page open writes the flag"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "and reaches the final page"
    );

    let settled = Facts {
        plugins_settled: true,
        ..open
    };
    let (_view, log, mut wizard) = opened_with_plugins(
        cx,
        Origin::Replay,
        settled,
        "~/plugins",
        Rc::new(|_: &str| {}),
    );
    for _ in 0..3 {
        click(&mut wizard, "onboarding-forward");
    }
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some() && requests(&log).is_empty(),
        "Next over a page settled earlier reaches the final page and writes nothing (PW1)"
    );
}

#[gpui::test]
fn the_desktop_walk_runs_suggestions_plugins_the_login_page_then_done(
    cx: &mut gpui::TestAppContext,
) {
    // desktop-onboarding: macOS and Windows register their own global
    // summon key, so a first run there walks three pages and never the
    // summon one. Each page answers, the final page follows, and
    // Finish leaves.
    cx.update(gpui_component::init);
    let (_view, log, mut wizard) =
        opened_without_a_summon_road(cx, Origin::FirstRun, desktop_facts(false));
    assert!(
        wizard
            .debug_bounds("onboarding-suggestions-turn-on")
            .is_some(),
        "the walk opens on the suggestions page"
    );
    assert!(
        wizard.debug_bounds("onboarding-set-key").is_none()
            && wizard.debug_bounds("onboarding-confirmed").is_none(),
        "no summon page stands on the desktop walk"
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-plugins-guide").is_some(),
        "Skip settles the suggestions page, and the plugins page follows"
    );
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert!(
        wizard
            .debug_bounds("onboarding-start-at-login-confirm")
            .is_some(),
        "the footer's forward press is the plugins page's only answer, and the login page follows"
    );
    click(&mut wizard, "onboarding-start-at-login-confirm");
    cx.run_until_parked();
    assert!(
        wizard.debug_bounds("onboarding-final").is_some()
            && wizard.debug_bounds("onboarding-finish").is_some(),
        "the login page's Confirm advances to the final page"
    );
    click(&mut wizard, "onboarding-finish");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::OnboardingAutocompleteSettled(true)),
            Request::Write(PlannedWrite::OnboardingPluginsSettled(true)),
            Request::Write(PlannedWrite::StartAtLogin(true)),
            Request::Write(PlannedWrite::OnboardingStartAtLoginSettled(true)),
            Request::Close,
        ],
        "two Skips' writes, the login page's two writes with the switch \
         untouched and on, then Close: Finish writes nothing of its own"
    );
}

#[gpui::test]
fn confirm_with_the_login_switch_off_writes_the_entry_off(cx: &mut gpui::TestAppContext) {
    // The switch ships on at a first run, and its own press turns it
    // off without writing; Confirm then writes the entry off, then
    // the settled flag.
    cx.update(gpui_component::init);
    let facts = Facts {
        suggestions_settled: true,
        plugins_settled: true,
        ..desktop_facts(false)
    };
    let (view, log, mut wizard) = opened_without_a_summon_road(cx, Origin::FirstRun, facts);
    cx.update(|cx| {
        assert!(
            view.read(cx).start_at_login_on(),
            "the switch ships on at first run"
        );
    });
    click(&mut wizard, "onboarding-start-at-login-switch");
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(
            !view.read(cx).start_at_login_on(),
            "the switch's press turns it off"
        );
    });
    assert!(
        requests(&log).is_empty(),
        "the switch's press writes nothing"
    );
    click(&mut wizard, "onboarding-start-at-login-confirm");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![
            Request::Write(PlannedWrite::StartAtLogin(false)),
            Request::Write(PlannedWrite::OnboardingStartAtLoginSettled(true)),
        ],
        "Confirm writes the entry off, then the flag, in that order"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "the press advances to the final page"
    );
}

#[gpui::test]
fn skip_on_the_login_page_settles_the_flag_and_leaves_the_entry_alone(
    cx: &mut gpui::TestAppContext,
) {
    // Skip is the footer's forward button: it settles the question
    // alone, so nothing touches the entry.
    cx.update(gpui_component::init);
    let facts = Facts {
        suggestions_settled: true,
        plugins_settled: true,
        ..desktop_facts(false)
    };
    let (_view, log, mut wizard) = opened_without_a_summon_road(cx, Origin::FirstRun, facts);
    click(&mut wizard, "onboarding-forward");
    cx.run_until_parked();
    assert_eq!(
        requests(&log),
        vec![Request::Write(PlannedWrite::OnboardingStartAtLoginSettled(
            true
        ))],
        "Skip writes the settled flag and no StartAtLogin write"
    );
    assert!(
        wizard.debug_bounds("onboarding-final").is_some(),
        "and the walk reaches the final page"
    );
}

#[gpui::test]
fn replay_opens_the_login_switch_at_the_entrys_current_state(cx: &mut gpui::TestAppContext) {
    // desktop-onboarding: a replay shows the entry as it stands, so
    // the switch opens where the person left it; a first run ships
    // the switch on.
    cx.update(gpui_component::init);
    for on in [false, true] {
        let (view, _log, _wizard) =
            opened_without_a_summon_road(cx, Origin::Replay, desktop_facts(on));
        cx.update(|cx| {
            assert_eq!(
                view.read(cx).start_at_login_on(),
                on,
                "replay reads the entry's state at open"
            );
        });
    }
    let (view, _log, _wizard) =
        opened_without_a_summon_road(cx, Origin::FirstRun, desktop_facts(false));
    cx.update(|cx| {
        assert!(
            view.read(cx).start_at_login_on(),
            "a first run ships the switch on"
        );
    });
}

#[gpui::test]
fn leaving_the_desktop_walk_writes_nothing(cx: &mut gpui::TestAppContext) {
    // Escape and the header's close leave from any origin, and the
    // footer's Close stands in the Settings origins: each reports
    // `Close` alone, so the pages stay owed.
    cx.update(gpui_component::init);
    for door in ["escape", "onboarding-header-close", "onboarding-close"] {
        let origin = if door == "onboarding-close" {
            Origin::Replay
        } else {
            Origin::FirstRun
        };
        let (_view, log, mut wizard) =
            opened_without_a_summon_road(cx, origin, desktop_facts(false));
        if door == "escape" {
            wizard.simulate_keystrokes("escape");
        } else {
            click(&mut wizard, door);
        }
        cx.run_until_parked();
        assert_eq!(
            requests(&log),
            vec![Request::Close],
            "{door} in {origin:?} reports Close and writes nothing"
        );
    }
}

#[test]
fn the_login_pages_switch_row_reads_the_platforms_label() {
    // The test platform reads bounds, not text, so the source is where
    // the platform's word is pinned: the switch row takes its label
    // from the model's helper, so macOS reads "Start at login" and
    // Windows "Start with Windows".
    let source = include_str!("../onboarding.rs");
    let login = source
        .split("fn render_start_with_windows(")
        .nth(1)
        .expect("the login page's builder")
        .split("\n    fn ")
        .next()
        .expect("the builder's own body");
    assert!(
        login.contains("start_at_login_label(cfg!(target_os = \"macos\"))"),
        "the switch row's label follows the platform:\n{login}"
    );
    assert!(
        !login.contains("\"Start with Windows\""),
        "no platform's label is spelled into the page:\n{login}"
    );
}

#[test]
fn the_plugins_folder_shortens_against_the_platforms_home() {
    // The same: the home folder comes from `dirs`, which reads the
    // user profile on Windows as `$HOME` does on Unix, so the plugins
    // page prints `~\...` there too.
    let source = include_str!("../onboarding.rs");
    let opener = source
        .split("pub(crate) fn open_onboarding(")
        .nth(1)
        .expect("the opener")
        .split("\n}\n")
        .next()
        .expect("the opener's own body");
    assert!(
        opener.contains("dirs::home_dir()"),
        "the home folder is read through dirs:\n{opener}"
    );
    assert!(
        !opener.contains("\"HOME\""),
        "the opener reads no HOME variable of its own:\n{opener}"
    );
}
