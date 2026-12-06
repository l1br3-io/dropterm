use super::*;
// --- declared bands: the `bands` key and its scan (panel-bands, PB2) ---

/// The one declared band a scan holds — for the pins whose
/// manifest declares exactly one row.
fn the_one_band(scan: &PluginScan) -> &DeclaredBand {
    assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
    assert_eq!(
        scan.plugins[0].bands.len(),
        1,
        "{:?}",
        scan.plugins[0].bands
    );
    &scan.plugins[0].bands[0]
}

#[test]
fn a_declared_band_scans_with_its_edge_and_an_absent_edge_is_free() {
    // The three ways a manifest leaves the edge unset — an absent
    // key, an explicit `null`, the `free` word — all read `free`.
    let scan = scan_of(
        "bands-good",
        r#"{ "bands": [
                { "id": "build", "edge": "top" },
                { "id": "logs", "edge": "bottom" },
                { "id": "chips" },
                { "id": "misc", "edge": null },
                { "id": "side", "edge": "free" }
            ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(
        scan.plugins[0].bands,
        vec![
            DeclaredBand {
                id: "build".to_owned(),
                edge: DeclaredEdge::Top,
            },
            DeclaredBand {
                id: "logs".to_owned(),
                edge: DeclaredEdge::Bottom,
            },
            DeclaredBand {
                id: "chips".to_owned(),
                edge: DeclaredEdge::Free,
            },
            DeclaredBand {
                id: "misc".to_owned(),
                edge: DeclaredEdge::Free,
            },
            DeclaredBand {
                id: "side".to_owned(),
                edge: DeclaredEdge::Free,
            },
        ],
        "in declaration order"
    );
}

#[test]
fn a_manifest_without_the_bands_key_declares_none() {
    let scan = scan_of("bands-absent", r#"{ "name": "No bands" }"#);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert!(scan.plugins[0].bands.is_empty());
}

#[test]
fn each_bad_band_row_costs_one_line_in_row_order() {
    // One row per fault. A row refused for its own fault never
    // reserves its id, so the `build` after the bad edge stands,
    // and the one after that is the duplicate.
    let scan = scan_of(
        "bands-faults",
        r#"{ "bands": [
                { "edge": "top" },
                { "id": 7, "edge": "top" },
                { "id": "Web Prod", "edge": "top" },
                { "id": "", "edge": "top" },
                { "id": "build", "edge": "left" },
                { "id": "build", "edge": 3 },
                { "id": "build", "edge": "top" },
                { "id": "build", "edge": "top" }
            ] }"#,
    );
    assert_eq!(the_one_band(&scan).edge, DeclaredEdge::Top);
    assert_eq!(
        scan.logs,
        vec![
            "p: a declared band is missing its 'id'; skipping the band".to_owned(),
            "p: a declared band has an 'id' that is not a string; skipping the band".to_owned(),
            "p: band 'Web Prod' has an id that would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to 64 characters; \
                 skipping the band"
                .to_owned(),
            "p: band '' has an id that would not register: names are lowercase \
                 slugs (letters, digits, hyphens) up to 64 characters; skipping the band"
                .to_owned(),
            "p: band 'build' has an 'edge' that is not 'top', 'bottom', or 'free'; \
                 skipping the band"
                .to_owned(),
            "p: band 'build' has an 'edge' that is not 'top', 'bottom', or 'free'; \
                 skipping the band"
                .to_owned(),
            "p: band 'build' declared twice; keeping the first".to_owned(),
        ]
    );
}

#[test]
fn a_manifest_band_named_tab_strip_is_refused_and_its_siblings_stand() {
    // `tab-strip` is the shell's own band: a manifest may not
    // declare it, and the refusal is the row's alone.
    let scan = scan_of(
        "bands-tab-strip",
        r#"{ "bands": [ { "id": "tab-strip", "edge": "top" }, { "id": "build" } ] }"#,
    );
    assert_eq!(the_one_band(&scan).id, "build");
    assert_eq!(
        scan.logs,
        vec!["p: band 'tab-strip' is the shell's own id; skipping the band".to_owned()]
    );
}

