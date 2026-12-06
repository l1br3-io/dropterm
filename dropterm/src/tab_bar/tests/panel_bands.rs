use super::*;
// --- the strip band's section (panel-bands, PB12) ---

impl gpui::Render for SectionHost {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let rows = (0..self.tabs)
            .map(|k| {
                let id = u32::try_from(k).expect("a test tab") + 1;
                let pinned = self.pinned.contains(&id);
                let attention = self
                    .marked
                    .iter()
                    .find(|(marked, _)| *marked == id)
                    .map_or(Attention::None, |(_, attention)| *attention);
                let name = format!("{} {k}", self.label);
                RowVm {
                    id: TabId(id),
                    label: format!("{}{}", title_prefix(pinned, attention), name),
                    name,
                    tab_label: None,
                    is_active: k == self.active,
                    is_pinned: pinned,
                    attention,
                    decoration: self
                        .decorations
                        .iter()
                        .find(|(decorated, _)| *decorated == id)
                        .map(|(_, decoration)| decoration.clone()),
                    content: self
                        .content
                        .iter()
                        .find(|(filled, _)| *filled == id)
                        .map(|(_, content)| content.clone()),
                }
            })
            .collect();
        let docked = (0..self.docked)
            .map(|k| {
                gpui::div()
                    .size(gpui::px(24.))
                    .debug_selector(move || format!("docked-{k}"))
                    .into_any_element()
            })
            .collect();
        let settings = {
            let presses = std::rc::Rc::clone(&self.presses);
            move |_: &mut gpui::Window, _: &mut gpui::App| presses.borrow_mut().push("settings")
        };
        let mut section =
            TabBarView::new(rows, self.strip, self.fg, std::rc::Rc::clone(&self.scroll))
                .docked(docked)
                .settings_tip(self.settings_tip.clone())
                .on_settings(settings)
                .when_some(self.rename.clone(), |bar, (tab, state)| {
                    bar.renaming(tab, state)
                });
        let hide_button = self.hide_button.clone();
        let presses = std::rc::Rc::clone(&self.presses);
        section = section.hide_button(hide_button).on_hide(
            move |_: &mut gpui::Window, _: &mut gpui::App| presses.borrow_mut().push("hide"),
        );
        section
    }
}

/// From two tabs the section shows its own chrome (panel-bands ruling
/// 23): every tab row, the `+`, and the gear.
#[gpui::test]
fn the_section_shows_its_rows_and_corner_buttons_from_two_tabs(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 0);
    assert!(paints(&mut visual, "strip-section"), "the section lays");
    assert!(paints(&mut visual, "tab-row-1"), "the first tab's row");
    assert!(paints(&mut visual, "tab-row-2"), "the second tab's row");
    assert!(paints(&mut visual, "strip-plus"), "the `+`");
    assert!(paints(&mut visual, "strip-gear"), "the gear");
}

/// The bar keeps its rows off its own edges: a row lays `STRIP_PAD_Y`
/// inside the pane-facing edge, whose lane room (the hairline and the
/// handle) stands beyond it, and that room mirrored
/// (`STRIP_PAD_Y + HANDLE_ROOM`) inside the free edge, so both gaps
/// read the same.
#[gpui::test]
fn the_rows_keep_the_bars_own_edges(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 0);
    let section = visual
        .debug_bounds("strip-section")
        .expect("the section lays");
    let row = visual
        .debug_bounds("tab-row-1")
        .expect("the first row lays");
    let top_gap = row.origin.y - section.origin.y;
    let bottom_gap = section.origin.y + section.size.height - row.origin.y - row.size.height;
    assert_eq!(
        top_gap,
        gpui::px(STRIP_PAD_Y),
        "the row starts {top_gap:?} under the section's top, off {STRIP_PAD_Y}"
    );
    assert_eq!(
        bottom_gap,
        gpui::px(STRIP_PAD_Y + crate::band::HANDLE_ROOM),
        "the row ends {bottom_gap:?} over the section's bottom, off {STRIP_PAD_Y} + {}",
        crate::band::HANDLE_ROOM
    );
}

