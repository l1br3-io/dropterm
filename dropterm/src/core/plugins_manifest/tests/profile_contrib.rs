use super::*;
// --- declared profiles: the `profiles` key and its scan
// (profile-contrib PR1) ---

/// The docs' example manifest, verbatim (docs/docs/plugin-manifest.md,
/// "Profiles"): one plugin offering one profile.
const PROFILES_EXAMPLE: &str = r#"{
  "name": "Ops helpers",
  "profiles": [
    {
      "id": "web-prod",
      "name": "web-prod",
      "command": "ssh web-prod",
      "env": { "TERM": "xterm-256color" }
    }
  ]
}"#;

/// The one declared profile a scan holds — for the pins whose
/// manifest offers exactly one row.
fn the_one_profile(scan: &PluginScan) -> &DeclaredProfile {
    assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
    assert_eq!(
        scan.plugins[0].profiles.len(),
        1,
        "{:?}",
        scan.plugins[0].profiles
    );
    &scan.plugins[0].profiles[0]
}

#[test]
fn the_specs_example_parses_into_one_declared_profile() {
    let scan = scan_of("profile-example", PROFILES_EXAMPLE);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let plugin = &scan.plugins[0];
    assert_eq!(plugin.display_name.as_deref(), Some("Ops helpers"));
    assert_eq!(
        plugin.profiles,
        vec![DeclaredProfile {
            id: "web-prod".to_owned(),
            profile: Profile {
                name: "web-prod".to_owned(),
                command: "ssh web-prod".to_owned(),
                cwd: None,
                color_scheme: None,
                env: Some(BTreeMap::from([(
                    "TERM".to_owned(),
                    "xterm-256color".to_owned()
                )])),
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
                input_ghost: None,
                input_menu: None,
                input_auto_popup: None,
                input_descriptions: None,
                input_badges: None,
                input_icons: None,
                input_argument_hint: None,
                input_compact_rows: None,
                autosuggestions_paths_enabled: None,
                autosuggestions_commands_enabled: None,
                autosuggestions_history_context: None,
                autosuggestions_delay_ms: None,
                images_enabled: None,
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
        }]
    );
}

#[test]
fn a_declared_profile_carries_every_optional_field() {
    let scan = scan_of(
        "profile-full",
        r#"{ "profiles": [ {
                "id": "web-prod", "name": "web-prod", "command": "ssh web-prod",
                "cwd": "/srv/web", "color-scheme": "Dracula", "font-size": 12,
                "scrollback-lines": 50000,
                "env": { "TERM": "xterm-256color", "LC_ALL": "C" }
            } ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let profile = &the_one_profile(&scan).profile;
    assert_eq!(profile.cwd.as_deref(), Some(Path::new("/srv/web")));
    assert_eq!(profile.color_scheme.as_deref(), Some("Dracula"));
    assert_eq!(profile.font_size, Some(12));
    assert_eq!(profile.scrollback_lines, Some(50_000));
    let env = profile.env.as_ref().expect("the declared env");
    assert_eq!(env.get("TERM").map(String::as_str), Some("xterm-256color"));
    assert_eq!(env.get("LC_ALL").map(String::as_str), Some("C"));
    // A declaration has no input-mode field (the form has no row
    // for it either): an added profile follows the global pick.
    assert_eq!(profile.input_mode, None);
}

#[test]
fn absent_null_and_empty_optional_fields_read_unset() {
    // The three ways a manifest says "nothing here" — an absent
    // key, an explicit `null`, an empty object, a blank path —
    // all read as the profile's unset shape, `None`.
    let scan = scan_of(
        "profile-unset",
        r#"{ "profiles": [ {
                "id": "bare", "name": "bare", "command": "htop"
            }, {
                "id": "null", "name": "null", "command": "htop",
                "cwd": null, "env": null, "color-scheme": null,
                "font-size": null, "scrollback-lines": null
            }, {
                "id": "empty", "name": "empty", "command": "htop",
                "cwd": "  ", "env": {}
            } ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    for declared in &scan.plugins[0].profiles {
        let unset: &Profile = &declared.profile;
        assert_eq!(unset.cwd, None, "{}", declared.id);
        assert_eq!(unset.env, None, "{}", declared.id);
        assert_eq!(unset.color_scheme, None, "{}", declared.id);
        assert_eq!(unset.font_size, None, "{}", declared.id);
        assert_eq!(unset.scrollback_lines, None, "{}", declared.id);
    }
    assert_eq!(scan.plugins[0].profiles.len(), 3);
}

#[test]
fn a_profile_row_without_a_string_id_costs_one_line() {
    // Missing, and present but not a string: each row is skipped
    // with its one line, and a line cannot name an id its row
    // never gave.
    let scan = scan_of(
        "profile-no-id",
        r#"{ "profiles": [
                { "name": "a", "command": "true" },
                { "id": 7, "name": "b", "command": "true" }
            ] }"#,
    );
    assert!(scan.plugins[0].profiles.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: a declared profile is missing its 'id'; skipping the profile".to_owned(),
            "p: a declared profile has an 'id' that is not a string; skipping the profile"
                .to_owned(),
        ]
    );
}

