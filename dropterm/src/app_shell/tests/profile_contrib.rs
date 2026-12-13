use super::*;
// --- the offered profiles on the Plugins page (profile-contrib PR3) ---

/// The docs' example manifest (docs/docs/plugins.md, "Profiles"):
/// `Ops helpers` offering `web-prod`.
const OFFER_MANIFEST: &str = r#"{ "name": "Ops helpers", "profiles": [
        { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod",
          "env": { "TERM": "xterm-256color" } } ] }"#;

/// The profile the example offer adds: every declared field, and
/// nothing the declaration did not carry.
fn offered_profile() -> dropterm::core::profile::Profile {
    dropterm::core::profile::Profile {
        name: "web-prod".to_owned(),
        command: "ssh web-prod".to_owned(),
        cwd: None,
        color_scheme: None,
        env: Some(std::collections::BTreeMap::from([(
            "TERM".to_owned(),
            "xterm-256color".to_owned(),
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
    }
}

/// The scan of one plugins dir built from `(id, manifest)` pairs.
fn scan_of_plugins(
    tag: &str,
    manifests: &[(&str, &str)],
) -> Vec<dropterm::core::plugins_manifest::ScannedPlugin> {
    let dir = ScratchDir::new(tag);
    for (id, manifest) in manifests {
        let plugin = dir.0.join(id);
        std::fs::create_dir_all(&plugin).expect("plugin dir");
        std::fs::write(plugin.join("plugin.json"), manifest).expect("write manifest");
    }
    dropterm::core::plugins_manifest::scan(&dir.0).plugins
}

/// The Plugins page of a settings window over a shell whose scan
/// holds `manifests` and whose profile list is `profiles`, drawn
/// once — the offered-profile cards' render pins.
fn plugins_page_over(
    cx: &mut gpui::TestAppContext,
    manifests: Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
    profiles: Vec<dropterm::core::profile::Profile>,
) -> (Entity<Shell>, gpui::VisualTestContext) {
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    empty.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_manifests = manifests;
            shell.config.profiles = profiles;
            cx.notify();
        });
    });
    let mut page = settings_rig_over(&shell, cx, dropterm::core::settings::SettingsPage::Plugins);
    draw_a_frame(&mut page);
    (shell, page)
}

#[gpui::test]
fn an_addable_offer_renders_its_command_and_the_add_button(cx: &mut gpui::TestAppContext) {
    // The offer is a thing the user reads before anything runs:
    // the card names it, carries the command and each declared
    // line, and offers the one button that makes it the user's.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-addable", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    for hook in [
        "plugin-offers-ops",
        "plugin-offer-ops-web-prod",
        "plugin-offer-name-ops-web-prod",
        "plugin-offer-command-ops-web-prod",
        "plugin-offer-env-ops-web-prod-TERM",
        "plugin-offer-add-ops-web-prod",
    ] {
        page.debug_bounds(hook).expect(hook);
    }
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-cwd-ops-web-prod",
            "plugin-offer-added-ops-web-prod",
            "plugin-offer-update-ops-web-prod",
            "plugin-offer-update-hint-ops-web-prod",
            "plugin-offer-refused-ops-web-prod",
        ],
        "an addable offer carries Add alone, and no line it did not declare",
    );
}

#[gpui::test]
fn an_added_offer_renders_its_label_and_no_button(cx: &mut gpui::TestAppContext) {
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-added", &[("ops", OFFER_MANIFEST)]),
        vec![offered_profile()],
    );
    page.debug_bounds("plugin-offer-added-ops-web-prod")
        .expect("the Added label");
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-add-ops-web-prod",
            "plugin-offer-update-ops-web-prod",
            "plugin-offer-update-hint-ops-web-prod",
            "plugin-offer-refused-ops-web-prod",
        ],
        "an added offer carries no button",
    );
}