/// At one tab the section lays its row and corner buttons (panel-
/// bands ruling 23 as superseded 2026-12-02 at the owner's call),
/// and a docked view lays beside them.
#[gpui::test]
fn at_one_tab_the_section_lays_its_row_and_corner_buttons(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 1, 0);
    assert!(paints(&mut visual, "strip-section"), "the section lays");
    for selector in ["tab-row-1", "strip-plus", "strip-gear"] {
        assert!(paints(&mut visual, selector), "{selector} lays at one tab");
    }
    let mut visual = open_section(cx, 1, 1);
    assert!(
        paints(&mut visual, "docked-0"),
        "a docked view stands in the section"
    );
    for selector in ["tab-row-1", "strip-plus", "strip-gear"] {
        assert!(
            paints(&mut visual, selector),
            "{selector} lays beside the docked view"
        );
    }
}

/// A docked view lays after the last tab row and before the `+`
/// (panel-bands decision 14), left to right with its fellows.
#[gpui::test]
fn a_docked_view_lays_after_the_last_tab_row_and_before_the_plus(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let mut visual = open_section(cx, 2, 2);
    let last_row = right_of(&mut visual, "tab-row-2");
    let first_chip = left_of(&mut visual, "docked-0");
    let last_chip = right_of(&mut visual, "docked-1");
    let plus = left_of(&mut visual, "strip-plus");
    let gear = left_of(&mut visual, "strip-gear");
    assert!(
        last_row <= first_chip && first_chip < last_chip && last_chip <= plus && plus < gear,
        "rows, then the docked chips, then the `+`, then the gear: {last_row} {first_chip} {last_chip} {plus} {gear}"
    );
}

// --- the strip's decoration (panel-bands decision 13) ---

/// The decoration lands on its tab alone and never moves a title: the
/// label is the record's, whatever the source answered. The same
/// decoration again is no move, `None` clears it, and an unknown id
/// lands nothing.
#[test]
fn a_decoration_lands_on_its_tab_alone_and_never_moves_a_title() {
    let mut list = TabList::default();
    let _first = list.spawn(false);
    let second = list.spawn(false);
    assert!(list.note_decoration(second, Some(full_decoration())));
    assert_eq!(
        list.rows()[0].decoration,
        None,
        "the other tab is not decorated"
    );
    assert_eq!(list.rows()[1].decoration, Some(full_decoration()));
    assert_eq!(
        list.rows()[1].label,
        "Terminal 2",
        "the label is the record title"
    );
    assert!(
        !list.note_decoration(second, Some(full_decoration())),
        "the same decoration again is no move"
    );
    assert!(
        list.note_decoration(second, None),
        "a cleared decoration lands"
    );
    assert_eq!(list.rows()[1].decoration, None);
    assert_eq!(
        list.rows()[1].label,
        "Terminal 2",
        "and the label stands through it"
    );
    assert!(
        !list.note_decoration(TabId(9), Some(full_decoration())),
        "an unknown id lands nothing"
    );
}