#[test]
fn a_non_slug_profile_id_costs_one_line() {
    let scan = scan_of(
        "profile-bad-id",
        r#"{ "profiles": [ { "id": "Web Prod", "name": "web-prod",
                                 "command": "ssh web-prod" } ] }"#,
    );
    assert!(scan.plugins[0].profiles.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: profile 'Web Prod' has an id that would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to 64 characters; \
                 skipping the profile"
                .to_owned()
        ]
    );
}

#[test]
fn a_duplicate_profile_id_keeps_the_first_with_one_line() {
    let scan = scan_of(
        "profile-dup-id",
        r#"{ "profiles": [
                { "id": "web-prod", "name": "first", "command": "ssh first" },
                { "id": "web-prod", "name": "second", "command": "ssh second" }
            ] }"#,
    );
    assert_eq!(the_one_profile(&scan).profile.name, "first");
    assert_eq!(
        scan.logs,
        vec!["p: profile 'web-prod' declared twice; keeping the first".to_owned()]
    );
}

#[test]
fn a_broken_row_does_not_reserve_its_id() {
    // "Keeping the first" keeps the first row that stood: a row
    // skipped for its own fault was never kept, so its id is free
    // for the next row carrying it.
    let scan = scan_of(
        "profile-dup-after-broken",
        r#"{ "profiles": [
                { "id": "web-prod", "command": "ssh nowhere" },
                { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod" }
            ] }"#,
    );
    assert_eq!(the_one_profile(&scan).profile.command, "ssh web-prod");
    assert_eq!(
        scan.logs,
        vec!["p: profile 'web-prod' has a blank 'name'; skipping the profile".to_owned()]
    );
}

#[test]
fn a_blank_profile_name_costs_one_line() {
    // Absent, empty, and whitespace are one fault: the scan reads
    // them the way the profile form does, as no name.
    let scan = scan_of(
        "profile-blank-name",
        r#"{ "profiles": [
                { "id": "a", "command": "true" },
                { "id": "b", "name": "", "command": "true" },
                { "id": "c", "name": "   ", "command": "true" },
                { "id": "d", "name": 5, "command": "true" }
            ] }"#,
    );
    assert!(scan.plugins[0].profiles.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: profile 'a' has a blank 'name'; skipping the profile".to_owned(),
            "p: profile 'b' has a blank 'name'; skipping the profile".to_owned(),
            "p: profile 'c' has a blank 'name'; skipping the profile".to_owned(),
            "p: profile 'd' has a 'name' that is not a string; skipping the profile".to_owned(),
        ]
    );
}