#[gpui::test]
fn an_update_available_offer_renders_update_and_the_hint_naming_the_profile(
    cx: &mut gpui::TestAppContext,
) {
    let mut theirs = offered_profile();
    theirs.command = "ssh web-prod-old".to_owned();
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-update", &[("ops", OFFER_MANIFEST)]),
        vec![theirs],
    );
    page.debug_bounds("plugin-offer-update-ops-web-prod")
        .expect("the Update button");
    page.debug_bounds("plugin-offer-update-hint-ops-web-prod")
        .expect("the hint");
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-add-ops-web-prod",
            "plugin-offer-added-ops-web-prod",
            "plugin-offer-refused-ops-web-prod",
        ],
        "an update carries Update alone",
    );
}

#[gpui::test]
fn a_refused_offer_renders_its_reason_and_no_button(cx: &mut gpui::TestAppContext) {
    // The form's planner rejects the declaration (a font size
    // outside the band): the card shows why and offers nothing.
    let refusing = r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
            "command": "ssh web-prod", "font-size": 40 } ] }"#;
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-refused", &[("ops", refusing)]),
        vec![],
    );
    page.debug_bounds("plugin-offer-refused-ops-web-prod")
        .expect("the refusal's reason");
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-add-ops-web-prod",
            "plugin-offer-added-ops-web-prod",
            "plugin-offer-update-ops-web-prod",
            "plugin-offer-update-hint-ops-web-prod",
        ],
        "a refused offer carries no button",
    );
}

#[gpui::test]
fn a_plugin_that_only_offers_renders_a_card_and_no_empty_state(cx: &mut gpui::TestAppContext) {
    // The spec's assumption 8, on the page: offers and no settings
    // rows still make a card, and the page is not the empty state.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-only", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    page.debug_bounds("plugin-offers-ops")
        .expect("the Offered profiles block");
    page.debug_bounds("plugin-offer-ops-web-prod")
        .expect("the card");
    assert_no_hook(&mut page, &["plugins-empty"], "a plugin with only offers");
}

#[gpui::test]
fn the_open_folder_button_stands_at_the_top_of_empty_and_populated_pages(
    cx: &mut gpui::TestAppContext,
) {
    // Both empty and populated Plugins pages lead with the plugins folder
    // card and its primary Open plugins folder button.
    let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
    let card = page
        .debug_bounds("plugins-folder-card")
        .expect("the plugins folder card on the empty page");
    page.debug_bounds("plugins-folder-path")
        .expect("the plugins folder path on the empty page");
    let button = page
        .debug_bounds("plugins-open-folder")
        .expect("the open-folder button on the empty page");
    let empty = page.debug_bounds("plugins-empty").expect("the empty state");
    assert!(
        card.origin.y + card.size.height <= empty.origin.y,
        "the plugins folder card stands above the empty state: {card:?} over {empty:?}"
    );
    assert!(
        button.origin.y + button.size.height <= empty.origin.y,
        "the open-folder button stands above the empty state: {button:?} over {empty:?}"
    );

    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-folder", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    let card = page
        .debug_bounds("plugins-folder-card")
        .expect("the plugins folder card on a populated page");
    page.debug_bounds("plugins-folder-path")
        .expect("the plugins folder path on a populated page");
    let button = page
        .debug_bounds("plugins-open-folder")
        .expect("the open-folder button on a populated page");
    let trust = page
        .debug_bounds("plugin-offers-trust")
        .expect("the offer trust sentence");
    let group = page
        .debug_bounds("plugin-group-ops")
        .expect("the plugin group card");
    assert!(
        card.origin.y + card.size.height <= trust.origin.y,
        "the plugins folder card stands above the offers trust line: {card:?} over {trust:?}"
    );
    assert!(
        button.origin.y + button.size.height <= group.origin.y,
        "the open-folder button stands above the first plugin group: {button:?} over {group:?}"
    );
    assert_no_hook(
        &mut page,
        &["plugins-empty"],
        "a page with a card does not show the empty state",
    );
}