#[test]
fn a_bands_key_that_is_not_an_array_costs_one_line_and_the_plugin_stands() {
    for bad in [
        r#"{ "bands": { "id": "build" } }"#,
        r#"{ "bands": "build" }"#,
    ] {
        let scan = scan_of("bands-not-array", bad);
        assert_eq!(scan.plugins.len(), 1, "for {bad}: {:?}", scan.plugins);
        assert!(scan.plugins[0].bands.is_empty(), "for {bad}");
        assert_eq!(
            scan.logs,
            vec!["p: ignoring the 'bands' key: it is not an array".to_owned()],
            "for {bad}"
        );
    }
}

#[test]
fn a_band_row_that_is_not_an_object_costs_its_row() {
    let scan = scan_of(
        "bands-not-object",
        r#"{ "bands": [ "build", { "id": "logs" } ] }"#,
    );
    assert_eq!(the_one_band(&scan).id, "logs");
    assert_eq!(
        scan.logs,
        vec!["p: a declared band is not an object; skipping the band".to_owned()]
    );
}

#[test]
fn an_unknown_band_key_logs_once_and_the_row_stands() {
    // The manifest's rule: an unknown key is logged and ignored.
    let scan = scan_of(
        "bands-unknown-key",
        r#"{ "bands": [ { "id": "build", "edge": "top", "colour": "red" } ] }"#,
    );
    assert_eq!(the_one_band(&scan).edge, DeclaredEdge::Top);
    assert_eq!(
        scan.logs,
        vec!["p: ignoring unknown band key 'colour'".to_owned()]
    );
}

// --- the embedded plugins (panel-bands, PB7) ---

/// A plugin dir `id` holding only `manifest`, in a scratch root.
fn plugin_dir(root: &TempDir, id: &str, manifest: &str) -> PathBuf {
    let plugin = root.plugin(id);
    fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("the manifest");
    plugin
}

/// The embedded plugins hold the pinned order (clickable-text
/// spec, link-hooks task 8): `core-chips`, `core-labels`, then
/// `core-links` — the chain's last seat reads the list's own order.
#[test]
fn core_plugins_holds_the_three_in_pinned_order() {
    let ids: Vec<&str> = core_plugins().iter().map(|plugin| plugin.id).collect();
    assert_eq!(
        ids,
        [CORE_CHIPS_ID, CORE_LABELS_ID, CORE_LINKS_ID],
        "core-chips, core-labels, core-links last: {ids:?}"
    );
}