#[test]
fn a_profile_command_without_a_program_costs_one_line() {
    let scan = scan_of(
        "profile-no-program",
        r#"{ "profiles": [
                { "id": "a", "name": "a" },
                { "id": "b", "name": "b", "command": "   " },
                { "id": "c", "name": "c", "command": ["ssh", "web"] }
            ] }"#,
    );
    assert!(scan.plugins[0].profiles.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: profile 'a' has a 'command' with no program to run; skipping the profile"
                .to_owned(),
            "p: profile 'b' has a 'command' with no program to run; skipping the profile"
                .to_owned(),
            "p: profile 'c' has a 'command' that is not a string; skipping the profile".to_owned(),
        ]
    );
}

#[test]
fn a_wrong_typed_text_field_costs_its_row_one_line() {
    let scan = scan_of(
        "profile-wrong-text",
        r#"{ "profiles": [
                { "id": "a", "name": "a", "command": "true", "cwd": 5 },
                { "id": "b", "name": "b", "command": "true", "color-scheme": ["Dracula"] },
                { "id": "c", "name": "c", "command": "true", "env": ["TERM=xterm"] },
                { "id": "d", "name": "d", "command": "true", "env": { "TERM": 256 } }
            ] }"#,
    );
    assert!(scan.plugins[0].profiles.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: profile 'a' has a 'cwd' that is not a string; skipping the profile".to_owned(),
            "p: profile 'b' has a 'color-scheme' that is not a string; skipping the profile"
                .to_owned(),
            "p: profile 'c' has an 'env' that is not an object of strings; skipping the profile"
                .to_owned(),
            "p: profile 'd' has an 'env' that is not an object of strings; skipping the profile"
                .to_owned(),
        ]
    );
}

#[test]
fn a_wrong_typed_number_field_costs_its_row_one_line() {
    // Structure only: the field must be a whole number the profile
    // can hold. The band a font size must fall in is a rule about
    // live state, the profile form's planner's own.
    let scan = scan_of(
        "profile-wrong-numbers",
        r#"{ "profiles": [
                { "id": "a", "name": "a", "command": "true", "font-size": "12" },
                { "id": "b", "name": "b", "command": "true", "font-size": 12.5 },
                { "id": "c", "name": "c", "command": "true", "font-size": -1 },
                { "id": "d", "name": "d", "command": "true", "font-size": 70000 },
                { "id": "e", "name": "e", "command": "true", "scrollback-lines": "many" },
                { "id": "f", "name": "f", "command": "true", "scrollback-lines": 1.5 }
            ] }"#,
    );
    assert!(scan.plugins[0].profiles.is_empty());
    assert_eq!(
        scan.logs,
        vec![
            "p: profile 'a' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                .to_owned(),
            "p: profile 'b' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                .to_owned(),
            "p: profile 'c' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                .to_owned(),
            "p: profile 'd' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                .to_owned(),
            "p: profile 'e' has a 'scrollback-lines' that is not a whole number from 0 to \
                 4294967295; skipping the profile"
                .to_owned(),
            "p: profile 'f' has a 'scrollback-lines' that is not a whole number from 0 to \
                 4294967295; skipping the profile"
                .to_owned(),
        ]
    );
}

#[test]
fn the_scan_leaves_the_live_state_rules_to_the_form() {
    // The second validation layer is not the scan's: a font size
    // outside the band, a scheme no registry lists, and an env key
    // the form would reject are all well-shaped, so each row stands
    // and is offered — the form's planner refuses it, on the page.
    let scan = scan_of(
        "profile-forms-rules",
        r#"{ "profiles": [
                { "id": "big", "name": "big", "command": "htop", "font-size": 40 },
                { "id": "schemed", "name": "schemed", "command": "htop",
                  "color-scheme": "No such scheme" },
                { "id": "keyed", "name": "keyed", "command": "htop",
                  "env": { "A=B": "x" } },
                { "id": "nameless", "name": "nameless", "command": "htop",
                  "env": { "": "x" } }
            ] }"#,
    );
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    let ids: Vec<&str> = scan.plugins[0]
        .profiles
        .iter()
        .map(|declared| declared.id.as_str())
        .collect();
    assert_eq!(ids, vec!["big", "schemed", "keyed", "nameless"]);
}

