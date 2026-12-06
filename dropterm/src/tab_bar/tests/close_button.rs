use super::*;
// --- the hide button (close-button R1, R2, R5) ---

/// A `HideButton` as the shell hands it over for `edge`.
fn hide_button_for(edge: Edge) -> HideButton {
    HideButton {
        icon: hide_button_icon(edge),
        tip: "Hide DropTerm (Ctrl+Shift+Q)".into(),
    }
}

/// The icon follows the edge (close-button R2): the arrow points
/// where the terminal goes, up for a terminal that hangs from the top
/// edge and down for one that stands on the bottom.
#[test]
fn the_hide_buttons_icon_follows_the_edge() {
    assert_eq!(hide_button_icon(Edge::Top), IconName::ChevronUp);
    assert_eq!(hide_button_icon(Edge::Bottom), IconName::ChevronDown);
}

/// The hide button sits between the `+` and the gear (close-button
/// R1), left to right, whenever the corner stands.
#[gpui::test]
fn the_hide_button_sits_left_of_the_gear(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    let plus = left_of(&mut visual, "strip-plus");
    let hide = left_of(&mut visual, "strip-hide");
    let gear = left_of(&mut visual, "strip-gear");
    assert!(
        plus < hide && hide < gear,
        "`+`, then the hide button, then the gear: {plus} {hide} {gear}"
    );
}

/// With no hide button handed over the section lays none, and the
/// corner keeps its `+` and gear.
#[gpui::test]
fn no_hide_button_renders_when_none_is_passed(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, None);
    assert!(
        !paints(&mut visual, "strip-hide"),
        "no hide button without one"
    );
    assert!(paints(&mut visual, "strip-plus"), "the `+` stays");
    assert!(paints(&mut visual, "strip-gear"), "the gear stays");
}

/// One press on the hide button reaches `on_hide` once, and no other
/// corner callback.
#[gpui::test]
fn a_press_on_the_hide_button_calls_on_hide_once(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    let at = center(&mut visual, "strip-hide");
    visual.simulate_click(at, gpui::Modifiers::default());
    visual.run_until_parked();
    assert_eq!(*presses.borrow(), ["hide"]);
}

/// The pointer resting on a button arms the tip's timer.
fn rest_the_pointer_on(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let at = center(visual, selector);
    visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    visual.run_until_parked();
    draw(visual);
}

/// A passed tip stands over the hide button once the pointer rests
/// there (close-button R5), and only over the button under the
/// pointer.
#[gpui::test]
fn a_passed_tip_stands_over_the_hide_button_on_hover(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    rest_the_pointer_on(&mut visual, "strip-hide");
    assert!(
        visual.debug_bounds("strip-hide-tip").is_some(),
        "the hide button's tip stands"
    );
    assert!(
        visual.debug_bounds("strip-gear-tip").is_none(),
        "and only over the button under the pointer"
    );
}

/// A passed tip stands over the gear once the pointer rests there
/// (close-button R5), and only over the button under the pointer.
#[gpui::test]
fn a_passed_tip_stands_over_the_gear_on_hover(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (mut visual, _presses) = open_strip(cx, Some(hide_button_for(Edge::Top)));
    rest_the_pointer_on(&mut visual, "strip-gear");
    assert!(
        visual.debug_bounds("strip-gear-tip").is_some(),
        "the gear's tip stands"
    );
    assert!(
        visual.debug_bounds("strip-hide-tip").is_none(),
        "and only over the button under the pointer"
    );
}

/// No tip stands over a button that was handed none (close-button
/// R5): the bare section's gear.
#[gpui::test]
fn no_tip_stands_over_a_button_handed_none(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 0);
    rest_the_pointer_on(&mut visual, "strip-gear");
    assert!(
        visual.debug_bounds("strip-gear-tip").is_none(),
        "a tip stands only where one was passed"
    );
}

/// The builders keep what the shell passed (close-button R5): the
/// tips' text is a field read; where each tip stands is the hover
/// pins above, and how it draws is the owner's walk (CB-w1).
#[test]
fn the_corner_buttons_keep_the_tips_the_shell_passed() {
    let (strip, fg) = strip_pair(None);
    let section = TabBarView::new(
        Vec::new(),
        strip,
        fg,
        std::rc::Rc::new(StripScroll::default()),
    )
    .hide_button(Some(hide_button_for(Edge::Top)))
    .settings_tip(Some("Settings".into()));
    assert_eq!(
        section.hide_button.as_ref().map(|hide| hide.tip.clone()),
        Some("Hide DropTerm (Ctrl+Shift+Q)".into())
    );
    assert_eq!(section.settings_tip.as_deref(), Some("Settings"));
}