#[gpui::test]
fn an_offer_with_a_working_directory_renders_it(cx: &mut gpui::TestAppContext) {
    let with_cwd = r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
            "command": "ssh web-prod", "cwd": "/srv/web" } ] }"#;
    let (_shell, mut page) =
        plugins_page_over(cx, scan_of_plugins("pr-cwd", &[("ops", with_cwd)]), vec![]);
    page.debug_bounds("plugin-offer-cwd-ops-web-prod")
        .expect("the working directory");
}

#[gpui::test]
fn a_long_command_wraps_inside_its_card(cx: &mut gpui::TestAppContext) {
    // The command is on the card in full, always: a long one wraps
    // to taller rows inside the card instead of truncating or
    // running past it — whether it is many arguments or one
    // unbroken token that offers no break. All three sit on one
    // page so their bounds compare.
    let three = format!(
        r#"{{ "profiles": [
                {{ "id": "short", "name": "short", "command": "htop" }},
                {{ "id": "long", "name": "long", "command": "ssh {}" }},
                {{ "id": "token", "name": "token", "command": "{}end" }}
            ] }}"#,
        "argument ".repeat(40).trim_end(),
        "t".repeat(240)
    );
    let (_shell, mut page) =
        plugins_page_over(cx, scan_of_plugins("pr-long", &[("ops", &three)]), vec![]);
    let short = page
        .debug_bounds("plugin-offer-command-ops-short")
        .expect("the short command line");
    let long_card = page
        .debug_bounds("plugin-offer-ops-long")
        .expect("the long offer's card");
    let long = page
        .debug_bounds("plugin-offer-command-ops-long")
        .expect("the long command line");
    let token_card = page
        .debug_bounds("plugin-offer-ops-token")
        .expect("the token offer's card");
    let token = page
        .debug_bounds("plugin-offer-command-ops-token")
        .expect("the token command line");
    for (what, command, card) in [
        ("many arguments", long, long_card),
        ("one unbroken token", token, token_card),
    ] {
        assert!(
            command.origin.x + command.size.width <= card.origin.x + card.size.width,
            "{what}: the command stays inside its card: {command:?} in {card:?}"
        );
        assert!(
            command.size.height > short.size.height,
            "{what}: a long command wraps to taller rows: {command:?} vs {short:?}"
        );
    }
}

#[gpui::test]
fn the_page_reads_the_live_list_on_every_render(cx: &mut gpui::TestAppContext) {
    // The config echo's effect on the cards. The echo's own reload
    // (`drain_config_changes`) reads the real store and is not
    // driven here; one line later it assigns the shell's list, and
    // that assignment is what this pin gives it. The page holds no
    // status of its own, so its next frame reads the new list.
    let (shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-echo", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    page.debug_bounds("plugin-offer-add-ops-web-prod")
        .expect("addable against the empty list");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.profiles = vec![offered_profile()];
            cx.notify();
        });
    });
    cx.run_until_parked();
    draw_a_frame(&mut page);
    page.debug_bounds("plugin-offer-added-ops-web-prod")
        .expect("added against the echoed list");
    assert_no_hook(
        &mut page,
        &["plugin-offer-add-ops-web-prod"],
        "the echoed list moved the card past Add",
    );
}

/// A plugin declaring one settings row and no profile.
const ROWS_ONLY_MANIFEST: &str = r#"{ "settings": [
        { "key": "enabled", "type": "boolean", "label": "Enabled" } ] }"#;