#[test]
fn an_unknown_profile_key_logs_once_and_the_row_stands() {
    let scan = scan_of(
        "profile-unknown-key",
        r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
                                 "command": "ssh web-prod",
                                 "shell": "zsh", "input-mode": "rich" } ] }"#,
    );
    assert_eq!(the_one_profile(&scan).profile.name, "web-prod");
    assert_eq!(
        scan.logs,
        vec![
            "p: ignoring unknown profile key 'input-mode'".to_owned(),
            "p: ignoring unknown profile key 'shell'".to_owned(),
        ]
    );
}

#[test]
fn a_plugin_with_only_profiles_is_in_the_scan_with_no_settings_rows() {
    let scan = scan_of("profile-only", PROFILES_EXAMPLE);
    let plugin = &scan.plugins[0];
    assert!(plugin.has_manifest);
    assert!(plugin.commands.is_empty());
    assert!(plugin.settings.is_empty());
    assert!(plugin.styles.is_empty());
    assert_eq!(plugin.activation, Activation::Lazy);
    assert_eq!(plugin.profiles.len(), 1);
}

#[test]
fn a_broken_profile_row_costs_its_row_never_a_sibling() {
    let scan = scan_of(
        "profile-siblings",
        r#"{ "commands": [ { "id": "go", "description": "d" } ],
                "profiles": [
                    { "id": "broken", "name": "broken", "command": "  " },
                    { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod" }
                ] }"#,
    );
    let plugin = &scan.plugins[0];
    assert_eq!(
        plugin.commands.len(),
        1,
        "the plugin stands with its command"
    );
    assert_eq!(plugin.profiles.len(), 1, "the good row stands");
    assert_eq!(plugin.profiles[0].id, "web-prod");
    assert_eq!(
        scan.logs,
        vec![
            "p: profile 'broken' has a 'command' with no program to run; skipping the profile"
                .to_owned()
        ]
    );
}

#[test]
fn a_manifest_without_the_profiles_key_declares_none() {
    let scan = scan_of("profile-none", FULL_MANIFEST);
    assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    assert!(scan.plugins[0].profiles.is_empty());
}

// --- the offer rows (profile-contrib PR2) ---

/// A user's profile as the page reads it: a name and a command.
fn user_profile(name: &str, command: &str) -> Profile {
    Profile {
        name: name.to_owned(),
        command: command.to_owned(),
        cwd: None,
        color_scheme: None,
        env: None,
        font_size: None,
        scrollback_lines: None,
        input_mode: None,
        plugins: None,
        font_name: None,
        opacity: None,
        input_ghost: None,
        input_menu: None,
        input_auto_popup: None,
        input_descriptions: None,
        input_badges: None,
        input_icons: None,
        input_argument_hint: None,
        input_compact_rows: None,
        autosuggestions_paths_enabled: None,
        autosuggestions_commands_enabled: None,
        autosuggestions_history_context: None,
        autosuggestions_delay_ms: None,
        images_enabled: None,
        shell_integration: None,
        bell_notification_enabled: None,
        close_confirmation_enabled: None,
    }
}

/// The offers of one plugins dir built from `(id, manifest)`
/// pairs, read against the user's `profiles`.
fn offers_of(tag: &str, manifests: &[(&str, &str)], profiles: &[Profile]) -> Vec<ProfileOffer> {
    let dir = TempDir::new(tag);
    for (id, manifest) in manifests {
        let plugin = dir.plugin(id);
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
    }
    let scan = scan(&dir.0);
    profile_offers(&scan.plugins, profiles, None, &[])
}

