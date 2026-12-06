use super::*;
// --- the styles source (style-engine SE3) ---

#[test]
fn styles_rules_parse_into_the_scan_with_their_origin() {
    let dir = TempDir::new("styles");
    let plugin = dir.plugin("tabber");
    fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{ "styles": [
                { "selector": "tab.active", "declarations": { "color": "accent", "font-weight": "bold" } },
                { "selector": "band.right", "declarations": { "color": "red" } }
            ] }"#,
        )
        .expect("write manifest");
    let scan = scan(&dir.0);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let plugin = &scan.plugins[0];
    assert_eq!(plugin.styles.len(), 2);
    assert_eq!(
        plugin.styles[0].origin,
        crate::core::style_engine::RuleOrigin::Manifest {
            plugin: "tabber".to_owned()
        }
    );
    let (selector, declarations) = (&plugin.styles[0].selector, &plugin.styles[0].declarations);
    assert_eq!(
        *selector,
        crate::core::style_engine::parse_selector("tab.active").expect("parses")
    );
    assert_eq!(declarations.len(), 2);
}

#[test]
fn every_bad_style_rule_drops_with_one_line_and_the_rest_stand() {
    let dir = TempDir::new("badstyles");
    let plugin = dir.plugin("sloppy");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{ "styles": [
                { "selector": ".warn", "declarations": { "color": "red" }, "bogus": 1 },
                { "selector": "", "declarations": { "color": "red" } },
                { "selector": "a>span", "declarations": { "color": "red" } },
                { "selector": ".empty", "declarations": {} },
                { "selector": ".fine", "declarations": { "font-weight": "bold" } }
            ] }"#,
    )
    .expect("write manifest");
    let scan = scan(&dir.0);
    let plugin = &scan.plugins[0];
    // The unknown key warned; the rule stands.
    assert_eq!(plugin.styles.len(), 2);
    assert_eq!(
        plugin.styles[0].selector,
        crate::core::style_engine::parse_selector(".warn").expect("parses")
    );
    assert_eq!(
        plugin.styles[1].selector,
        crate::core::style_engine::parse_selector(".fine").expect("parses")
    );
    // One line per dropped rule, each naming the plugin.
    let drops: Vec<&String> = scan
        .logs
        .iter()
        .filter(|line| line.contains("sloppy:"))
        .collect();
    assert_eq!(drops.len(), 4, "{:?}", scan.logs);
    assert!(
        scan.logs
            .iter()
            .any(|l| l.contains("the selector '' does not parse"))
    );
    assert!(
        scan.logs
            .iter()
            .any(|l| l.contains("does not parse: the character '>'"))
    );
    assert!(
        scan.logs
            .iter()
            .any(|l| l.contains("the rule carries no usable declarations"))
    );
    assert!(
        scan.logs
            .iter()
            .any(|l| l.contains("ignoring unknown style-rule key 'bogus'"))
    );
    assert!(
        !scan
            .logs
            .iter()
            .any(|l| l.contains("ignoring unknown style property 'frob'")),
        "a declaration drop names itself at the rule's level, not the manifest's"
    );
}