/// A user dir named `core-links` shadows the embedded one whole
/// (clickable-text spec): the user's rules stand, one shadow line,
/// and `core-chips` and `core-labels` are untouched beside them.
#[test]
fn a_user_dir_named_core_links_shadows_the_embedded_one() {
    let root = TempDir::new("embedded-shadow-links");
    plugin_dir(&root, "core-links", r#"{ "name": "The user's own rules" }"#);
    let mut scan = scan(&root.0);
    merge_embedded(&mut scan, core_plugins());
    assert_eq!(
        ids(&scan),
        ["core-chips", "core-labels", "core-links"],
        "chips and labels stand, links is the user's own"
    );
    let user = &scan.plugins[2];
    assert!(!user.embedded, "the user's dir, not the binary's");
    assert_eq!(user.display_name.as_deref(), Some("The user's own rules"));
    assert_eq!(
        scan.logs,
        vec![format!(
            "{CORE_LINKS_ID}: shadowed whole by the user's plugin dir with its id"
        )],
        "one line"
    );
}

#[test]
fn the_core_plugins_are_the_chips_the_labels_and_the_links_floor() {
    assert_eq!(
        core_plugins().len(),
        3,
        "the binary ships the core chips, the core labels and the links floor: {:?}",
        core_plugins()
    );
    let links = core_plugins()
        .last()
        .expect("the links floor rides the list");
    assert_eq!(links.id, CORE_LINKS_ID, "the chain's last seat");
    let core = core_plugins()
        .iter()
        .find(|plugin| plugin.id == CORE_CHIPS_ID)
        .expect("the core chips ride the list");
    let (data, logs) = parse_manifest(core.id, core.manifest);
    assert!(logs.is_empty(), "{logs:?}");
    let data = data.expect("the embedded manifest parses");
    assert_eq!(data.activation, Activation::AtStartup);
    assert_eq!(
        data.bands,
        vec![DeclaredBand {
            id: CHIPS_BAND_ID.to_owned(),
            edge: DeclaredEdge::Free
        }],
        "the band the chord and the palette row name"
    );
    assert!(
        data.commands.is_empty()
            && data.settings.is_empty()
            && data.styles.is_empty()
            && data.profiles.is_empty(),
        "no command, no setting row, no rule, no profile"
    );
    assert!(!core.script.trim().is_empty(), "the script rides along");
    // The links floor (link-hooks task 8): startup, no bands, no
    // declared rows — the script carries the rules whole.
    let (links_data, links_logs) = parse_manifest(links.id, links.manifest);
    assert!(links_logs.is_empty(), "{links_logs:?}");
    let links_data = links_data.expect("the embedded manifest parses");
    assert_eq!(links_data.activation, Activation::AtStartup);
    assert!(
        links_data.bands.is_empty()
            && links_data.commands.is_empty()
            && links_data.settings.is_empty()
            && links_data.styles.is_empty()
            && links_data.profiles.is_empty()
            && links_data.panels.is_empty()
            && links_data.menu.is_empty()
            && links_data.tab_menu.is_empty(),
        "the floor declares nothing but its load"
    );
    assert!(
        links.script.contains("That file is on another machine"),
        "the warn text the chain pins rides in the script"
    );
    assert!(!links.script.trim().is_empty(), "the script rides along");
}

/// Every embedded script byte-compiles under the crate's vendored
/// Lua (never executed here — the runtime pins exercise them):
/// a syntax error in the binary's own text fails the gate.
#[test]
fn the_embedded_scripts_byte_compile_under_the_vendored_lua() {
    let lua = mlua::Lua::new();
    for plugin in core_plugins() {
        lua.load(plugin.script)
            .set_name(plugin.id)
            .into_function()
            .unwrap_or_else(|err| panic!("{} would not compile: {err}", plugin.id));
    }
}

#[test]
fn the_core_labels_plugin_declares_its_door_and_a_rule_per_word() {
    use crate::core::slots::SlotColor;
    use crate::core::style_engine::{Declaration, StyleNode};

    let core = core_plugins()
        .iter()
        .find(|plugin| plugin.id == CORE_LABELS_ID)
        .expect("the core labels ride the list");
    let (data, logs) = parse_manifest(core.id, core.manifest);
    assert!(logs.is_empty(), "{logs:?}");
    let data = data.expect("the embedded manifest parses");
    assert_eq!(data.activation, Activation::AtStartup);
    assert_eq!(
        data.commands,
        vec![DeclaredCommand {
            id: "tab-label".to_owned(),
            description: "Label the tab, or clear its label".to_owned(),
        }],
        "the command the row runs and the palette lists"
    );
    assert_eq!(
        data.tab_menu,
        vec![DeclaredTabMenuRow {
            label: "Label…".to_owned(),
            command: "tab-label".to_owned(),
        }],
        "the one row on the tab's menu, under Plugins"
    );
    assert!(
        data.settings.is_empty() && data.profiles.is_empty(),
        "no settings row, no profile"
    );
    assert_eq!(
        data.styles.len(),
        crate::core::tabs::PALETTE_WORDS.len(),
        "one rule per palette word"
    );
    for word in crate::core::tabs::PALETTE_WORDS {
        let node = StyleNode {
            element: "tab-badge",
            classes: &[word],
            id: None,
            inline: &[],
        };
        let rule = data
            .styles
            .iter()
            .find(|rule| rule.selector.matches(&node))
            .unwrap_or_else(|| panic!("no `tab-badge.{word}` rule"));
        assert!(
            rule.declarations
                .contains(&Declaration::Color(SlotColor::Token(word.to_owned()))),
            "`tab-badge.{word}` declares color {word}: {:?}",
            rule.declarations
        );
    }
    assert!(!core.script.trim().is_empty(), "the script rides along");
}

#[test]
fn the_merge_makes_the_core_plugin_stand_over_a_missing_dir() {
    let root = TempDir::new("embedded-missing");
    let missing = root.0.join("nothing");
    let mut scan = scan(&missing);
    assert!(
        scan.plugins.is_empty(),
        "the scan of a missing dir is empty"
    );
    merge_embedded(&mut scan, core_plugins());
    assert_eq!(ids(&scan), ["core-chips", "core-labels", "core-links"]);
    let core = &scan.plugins[0];
    assert!(
        core.embedded && core.has_script && core.has_manifest,
        "marked embedded, with a script and a manifest"
    );
    assert_eq!(
        core.bands,
        vec![DeclaredBand {
            id: "chips".to_owned(),
            edge: DeclaredEdge::Free
        }]
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
}

#[test]
fn the_merge_puts_the_core_plugin_before_the_dirs_plugins() {
    let root = TempDir::new("embedded-order");
    plugin_dir(&root, "aaa", r#"{ "name": "First by id" }"#);
    plugin_dir(&root, "zzz", r#"{ "name": "Last by id" }"#);
    let mut scan = scan(&root.0);
    assert_eq!(ids(&scan), ["aaa", "zzz"]);
    merge_embedded(&mut scan, core_plugins());
    assert_eq!(
        ids(&scan),
        ["core-chips", "core-labels", "core-links", "aaa", "zzz"],
        "first, in list order, whatever the plugin ids' order"
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
}

#[test]
fn a_user_dir_with_the_core_plugin_s_id_shadows_it_whole_at_one_line() {
    let root = TempDir::new("embedded-shadow");
    plugin_dir(&root, "core-chips", r#"{ "name": "The user's own" }"#);
    let mut scan = scan(&root.0);
    merge_embedded(&mut scan, core_plugins());
    assert_eq!(
        ids(&scan),
        ["core-labels", "core-links", "core-chips"],
        "the embedded labels and links first, then the user's chips in its place"
    );
    let user = &scan.plugins[2];
    assert!(!user.embedded, "the user's dir, not the binary's");
    assert_eq!(user.display_name.as_deref(), Some("The user's own"));
    assert_eq!(
        scan.logs,
        vec![format!(
            "{CORE_CHIPS_ID}: shadowed whole by the user's plugin dir with its id"
        )],
        "one line"
    );
}

#[test]
fn a_user_dir_with_the_core_labels_s_id_shadows_it_whole_at_one_line() {
    let root = TempDir::new("embedded-shadow-labels");
    plugin_dir(&root, "core-labels", r#"{ "name": "The user's own" }"#);
    let mut scan = scan(&root.0);
    merge_embedded(&mut scan, core_plugins());
    assert_eq!(
        ids(&scan),
        ["core-chips", "core-links", "core-labels"],
        "the chips and the links first, then the user's labels in its place"
    );
    let user = &scan.plugins[2];
    assert!(!user.embedded, "the user's dir, not the binary's");
    assert_eq!(user.display_name.as_deref(), Some("The user's own"));
    assert_eq!(
        scan.logs,
        vec![format!(
            "{CORE_LABELS_ID}: shadowed whole by the user's plugin dir with its id"
        )],
        "one line"
    );
}

#[test]
fn the_merge_carries_an_embedded_plugins_tab_menu_rows() {
    // An embedded plugin is built field by field, so its tab-menu
    // rows reach the merged scan as every declared key does.
    let embedded = [EmbeddedPlugin {
        id: "core-pins",
        manifest: r#"{ "commands": [ { "id": "pin-this", "description": "Pin" } ],
                "tab-menu": [ { "label": "Pin or unpin", "command": "pin-this" } ] }"#,
        script: "",
    }];
    let mut scan = PluginScan::default();
    merge_embedded(&mut scan, &embedded);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert_eq!(
        tab_menu_addresses(&scan),
        [("Pin or unpin", "pin-this")],
        "the embedded plugin's row stands on the merged scan"
    );
}