#[test]
fn offers_run_in_dir_order_then_declaration_order() {
    // One row per declared profile, dir order then declaration
    // order; a plugin declaring none contributes nothing. Each row
    // names its plugin by id and by display name (the manifest's
    // "name" over the dir id) and carries its declaration whole.
    let offers = offers_of(
        "offers-order",
        &[
            (
                "zeta",
                r#"{ "name": "Zeta helpers", "profiles": [
                        { "id": "z1", "name": "z1", "command": "z1" },
                        { "id": "z2", "name": "z2", "command": "z2" }
                    ] }"#,
            ),
            (
                "alpha",
                r#"{ "profiles": [ { "id": "a1", "name": "a1", "command": "a1" } ] }"#,
            ),
            (
                "mid",
                r#"{ "commands": [ { "id": "go", "description": "d" } ] }"#,
            ),
        ],
        &[],
    );
    let rows: Vec<(&str, &str, &str)> = offers
        .iter()
        .map(|offer| {
            (
                offer.plugin_id.as_str(),
                offer.display_name.as_str(),
                offer.declared.id.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("alpha", "alpha", "a1"),
            ("zeta", "Zeta helpers", "z1"),
            ("zeta", "Zeta helpers", "z2"),
        ]
    );
    assert_eq!(
        offers[2].declared,
        DeclaredProfile {
            id: "z2".to_owned(),
            profile: user_profile("z2", "z2"),
        }
    );
    assert!(
        offers
            .iter()
            .all(|offer| offer.status == OfferStatus::Addable)
    );
}

#[test]
fn each_status_arises_by_construction_against_the_users_profiles() {
    // No profile has the name: Addable. One has it and equals the
    // declaration: Added. One has it and differs: UpdateAvailable,
    // never a refusal. The form's planner rejecting the
    // declaration: Refused, in the form's own copy — the text the
    // card will show.
    let offers = offers_of(
        "offers-statuses",
        &[(
            "ops",
            r#"{ "profiles": [
                    { "id": "fresh", "name": "fresh", "command": "htop" },
                    { "id": "same", "name": "same", "command": "htop" },
                    { "id": "drifted", "name": "drifted", "command": "htop new" },
                    { "id": "schemed", "name": "schemed", "command": "htop",
                      "color-scheme": "No such scheme" },
                    { "id": "big", "name": "big", "command": "htop", "font-size": 40 }
                ] }"#,
        )],
        &[
            user_profile("same", "htop"),
            user_profile("drifted", "htop old"),
        ],
    );
    let statuses: Vec<(&str, &OfferStatus)> = offers
        .iter()
        .map(|offer| (offer.declared.id.as_str(), &offer.status))
        .collect();
    assert_eq!(
        statuses,
        vec![
            ("fresh", &OfferStatus::Addable),
            ("same", &OfferStatus::Added),
            ("drifted", &OfferStatus::UpdateAvailable),
            (
                "schemed",
                &OfferStatus::Refused("Not one of the built-in schemes".to_owned())
            ),
            (
                "big",
                &OfferStatus::Refused("Font size must be between 6 and 32".to_owned())
            ),
        ]
    );
}

#[test]
fn a_refusal_carries_the_first_error_in_form_order() {
    // A declaration tripping two rules costs the first, where the
    // form lists its fields: the scheme before the font size.
    let offers = offers_of(
        "offers-two-faults",
        &[(
            "ops",
            r#"{ "profiles": [ { "id": "both", "name": "both", "command": "htop",
                                     "color-scheme": "No such scheme", "font-size": 40 } ] }"#,
        )],
        &[],
    );
    assert_eq!(
        offers[0].status,
        OfferStatus::Refused("Not one of the built-in schemes".to_owned())
    );
}

// --- the row source carries the offers (profile-contrib PR3) ---

/// A plugin declaring the profiles `offers` — `(id, name, command)`
/// triples — and no settings rows.
fn plugin_offering(id: &str, name: Option<&str>, offers: &[(&str, &str, &str)]) -> ScannedPlugin {
    ScannedPlugin {
        id: id.to_owned(),
        display_name: name.map(std::borrow::ToOwned::to_owned),
        has_script: false,
        has_manifest: true,
        activation: Activation::Lazy,
        commands: Vec::new(),
        settings: Vec::new(),
        styles: Vec::new(),
        profiles: offers
            .iter()
            .map(|(id, name, command)| DeclaredProfile {
                id: (*id).to_owned(),
                profile: user_profile(name, command),
            })
            .collect(),
        bands: Vec::new(),
        panels: Vec::new(),
        menu: Vec::new(),
        tab_menu: Vec::new(),
        permissions: Vec::new(),
        embedded: false,
    }
}