/// A decorated tab's class reaches its style node: a `tab.remote`
/// rule restyles that row alone, an active decorated row matches its
/// own rule and the class's, and with no rule the class styles
/// nothing.
#[test]
fn a_decorated_tab_s_class_reaches_its_style_node() {
    use dropterm::core::style_engine::{RuleOrigin, StyleSet};
    let mut rows = vec![
        RowVm {
            id: TabId(1),
            label: "one".to_owned(),
            name: "one".to_owned(),
            tab_label: None,
            is_active: true,
            is_pinned: false,
            attention: Attention::None,
            decoration: None,
            content: None,
        },
        RowVm {
            id: TabId(2),
            label: "two".to_owned(),
            name: "two".to_owned(),
            tab_label: None,
            is_active: false,
            is_pinned: false,
            attention: Attention::None,
            decoration: Some(TabDecoration {
                class: Some("remote".to_owned()),
                ..full_decoration()
            }),
            content: None,
        },
    ];
    let palette = strip_palette();
    let rule = |selector: &str, declarations: serde_json::Value| {
        let parsed = dropterm::core::style_engine::parse_declarations(&declarations);
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        dropterm::core::style_engine::Rule {
            origin: RuleOrigin::Manifest {
                plugin: "tabber".to_owned(),
            },
            selector: dropterm::core::style_engine::parse_selector(selector).expect("parses"),
            declarations: parsed.declarations,
        }
    };
    let mut engine = StyleSet::default();
    engine.replace_manifest(vec![
        rule("tab.active", serde_json::json!({ "color": "green" })),
        rule(
            "tab.remote",
            serde_json::json!({ "color": "red", "font-weight": "bold" }),
        ),
    ]);
    let engine = std::cell::RefCell::new(engine);
    // A quiet decorated row wears its class's rule alone, and the
    // plain active row its own.
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(
        styles[0].color,
        Some(hsla(40, 200, 40)),
        "the plain active row keeps `tab.active`"
    );
    assert_eq!(styles[0].weight, None);
    assert_eq!(
        styles[1].color,
        Some(hsla(200, 40, 40)),
        "the decorated row wears its class's rule"
    );
    assert_eq!(styles[1].weight, Some(gpui::FontWeight::BOLD));
    // An active decorated row still matches the class's rule, beside
    // the active one.
    rows[0].is_active = false;
    rows[1].is_active = true;
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(
        styles[1].color,
        Some(hsla(200, 40, 40)),
        "an active decorated row wears `tab.remote`"
    );
    assert_eq!(
        styles[0].color, None,
        "and the plain quiet row wears neither"
    );
    // With no rule standing, the class styles nothing.
    let (_, styles) = resolve_strip_styles(
        &std::cell::RefCell::new(StyleSet::default()).borrow(),
        &palette,
        &rows,
    );
    assert!(
        styles
            .iter()
            .all(|style| style.color.is_none() && style.weight.is_none()),
        "today's look stands: {styles:?}"
    );
}

/// A badge rule reaches the badge node alone (tab-labels): a
/// `tab-badge.<class>` rule colors the badge's text and background,
/// while the title keeps what its own `tab.<class>` rule set; with no
/// rule the badge keeps the Tag's own look.
#[test]
fn a_badge_rule_colors_the_badge_alone_and_leaves_the_title() {
    use dropterm::core::style_engine::StyleSet;
    let mut row = classed_row(1, false, None);
    row.decoration = Some(TabDecoration {
        class: Some("red".to_owned()),
        ..full_decoration()
    });
    let rows = vec![row];
    let engine = engine_with_rules(&[
        ("tab.red", serde_json::json!({ "color": "green" })),
        (
            "tab-badge.red",
            serde_json::json!({ "color": "red", "background": "#331122" }),
        ),
    ]);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &strip_palette(), &rows);
    assert_eq!(
        styles[0].badge_color,
        Some(hsla(200, 40, 40)),
        "the badge wears its own node's color"
    );
    assert_eq!(
        styles[0].badge_background,
        crate::band::parse_hex("#331122"),
        "and its own background"
    );
    assert_eq!(
        styles[0].color,
        Some(hsla(40, 200, 40)),
        "the title keeps the color its `tab` node set"
    );
    // An unresolved node leaves the Tag's look.
    let (_, styles) = resolve_strip_styles(
        &std::cell::RefCell::new(StyleSet::default()).borrow(),
        &strip_palette(),
        &rows,
    );
    assert_eq!(styles[0].badge_color, None);
    assert_eq!(styles[0].badge_background, None);
}