#[gpui::test]
fn the_trust_sentence_stands_above_the_first_offer_and_only_when_one_does(
    cx: &mut gpui::TestAppContext,
) {
    // The chunk's placement: above the first offer on the page, not
    // at the page's top — a plugin with rows but no offers stands
    // first here, and the sentence comes after it, before the card
    // it warns about.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins(
            "pr-trust",
            &[("loud", ROWS_ONLY_MANIFEST), ("ops", OFFER_MANIFEST)],
        ),
        vec![],
    );
    let rows_group = page
        .debug_bounds("plugin-group-loud")
        .expect("the rows-only plugin's heading");
    let trust = page
        .debug_bounds("plugin-offers-trust")
        .expect("the trust sentence");
    let card = page
        .debug_bounds("plugin-offer-ops-web-prod")
        .expect("the first offer's card");
    assert!(
        rows_group.origin.y + rows_group.size.height <= trust.origin.y,
        "the sentence follows the rows-only plugin: {rows_group:?} then {trust:?}"
    );
    assert!(
        trust.origin.y + trust.size.height <= card.origin.y,
        "the sentence stands above the first offer: {trust:?} over {card:?}"
    );

    // Rows and no offer anywhere: no sentence.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-trust-rows", &[("loud", ROWS_ONLY_MANIFEST)]),
        vec![],
    );
    page.debug_bounds("plugin-group-loud")
        .expect("the rows render");
    assert_no_hook(
        &mut page,
        &["plugin-offers-trust"],
        "a page with no offer carries no trust sentence",
    );

    // Nothing declared: the empty state, and no sentence.
    let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
    page.debug_bounds("plugins-empty").expect("the empty state");
    assert_no_hook(
        &mut page,
        &["plugin-offers-trust"],
        "the empty page carries no trust sentence",
    );
}

/// A plugin declaring the `clipboard-watch` permission and
/// nothing else: no settings row, no profile.
const PERMISSION_ONLY_MANIFEST: &str = r#"{ "permissions": ["clipboard-watch"] }"#;

#[gpui::test]
fn a_permission_only_plugin_renders_its_card_and_its_line(cx: &mut gpui::TestAppContext) {
    // The user is shown the ask: a plugin that declares only a
    // permission still gets a card, and the card says what it
    // asked for, under its name. A plugin with rows and no
    // permission carries no permission line.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins(
            "pr-permission",
            &[
                ("clip", PERMISSION_ONLY_MANIFEST),
                ("loud", ROWS_ONLY_MANIFEST),
            ],
        ),
        vec![],
    );
    let name = page.debug_bounds("plugin-group-clip").expect("the card");
    let line = page
        .debug_bounds("plugin-permission-clip-clipboard-watch")
        .expect("the permission's line");
    assert!(
        name.origin.y + name.size.height <= line.origin.y,
        "the line stands under the plugin's name: {name:?} then {line:?}"
    );
    page.debug_bounds("plugin-group-loud")
        .expect("the rows-only plugin's card");
    assert_no_hook(
        &mut page,
        &["plugin-permission-loud-clipboard-watch", "plugins-empty"],
        "a plugin with rows and no permission carries no permission line, and a page \
             with a permission is not the empty state",
    );

    // Nothing declared: still the empty state. Its lead's sentence
    // is pinned as text in settings.rs.
    let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
    page.debug_bounds("plugins-empty").expect("the empty state");
}

/// The spec's Never-entry, against the source the way the nav
/// click's pin is: the accept gesture plans through the core
/// against the live scan and list before anything else, and it
/// writes through `Shell::write_profile` and through nothing else
/// — the form's Save's two calls, no persist, no store path, no
/// second write path.
#[test]
fn the_offer_accept_writes_through_write_profile_alone() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app_shell/settings_editor.rs"
    ))
    .expect("the settings editor beside the crate root");
    let start = source
        .find("fn profile_offer_accept(")
        .expect("the gesture beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the gesture's closing brace");
    let body = &source[start..end];
    let planned_at = body
        .find("offer_plan(")
        .expect("the gesture plans through the core");
    let first_write = body
        .find("self.write_profile(")
        .expect("the gesture writes through the one profile write path");
    assert!(
        planned_at < first_write,
        "the plan against the live list comes before any write:\n{body}"
    );
    assert_eq!(
        body.matches("self.write_profile(").count(),
        2,
        "the form's Save's two calls, and no third:\n{body}"
    );
    for other in ["store_dir", ".persist(", "write_settings", "store::save"] {
        assert!(
            !body.contains(other),
            "the gesture must write through `Shell::write_profile` alone; found {other}:\n{body}"
        );
    }
}