#[test]
fn the_row_source_carries_each_plugins_offers_in_declaration_order() {
    // A plugin may declare both: its group holds its rows and its
    // offers side by side, offers in declaration order.
    let both = {
        let mut plugin = plugin_with_row(
            "both",
            Some("Both helpers"),
            "enabled",
            SettingKind::Boolean { default: false },
        );
        plugin.profiles = vec![DeclaredProfile {
            id: "web-prod".to_owned(),
            profile: user_profile("web-prod", "ssh web-prod"),
        }];
        plugin
    };
    let offering = plugin_offering(
        "ops",
        Some("Ops helpers"),
        &[
            ("web-prod", "web-prod", "ssh web-prod"),
            ("db", "db", "psql"),
        ],
    );
    let rows_only = plugin_with_row(
        "loud",
        None,
        "enabled",
        SettingKind::Boolean { default: false },
    );
    let groups = settings_rows(
        &[both, offering, rows_only],
        &StoreValues::new(),
        &[],
        None,
        &[],
    );
    let ids: Vec<(&str, usize, usize)> = groups
        .iter()
        .map(|group| (group.id.as_str(), group.rows.len(), group.profiles.len()))
        .collect();
    assert_eq!(ids, vec![("both", 1, 1), ("ops", 0, 2), ("loud", 1, 0)]);
    let offered: Vec<&str> = groups[1]
        .profiles
        .iter()
        .map(|offer| offer.declared.id.as_str())
        .collect();
    assert_eq!(offered, vec!["web-prod", "db"]);
    assert_eq!(groups[1].profiles[1].plugin_id, "ops");
    assert_eq!(groups[1].profiles[1].display_name, "Ops helpers");
}

#[test]
fn the_row_source_includes_a_plugin_that_only_offers() {
    // The spec's assumption 8: a plugin with offers and no
    // settings rows still gets a card.
    let offering = plugin_offering("ops", None, &[("web-prod", "web-prod", "ssh web-prod")]);
    let groups = settings_rows(
        std::slice::from_ref(&offering),
        &StoreValues::new(),
        &[],
        None,
        &[],
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].display_name, "ops");
    assert!(groups[0].rows.is_empty());
    assert_eq!(groups[0].profiles.len(), 1);
}

#[test]
fn the_row_source_reads_each_offers_status_against_the_users_profiles() {
    // The page's statuses are live: the same scan reads Addable
    // against an empty list and Added against the profile.
    let offering = plugin_offering(
        "ops",
        None,
        &[("fresh", "fresh", "htop"), ("same", "same", "htop")],
    );
    let statuses = |profiles: &[Profile]| -> Vec<OfferStatus> {
        settings_rows(
            std::slice::from_ref(&offering),
            &StoreValues::new(),
            profiles,
            None,
            &[],
        )[0]
        .profiles
        .iter()
        .map(|offer| offer.status.clone())
        .collect()
    };
    assert_eq!(
        statuses(&[]),
        vec![OfferStatus::Addable, OfferStatus::Addable]
    );
    assert_eq!(
        statuses(&[user_profile("same", "htop")]),
        vec![OfferStatus::Addable, OfferStatus::Added]
    );
}

// --- the accept gesture's plan (profile-contrib PR3) ---

/// The profile the docs' example offer adds: every declared field,
/// and nothing the declaration did not carry.
fn example_profile() -> Profile {
    Profile {
        env: Some(BTreeMap::from([(
            "TERM".to_owned(),
            "xterm-256color".to_owned(),
        )])),
        ..user_profile("web-prod", "ssh web-prod")
    }
}

