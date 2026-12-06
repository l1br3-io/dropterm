use super::*;
// --- the strip's style seam (style-engine SE3) ---

#[test]
fn a_rule_restyles_the_focused_tab_and_the_strip_root() {
    use dropterm::core::style_engine::{RuleOrigin, StyleSet};
    let rows = vec![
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
            decoration: None,
            content: None,
        },
    ];
    let palette = strip_palette();
    // No rules: every style unset — today's look stands.
    let (bg, styles) = resolve_strip_styles(
        &std::cell::RefCell::new(StyleSet::default()).borrow(),
        &palette,
        &rows,
    );
    assert!(bg.is_none());
    assert!(styles.iter().all(|style| style.color.is_none()));

    // A manifest rule colors the focused tab only, and the strip
    // root's background.
    let mut engine = StyleSet::default();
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
    engine.replace_manifest(vec![
        rule(
            "tab.active",
            serde_json::json!({ "color": "red", "font-weight": "bold" }),
        ),
        rule("tabstrip", serde_json::json!({ "background": "green" })),
    ]);
    let engine = std::cell::RefCell::new(engine);
    let (bg, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(bg, Some(hsla(40, 200, 40)), "the strip root restyles");
    assert_eq!(
        styles[0].color,
        Some(hsla(200, 40, 40)),
        "the focused tab restyles from launch"
    );
    assert_eq!(styles[0].weight, Some(gpui::FontWeight::BOLD));
    assert_eq!(styles[1].color, None, "the quiet tab keeps today's look");
}

#[test]
fn a_plain_tab_rule_colors_every_tab_and_active_outspecifies_it() {
    use dropterm::core::style_engine::{RuleOrigin, StyleSet};
    let rows = vec![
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
            decoration: None,
            content: None,
        },
    ];
    let palette = strip_palette();
    let rule = |origin: dropterm::core::style_engine::RuleOrigin,
                selector: &str,
                declarations: serde_json::Value| {
        let parsed = dropterm::core::style_engine::parse_declarations(&declarations);
        assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
        dropterm::core::style_engine::Rule {
            origin,
            selector: dropterm::core::style_engine::parse_selector(selector).expect("parses"),
            declarations: parsed.declarations,
        }
    };
    // A plain `tab` rule colors every tab; `tab.active` out-specifies
    // it for the focused one — the CSS ladder, on the strip.
    let mut engine = StyleSet::default();
    engine.replace_manifest(vec![
        rule(
            RuleOrigin::Manifest {
                plugin: "a".to_owned(),
            },
            "tab",
            serde_json::json!({ "color": "green" }),
        ),
        rule(
            RuleOrigin::Manifest {
                plugin: "a".to_owned(),
            },
            "tab.active",
            serde_json::json!({ "color": "red" }),
        ),
    ]);
    let engine = std::cell::RefCell::new(engine);
    let (_, styles) = resolve_strip_styles(&engine.borrow(), &palette, &rows);
    assert_eq!(styles[0].color, Some(hsla(200, 40, 40)));
    assert_eq!(styles[1].color, Some(hsla(40, 200, 40)));
}