/// The owner's walk fixture on disk (profile-contrib PR-C): one
/// plugin dir carrying the spec's example manifest beside a
/// `plugin.lua` with a single print. The dir lives as long as the
/// returned `TempDir`.
fn walk_fixture(tag: &str) -> TempDir {
    let dir = TempDir::new(tag);
    let plugin = dir.plugin("ops");
    fs::write(plugin.join(MANIFEST_FILE_NAME), PROFILES_EXAMPLE).expect("the example manifest");
    fs::write(plugin.join(SCRIPT_FILE_NAME), "print('hi')").expect("the walk's script");
    dir
}

#[test]
fn an_accept_plan_rereads_the_offer_from_the_live_scan_by_its_ids() {
    // The click trusts nothing a card showed when it rendered: the
    // offer is looked up again in the scan the shell holds, by the
    // plugin's id and its own, and planned against the live list.
    let manifests = scan(&walk_fixture("offer-plan-ids").0).plugins;
    let (declared, plan) =
        offer_plan(&manifests, "ops", "web-prod", &[], None, &[]).expect("the example offer");
    assert_eq!(declared.id, "web-prod");
    assert_eq!(
        plan,
        ProfileSavePlan::Write {
            profiles: vec![example_profile()],
            default_after_rename: None,
        }
    );
    assert_eq!(
        offer_plan(&manifests, "ops", "ghost", &[], None, &[]),
        None,
        "an offer the plugin no longer declares"
    );
    assert_eq!(
        offer_plan(&manifests, "nobody", "web-prod", &[], None, &[]),
        None,
        "a plugin the scan no longer holds"
    );
}

#[test]
fn the_walk_fixtures_add_lands_where_the_next_launch_reads_it_and_a_second_click_plans_no_write() {
    // The walk's rows 1 and 2 as a headless test reaches them, over
    // the real section writer: nothing is the user's before the
    // click; Add's plan lands the declared profile on the profile
    // file and the next load reads it; the same click against the
    // list it wrote plans nothing.
    let dir = walk_fixture("offer-walk-add");
    let store = dir.0.join("store");
    assert!(
        !store
            .join(crate::core::config::store::PROFILES_FILE)
            .exists(),
        "nothing is the user's before the click"
    );
    let manifests = scan(&dir.0).plugins;
    let (_, plan) =
        offer_plan(&manifests, "ops", "web-prod", &[], None, &[]).expect("the example offer");
    let ProfileSavePlan::Write {
        profiles: written, ..
    } = plan
    else {
        panic!("an addable offer plans a write");
    };
    crate::core::settings::ProfileWrite::Profiles(written)
        .persist(&store, &crate::core::config::DropTermConfig::default())
        .expect("the add lands");
    let added = crate::core::config::DropTermConfig::load_from(&store);
    assert_eq!(added.profiles, vec![example_profile()]);

    // The click's echo hands the reloaded list back; the same click
    // is the second one.
    assert_eq!(
        offer_plan(
            &manifests,
            "ops",
            "web-prod",
            &added.profiles,
            added.default_profile.as_deref(),
            &[],
        )
        .map(|(_, plan)| plan),
        Some(ProfileSavePlan::Unchanged)
    );
}

#[test]
fn the_walk_fixtures_update_replaces_the_copy_in_place_and_leaves_the_default_alone() {
    // The walk's row 3 as a headless test reaches it: the plugin
    // changes the command it declares, the rescan sees it, and the
    // update lands in place — its neighbor and the default naming
    // the profile untouched.
    let dir = walk_fixture("offer-walk-update");
    let store = dir.0.join("store");
    let neighbor = user_profile("top", "htop");
    // The user's list as row 2 leaves it, plus a neighbor and a default.
    crate::core::settings::ProfileWrite::Profiles(vec![neighbor.clone(), example_profile()])
        .persist(&store, &crate::core::config::DropTermConfig::default())
        .expect("the user's list");
    crate::core::settings::ProfileWrite::DefaultProfile(Some("web-prod".to_owned()))
        .persist(&store, &crate::core::config::DropTermConfig::default())
        .expect("the user's default");
    let theirs = crate::core::config::DropTermConfig::load_from(&store);

    fs::write(
        dir.0.join("ops").join(MANIFEST_FILE_NAME),
        PROFILES_EXAMPLE.replace(
            "\"command\": \"ssh web-prod\"",
            "\"command\": \"ssh web-prod-2\"",
        ),
    )
    .expect("the changed manifest");
    let rescanned = scan(&dir.0).plugins;
    let plan = offer_plan(
        &rescanned,
        "ops",
        "web-prod",
        &theirs.profiles,
        theirs.default_profile.as_deref(),
        &[],
    )
    .map(|(_, plan)| plan)
    .expect("the changed offer still stands");
    let ProfileSavePlan::Write {
        profiles: updated,
        default_after_rename,
    } = plan
    else {
        panic!("a changed declaration plans an update, got {plan:?}");
    };
    assert_eq!(default_after_rename, None, "the name did not change");
    crate::core::settings::ProfileWrite::Profiles(updated)
        .persist(&store, &theirs)
        .expect("the update lands");

    let reloaded = crate::core::config::DropTermConfig::load_from(&store);
    assert_eq!(reloaded.profiles.len(), 2);
    assert_eq!(reloaded.profiles[0], neighbor);
    assert_eq!(reloaded.profiles[1].command, "ssh web-prod-2");
    assert_eq!(
        reloaded.default_profile,
        Some("web-prod".to_owned()),
        "the default that names the profile is not rewritten"
    );
}

#[test]
fn a_refused_offer_plans_no_write() {
    let dir = TempDir::new("offer-plan-refused");
    let plugin = dir.plugin("ops");
    fs::write(
        plugin.join(MANIFEST_FILE_NAME),
        r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
                "command": "ssh web-prod", "font-size": 40 } ] }"#,
    )
    .expect("the refusing manifest");
    let manifests = scan(&dir.0).plugins;
    assert_eq!(
        offer_plan(&manifests, "ops", "web-prod", &[], None, &[]).map(|(_, plan)| plan),
        Some(ProfileSavePlan::Invalid {
            errors: vec![(
                crate::core::settings::ProfileField::FontSize,
                crate::core::settings::ProfileFieldError::FontOutOfRange
            )],
        })
    );
}

// --- the docs pins (profile-contrib PR4) ---

#[test]
fn the_docs_carry_the_profiles_example_verbatim() {
    // The spec's example is the docs' example, byte for byte: what
    // the scan pin parses is what a plugin author copies.
    assert!(
        plugins_doc().contains(PROFILES_EXAMPLE),
        "docs/docs/plugin-manifest.md's Profiles example must carry the spec's JSON verbatim"
    );
}

#[test]
fn every_key_in_the_docs_profiles_table_is_one_the_scan_reads() {
    // The key table is an author's whole vocabulary. Every key it
    // lists is one the scan reads - set to a wrong type in an
    // otherwise sound row, it costs the row its structural line,
    // never the "unknown key" line an ignored key would draw - and
    // it is the whole vocabulary: eight keys, no more.
    let keys: Vec<String> = doc_table(&profiles_doc_section(), "| Key |")
        .iter()
        .map(|row| backticked(&row[0]).to_owned())
        .collect();
    assert_eq!(keys.len(), 8, "the keys the scan reads: {keys:?}");
    for key in &keys {
        let manifest = format!(
            r#"{{ "profiles": [ {{ "id": "a", "name": "a", "command": "true", "{key}": [] }} ] }}"#
        );
        let scan = scan_of("docs-key-read", &manifest);
        assert!(
            !scan
                .logs
                .iter()
                .any(|line| line.contains("ignoring unknown profile key")),
            "the table lists '{key}' but the scan does not read it: {:?}",
            scan.logs
        );
    }
}
