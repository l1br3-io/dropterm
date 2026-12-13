use super::*;
use dropterm::core::settings::Section;

/// Every key the drawer classifies as a dropdown is one
/// `build_dropdowns` builds a state for, and every built state
/// serves a dropdown-classified key — the partition between
/// `control_kind`'s Dropdown arm and `DROPDOWN_KEYS`. A key on
/// one side only renders as a bare placeholder row (the
/// `AutoComplete` page's Input mode / Input strip position did,
/// until this pin forced them into the build list), and a
/// stale list entry would build a state nothing renders.
#[test]
fn every_dropdown_key_has_a_built_state() {
    let classified: Vec<ConfigKey> = Section::ALL
        .iter()
        .flat_map(|section| section.keys().iter().copied())
        .filter(|key| control_kind(*key) == ControlKind::Dropdown)
        .collect();
    for key in &classified {
        assert!(
            DROPDOWN_KEYS.contains(key),
            "{key:?} is dropdown-classified but DROPDOWN_KEYS never builds its state"
        );
        assert!(
            !dropdown_options(*key).is_empty(),
            "{key:?} builds a dropdown over no options"
        );
    }
    for key in DROPDOWN_KEYS {
        assert!(
            classified.contains(key),
            "DROPDOWN_KEYS builds a state for {key:?}, which no section lists as a dropdown"
        );
    }
}

/// The retired rich-input keys (suggest-overlay SO-9): no
/// section lists them, so no page renders a control for them. By
/// name, because the variants themselves are gone.
#[test]
fn no_page_lists_the_retired_input_keys() {
    let listed: Vec<&str> = Section::ALL
        .iter()
        .flat_map(|section| section.keys().iter())
        .map(|key| key.key_name())
        .collect();
    assert!(
        listed.contains(&"input_mode"),
        "the control: the mode's own row stands"
    );
    assert!(
        !listed.contains(&"input_position"),
        "the strip's dock has no control: {listed:?}"
    );
    assert!(
        !listed.contains(&"input_highlight"),
        "the highlight has no control: {listed:?}"
    );
}

/// The dispatch's classes spot-pinned: the pickers and the shell
/// control, the five sliders, the eight dropdowns, the six texts,
/// and one toggle representative — the full partition is the
/// section-map tests' own exactly-once pin, and the dropdown
/// set's own partition is `every_dropdown_key_has_a_built_state`.
#[test]
fn the_control_classes_dispatch_as_the_libcosmic_drawer_drew_them() {
    assert_eq!(control_kind(ConfigKey::FontName), ControlKind::FontPicker);
    assert_eq!(
        control_kind(ConfigKey::ColorSchemeDark),
        ControlKind::SchemePicker
    );
    assert_eq!(control_kind(ConfigKey::Shell), ControlKind::ShellPicker);
    for key in [
        ConfigKey::HeightPercent,
        ConfigKey::WidthPercent,
        ConfigKey::Opacity,
        ConfigKey::FontSize,
        ConfigKey::BackgroundImageOpacity,
    ] {
        assert_eq!(control_kind(key), ControlKind::Slider);
    }
    for key in DROPDOWN_KEYS {
        assert_eq!(control_kind(*key), ControlKind::Dropdown);
    }
    for key in [
        ConfigKey::Args,
        ConfigKey::DefaultCwd,
        ConfigKey::ScrollbackLines,
        ConfigKey::CommandFinishNotificationAfterSecs,
        ConfigKey::AutosuggestionsDelayMs,
        ConfigKey::BackgroundImage,
    ] {
        assert_eq!(control_kind(key), ControlKind::Text);
    }
    assert_eq!(
        control_kind(ConfigKey::HideOnFocusLoss),
        ControlKind::Toggle
    );
}

/// The two toggles window mode pins (owner ruling, 2026-11-29),
/// each at its forced state and each carrying its why, and no
/// other toggle pinned or noted.
#[test]
fn the_window_mode_pins_are_the_slide_off_and_the_panel_respected() {
    assert_eq!(pinned_toggle(ConfigKey::SlideAnimationEnabled), Some(false));
    assert_eq!(pinned_toggle(ConfigKey::RespectPanel), Some(true));
    assert_eq!(pinned_toggle(ConfigKey::HideOnFocusLoss), None);
    assert!(pinned_note(ConfigKey::SlideAnimationEnabled).is_some());
    assert!(pinned_note(ConfigKey::RespectPanel).is_some());
    assert_eq!(pinned_note(ConfigKey::HideOnFocusLoss), None);
}

/// The drop-down's one pin (windows-surface task 11, P53): the
/// taskbar is always kept clear — `respect_panel` reads on with
/// its own note, and no other toggle is pinned or noted; the
/// slide's switch stays free, the app draws it itself.
#[test]
fn the_windows_verdict_pins_the_panel_alone() {
    assert_eq!(
        windows_pinned_toggle(ConfigKey::SlideAnimationEnabled),
        None
    );
    assert_eq!(windows_pinned_toggle(ConfigKey::RespectPanel), Some(true));
    assert_eq!(windows_pinned_toggle(ConfigKey::HideOnFocusLoss), None);
    assert!(windows_pinned_note(ConfigKey::RespectPanel).is_some());
    assert_eq!(windows_pinned_note(ConfigKey::SlideAnimationEnabled), None);
    assert_eq!(windows_pinned_note(ConfigKey::HideOnFocusLoss), None);
}

/// The gate a switch reads (rail-settings spec). `toggle_state`
/// falls through to `false` for a key it does not name, so its
/// arm is pinned: a switch for an unnamed key would read off
/// forever, whatever the file said.
#[test]
fn toggle_state_reads_the_rail_gate_both_ways() {
    let on = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    assert!(toggle_state(ConfigKey::PanelRailEnabled, &on));
    assert!(!toggle_state(
        ConfigKey::PanelRailEnabled,
        &DropTermConfig::default()
    ));
}

/// The gate the left side panel's switch reads (left-rail spec),
/// the same table's arm: a key it does not name reads off forever.
#[test]
fn toggle_state_reads_the_left_rail_gate_both_ways() {
    let on = DropTermConfig {
        left_rail_enabled: true,
        ..DropTermConfig::default()
    };
    assert!(toggle_state(ConfigKey::LeftRailEnabled, &on));
    assert!(!toggle_state(
        ConfigKey::LeftRailEnabled,
        &DropTermConfig::default()
    ));
    assert!(
        !toggle_state(ConfigKey::PanelRailEnabled, &on),
        "and the right rail's switch reads its own gate, not the left's"
    );
}

/// The gate the hide button's switch reads (close-button spec),
/// the same table's arm: a key it does not name reads off forever,
/// and this one ships on.
#[test]
fn toggle_state_reads_the_hide_button_both_ways() {
    assert!(
        toggle_state(ConfigKey::HideButtonEnabled, &DropTermConfig::default()),
        "the switch reads on at the default"
    );
    let off = DropTermConfig {
        hide_button_enabled: false,
        ..DropTermConfig::default()
    };
    assert!(!toggle_state(ConfigKey::HideButtonEnabled, &off));
}

/// The gate the scrollbar's switch reads (terminal-scrollbar
/// spec), the same table's arm: ships on, flips off through the
/// key it names.
#[test]
fn toggle_state_reads_the_scrollbar_both_ways() {
    assert!(
        toggle_state(ConfigKey::ScrollbarVisible, &DropTermConfig::default()),
        "the switch reads on at the default"
    );
    let off = DropTermConfig {
        scrollbar_visible: false,
        ..DropTermConfig::default()
    };
    assert!(!toggle_state(ConfigKey::ScrollbarVisible, &off));
}

/// The gate the login entry's switch reads (mac-login), the same
/// table's arm. windows-hotkey P58 seated the switch without it, so on
/// Windows the switch read off forever whatever the file said, and a
/// press could only ever submit on — the one consent the card offers,
/// and it could not be withdrawn there.
#[test]
fn toggle_state_reads_the_login_entry_both_ways() {
    let on = DropTermConfig {
        start_at_login: true,
        ..DropTermConfig::default()
    };
    assert!(
        toggle_state(ConfigKey::StartAtLogin, &on),
        "the switch reads on while the entry stands"
    );
    assert!(
        !toggle_state(ConfigKey::StartAtLogin, &DropTermConfig::default()),
        "and off at the default"
    );
}

/// The background path's field is the one text input whose value's
/// shape the label cannot show, so it ghosts an example path (the
/// `~` in it shows a home-rooted entry is legal). Every other text
/// field ghosts nothing, and the arm is pinned so a hint never
/// lands on a field whose label already says what it takes.
#[test]
fn the_background_path_field_hints_an_example_path() {
    assert_eq!(
        text_placeholder(TextField::BackgroundImage),
        Some("~/Pictures/wallpaper.png")
    );
    for field in [
        TextField::Shell,
        TextField::Args,
        TextField::ScrollbackLines,
        TextField::CommandFinishNotificationAfterSecs,
        TextField::AutosuggestionsDelayMs,
        TextField::DefaultCwd,
    ] {
        assert_eq!(text_placeholder(field), None, "{field:?} ghosts");
    }
}

/// The Side panel page's class word (rail-settings spec), the
/// `page_slug` rule's spelling: the addressable tree's
/// `settings-page.side-panel`, the word `docs/docs/styling.md` names.
#[test]
fn the_side_panel_page_s_class_word_is_side_panel() {
    assert_eq!(page_word(SettingsPage::SidePanel), "side-panel");
}

/// The General block's project link (settings-general spec): the
/// repo homepage, the one URL the block opens.
#[test]
fn the_general_block_s_project_url_is_the_repo_homepage() {
    assert_eq!(GENERAL_PROJECT_URL, "https://github.com/l1br3-io/dropterm");
}

// --- the offered profile's card lines (profile-contrib PR3) ---

#[test]
fn an_offers_lines_are_the_command_then_the_directory_then_each_env_pair() {
    // The card's texts, exactly: the full command line, the
    // working directory when the declaration sets one, then each
    // pair in the map's order — what the user reads before adding.
    let example = dropterm::core::plugins_manifest::DeclaredProfile {
        id: "web-prod".to_owned(),
        profile: Profile {
            cwd: Some(std::path::PathBuf::from("/srv/web")),
            env: Some(std::collections::BTreeMap::from([
                ("TERM".to_string(), "xterm-256color".to_string()),
                ("LC_ALL".to_string(), "C".to_string()),
            ])),
            ..bare_profile("web-prod", "ssh web-prod")
        },
    };
    assert_eq!(
        offer_lines(&example),
        vec![
            OfferLine::Command("ssh web-prod"),
            OfferLine::WorkingDirectory(std::path::Path::new("/srv/web")),
            OfferLine::Env {
                key: "LC_ALL",
                value: "C",
            },
            OfferLine::Env {
                key: "TERM",
                value: "xterm-256color",
            },
        ]
    );
}

#[test]
fn a_bare_offers_lines_are_its_command_alone() {
    let bare = dropterm::core::plugins_manifest::DeclaredProfile {
        id: "top".to_owned(),
        profile: bare_profile("top", "htop"),
    };
    assert_eq!(offer_lines(&bare), vec![OfferLine::Command("htop")]);
}

#[test]
fn each_offer_line_renders_its_own_text() {
    assert_eq!(
        OfferLine::Env {
            key: "TERM",
            value: "xterm-256color"
        }
        .text(),
        "TERM=xterm-256color"
    );
    assert_eq!(
        OfferLine::WorkingDirectory(std::path::Path::new("/srv/web")).text(),
        "Working directory: /srv/web"
    );
    assert_eq!(OfferLine::Command("ssh web-prod").text(), "ssh web-prod");
}

// --- the Plugins page's copy (profile-contrib PR3) ---

#[test]
fn the_trust_sentence_and_the_empty_states_lead_are_the_chunks_copy() {
    // The card's copy is part of the trust mediation (Checkpoint
    // PR-B reviews it), so the two sentences are pinned as text.
    assert_eq!(
        OFFER_TRUST_SENTENCE,
        "Profiles a plugin offers run nothing until you add them. Read the command."
    );
    assert_eq!(
        PLUGINS_EMPTY_LEAD,
        "No plugin declares settings, profiles, or permissions yet."
    );
}

/// The Open plugins folder button hands the folder to `open::that_detached`
/// after creating it so a fresh install with no plugins directory still opens.
/// Pressing the button cannot run headless because it spawns a file manager,
/// so the test inspects the production half of `plugins_page.rs`.
#[test]
fn the_open_plugins_folder_button_makes_the_folder_before_the_system_open() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/settings/plugins_page.rs"
    ))
    .expect("the window's source beside the crate root");
    let production = source
        .split("#[cfg(test)]\nmod tests {")
        .next()
        .expect("the window's test module closes the file");
    let start = production
        .find("fn open_plugins_dir(")
        .expect("the verb beside its doc");
    let end = start
        + production[start..]
            .find("\n}\n")
            .expect("the verb's closing brace");
    let body = &production[start..end];
    let made = body.find("create_dir_all").expect("the folder is made");
    let opened = body
        .find("open::that_detached")
        .expect("the open is the system's");
    assert!(made < opened, "the folder is made before the open:\n{body}");
}

/// The Side panel page's copy (rail-settings RT3) is part of what
/// the owner reviews before the docs freeze it, so the empty line
/// and the two marks are pinned as text.
#[test]
fn the_rail_empty_line_and_its_two_marks_are_the_chunks_copy() {
    assert_eq!(RAIL_EMPTY_LEAD, "No plugin has a side panel section yet.");
    assert_eq!(RAIL_NOT_LOADED_MARK, "not loaded");
    assert_eq!(RAIL_HIDDEN_MARK, "hidden");
}

/// The move buttons take their disabled state from the disabled
/// rule (rail-settings RT4), so a press that would write nothing
/// cannot be made. A disabled button shows nothing a render pin can
/// read, so the wiring is read from the source.
#[test]
fn the_rail_row_buttons_take_their_disabled_state_from_the_disabled_rule() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/settings/section_pages.rs"
    ))
    .expect("the window's source beside the crate root");
    let start = source
        .find("fn rail_row_button(")
        .expect("the move button beside its doc");
    let end = start
        + source[start..]
            .find("\n}\n")
            .expect("the move button's closing brace");
    let body = &source[start..end];
    assert_eq!(
        body.matches(".disabled(").count(),
        1,
        "one disabled state, on the button:\n{body}"
    );
    assert_eq!(
        body.matches("rail_row_can_move(").count(),
        1,
        "the disabled state reads the rule:\n{body}"
    );
}

#[test]
fn hiding_advanced_section_from_search_keeps_general_dropdown_rows() {
    let mut hidden_rows = search_rows(&DropTermConfig::default());
    retain_visible_search_rows(&mut hidden_rows, false);
    for key in Section::Advanced.keys() {
        assert!(
            !hidden_rows.iter().any(|row| row.key == Some(*key)),
            "{key:?} must be hidden from search when Advanced is hidden"
        );
    }
    for key in Section::Dropdown.keys() {
        assert!(
            hidden_rows
                .iter()
                .any(|row| row.page == SettingsPage::Advanced && row.key == Some(*key)),
            "{key:?} must stay searchable on General when Advanced is hidden"
        );
    }

    let mut shown_rows = search_rows(&DropTermConfig::default());
    retain_visible_search_rows(&mut shown_rows, true);
    for key in Section::Advanced
        .keys()
        .iter()
        .chain(Section::Dropdown.keys())
    {
        assert!(
            shown_rows
                .iter()
                .any(|row| row.page == SettingsPage::Advanced && row.key == Some(*key)),
            "{key:?} must be searchable on General when Advanced is shown"
        );
    }
}

#[test]
fn advanced_section_is_hidden_on_windows_and_macos_only() {
    assert!(!section_pages::show_advanced_section_for_os("windows"));
    assert!(!section_pages::show_advanced_section_for_os("macos"));
    assert!(section_pages::show_advanced_section_for_os("linux"));
}

#[test]
fn advanced_section_is_experimental_everywhere_except_cosmic() {
    assert!(!section_pages::is_advanced_experimental_for_desktop(Some(
        "COSMIC"
    )));
    assert!(!section_pages::is_advanced_experimental_for_desktop(Some(
        "cosmic"
    )));
    assert!(!section_pages::is_advanced_experimental_for_desktop(Some(
        "COSMIC:GNOME"
    )));
    assert!(section_pages::is_advanced_experimental_for_desktop(Some(
        "GNOME"
    )));
    assert!(section_pages::is_advanced_experimental_for_desktop(Some(
        "sway"
    )));
    assert!(section_pages::is_advanced_experimental_for_desktop(None));
}

/// A profile with a name and a command and nothing else.
fn bare_profile(name: &str, command: &str) -> Profile {
    Profile {
        name: name.to_string(),
        command: command.to_string(),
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

// --- the Panels' rows in the Keybindings editor (panel-float, PF7) ---

/// A standing Panel `id` titled `title`, memberless.
fn panel(id: &str, title: &str) -> crate::panels::PanelRow {
    crate::panels::PanelRow {
        id: id.to_owned(),
        title: title.to_owned(),
        on_summon: dropterm::core::plugins_manifest::SummonAct::Reveal,
        declared: true,
        members: Vec::new(),
    }
}

/// One editor row as the pins compare it.
fn editor_row(
    id: &str,
    label: &str,
    chord: &str,
    customized: bool,
    clearable: bool,
) -> PanelKeybindRow {
    PanelKeybindRow {
        id: id.to_owned(),
        label: label.to_owned(),
        chord: chord.to_owned(),
        customized,
        clearable,
    }
}

#[test]
fn the_editor_lists_one_row_per_standing_panel_in_registry_order() {
    let rows = panel_keybind_rows(
        &[panel("walk", "Walk"), panel("review", "Review")],
        &std::collections::BTreeMap::new(),
        "",
    );
    assert_eq!(
        rows,
        vec![
            editor_row("panel/walk", "Walk", "None", false, false),
            editor_row("panel/review", "Review", "None", false, false),
        ],
        "the registry's order, the title the label, `panel/<id>` the id, unbound"
    );
}

#[test]
fn a_bound_panel_row_shows_its_chord_and_its_revert() {
    let custom = std::collections::BTreeMap::from([(
        "panel/review".to_owned(),
        dropterm::core::keybinds::Binding {
            modifiers: vec![
                dropterm::core::keybinds::ModifierName::Ctrl,
                dropterm::core::keybinds::ModifierName::Alt,
            ],
            key: "R".to_owned(),
        },
    )]);
    let rows = panel_keybind_rows(
        &[panel("walk", "Walk"), panel("review", "Review")],
        &custom,
        "",
    );
    assert_eq!(
        rows[0],
        editor_row("panel/walk", "Walk", "None", false, false)
    );
    assert_eq!(
        rows[1],
        editor_row("panel/review", "Review", "Ctrl + Alt + R", true, true),
        "the chip reads the effective chord, and the Revert stands on a custom entry"
    );
}

/// A cleared Panel row is the unbound row with a Revert (keybind-clear
/// KD1, KD2): the chip reads `None`, the custom entry keeps the
/// Revert standing, and no Clear shows, since there is no chord to
/// clear.
#[test]
fn a_cleared_panel_row_reads_none_keeps_its_revert_and_shows_no_clear() {
    let custom = std::collections::BTreeMap::from([(
        "panel/review".to_owned(),
        dropterm::core::keybinds::Binding::cleared(),
    )]);
    let rows = panel_keybind_rows(&[panel("review", "Review")], &custom, "");
    assert_eq!(
        rows,
        vec![editor_row("panel/review", "Review", "None", true, false)]
    );
}

#[test]
fn the_editor_s_search_narrows_the_panel_rows_by_title() {
    let panels = [panel("walk", "Walk"), panel("review", "Review")];
    let none = std::collections::BTreeMap::new();
    let titles = |search: &str| {
        panel_keybind_rows(&panels, &none, search)
            .into_iter()
            .map(|row| row.label)
            .collect::<Vec<_>>()
    };
    assert_eq!(titles("rev"), vec!["Review".to_owned()], "by the title");
    assert_eq!(titles("WALK"), vec!["Walk".to_owned()], "case-blind");
    assert_eq!(titles("zzz"), Vec::<String>::new());
    assert_eq!(titles("").len(), 2, "an empty query shows every row");
}

#[test]
fn with_no_panel_standing_the_editor_s_section_is_empty() {
    assert!(
        panel_keybind_rows(&[], &std::collections::BTreeMap::new(), "").is_empty(),
        "the section stands only while a Panel does"
    );
}

/// The section's place and guard in the page's source (panel-float
/// decision 13): after "Script commands", only while a row stands,
/// and the row's capture arms the row's own `panel/<id>`.
#[test]
fn the_editor_s_panel_section_follows_the_script_commands_under_its_guard() {
    let source = include_str!("../settings/keybindings_page.rs");
    let page = source
        .split("fn keybindings_page(&self, cx: &App) -> gpui::AnyElement {")
        .nth(1)
        .expect("the page stands")
        .split("\n    fn panel_section(")
        .next()
        .expect("the page's own body");
    let script = page
        .find("live_section_heading(\"Script commands\", cx)")
        .expect("the script commands");
    let panels = page
        .find("self.panel_section(shell,")
        .expect("the Panels' section");
    assert!(script < panels, "after the script commands");
    let section = source
        .split("    fn panel_section(")
        .nth(1)
        .expect("the section stands")
        .split("\n    }\n")
        .next()
        .expect("the section's own body");
    assert!(
        section.contains("if rows.is_empty() {"),
        "the section stands only while a Panel does: {section}"
    );
    assert!(
        section.contains("live_section_heading(\"Plugin panels\", cx)"),
        "under its own heading"
    );
    let row = source
        .split("    fn panel_row(")
        .nth(1)
        .expect("the Panel row stands")
        .split("\n    }\n")
        .next()
        .expect("the row's own body");
    let helper = source
        .split("fn capture_chip(")
        .nth(1)
        .expect("the shared capture chip stands")
        .split("\n}\n")
        .next()
        .expect("the helper's own body");
    assert!(
        helper.contains("shell.keybind_capture_start(capture_id.clone(), window, cx)"),
        "the chip arms a capture through the shared button: {helper}"
    );
    assert!(
        row.contains("capture_chip(") && row.contains("row.chord.clone()"),
        "the row's chip is the shared button and shows the chip the row data names: {row}"
    );
    assert!(
        row.contains("row.id.clone()"),
        "the row's chip arms a capture on the row's own id: {row}"
    );
}

#[test]
fn the_capture_chip_s_hover_and_press_carry_the_accent_ground() {
    let source = include_str!("../settings/keybindings_page.rs");
    let chip = source
        .split("fn capture_chip(")
        .nth(1)
        .expect("the shared capture chip stands")
        .split("\n}\n")
        .next()
        .expect("the helper's own body");
    assert!(
        chip.contains("crate::theme_gen::solid_custom_button("),
        "the chip routes through solid_custom_button for opaque rest, hover, and press: {chip}"
    );
}

/// Every row builder offers the Clear on the shell's verb, behind the
/// has-a-chord gate (keybind-clear KC1, KD1, KD2): the builtin rows,
/// the script-command rows, and the Panel rows each add the one
/// button behind their own gate, and the button calls `keybind_clear`.
#[test]
fn every_row_builder_offers_the_clear_on_the_shell_verb() {
    let source = include_str!("../settings/keybindings_page.rs");
    for (builder, gate) in [
        ("keybind_row", "effective_binding(row.id, custom).is_some()"),
        ("command_row", "effective_binding(&id, custom).is_some()"),
        ("panel_row", "if row.clearable"),
    ] {
        let body = source
            .split(&format!("    fn {builder}("))
            .nth(1)
            .unwrap_or_else(|| panic!("the {builder} builder stands"))
            .split("\n    }\n")
            .next()
            .unwrap_or_else(|| panic!("the {builder} builder's own body"));
        assert!(
            body.contains("self.keybind_clear_button("),
            "{builder} adds no Clear button:\n{body}"
        );
        assert!(
            body.contains(gate),
            "{builder} adds its Clear behind no has-a-chord gate:\n{body}"
        );
    }
    let button = source
        .split("    fn keybind_clear_button(")
        .nth(1)
        .expect("the Clear button's builder stands")
        .split("\n    }\n")
        .next()
        .expect("the button builder's own body");
    assert!(
        button.contains("shell.keybind_clear(") && button.contains("settings-keybind-clear-"),
        "the button calls the verb and carries its selector:\n{button}"
    );
}

/// A per-test scratch directory under the system temp dir, removed
/// (best-effort) on drop — std only.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dropterm-settings-toggles-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).expect("the scratch dir creates");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every toggle's switch reads its own key. `toggle_state` ends in a
/// fallback, and a key it does not name reads off forever whatever the
/// file says — the defect that shipped the Windows login switch
/// (windows-hotkey P58; found by mac-login's review). So each toggle is
/// checked structurally, over the real store: the config its two writes
/// persist must give its switch two different readings. The login key is
/// checked on every OS, though only macOS and Windows seat its row.
#[test]
fn every_toggle_switch_reads_its_own_key() {
    let mut toggles: Vec<ConfigKey> = Section::ALL
        .iter()
        .flat_map(|section| section.keys())
        .copied()
        .filter(|key| control_kind(*key) == ControlKind::Toggle)
        .collect();
    toggles.push(ConfigKey::StartAtLogin);
    assert!(toggles.len() > 20, "the walk covers the whole table");

    for key in toggles {
        let mut readings = Vec::new();
        for value in [true, false] {
            let dir = TempDir::new("toggle");
            toggle_write(key, value)
                .unwrap_or_else(|| panic!("{key:?} is a toggle and has a switch write"))
                .persist(&dir.0, &DropTermConfig::default())
                .unwrap_or_else(|err| panic!("{key:?} persists: {err}"));
            readings.push(toggle_state(key, &DropTermConfig::load_from(&dir.0)));
        }
        assert_ne!(
            readings[0], readings[1],
            "{key:?}: the switch does not follow its own key"
        );
    }
}

#[test]
fn summon_global_model_and_search_match_expected_states() {
    use super::keybindings_page::{SummonGlobalModel, summon_global_matches_search};
    use dropterm::core::hotkey::RegistrationState;

    let default_model = SummonGlobalModel::from_state(
        "Alt+Space",
        "Alt+Space",
        false,
        None,
        &RegistrationState::Registered("Alt+Space".to_string()),
    );
    assert_eq!(default_model.chord, "Alt+Space");
    assert!(!default_model.customized);
    assert!(!default_model.armed);
    assert_eq!(default_model.error, None);
    assert_eq!(
        default_model.status_line.as_deref(),
        Some("registered: Alt+Space")
    );

    let custom_model = SummonGlobalModel::from_state(
        "Ctrl+Shift+F12",
        "Alt+Space",
        true,
        Some("needs a modifier"),
        &RegistrationState::Refused("Ctrl+Shift+F12".to_string(), "taken".to_string()),
    );
    assert!(custom_model.customized);
    assert!(custom_model.armed);
    assert_eq!(custom_model.error.as_deref(), Some("needs a modifier"));
    assert_eq!(
        custom_model.status_line.as_deref(),
        Some("not registered (Ctrl+Shift+F12): taken")
    );

    for query in [
        "",
        "toggle",
        "Toggle the overlay",
        "summon",
        "hotkey",
        "Summon hotkey",
        "Ctrl+Shift+F12",
    ] {
        assert!(
            summon_global_matches_search(query, "Ctrl+Shift+F12"),
            "expected Global summon row to match {query:?}"
        );
    }
    assert!(!summon_global_matches_search(
        "scrollback",
        "Ctrl+Shift+F12"
    ));
}

/// A re-seeded closed-list select is true to its seed: the selection
/// the new rows still hold is kept, at the row the new list gives it;
/// a row that appeared with them is selected once the seed names it;
/// a seed naming no row leaves what the select shows; and a selection
/// the new rows dropped goes with them.
#[gpui::test]
fn a_reseeded_select_shows_the_row_its_seed_names(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let state = cx.new(|cx| {
            SelectState::new(
                vec!["a".into(), "b".into()],
                Some(gpui_component::IndexPath::default().row(0)),
                window,
                cx,
            )
        });
        // Arranged: "a" is selected, at row 0 of [a, b].
        reseed(
            &state,
            vec!["b".into(), "a".into(), "c".into()],
            None,
            window,
            cx,
        );
        assert_eq!(
            state.read(cx).selected_value(),
            Some(&"a".into()),
            "the selection the new rows still hold is kept"
        );
        assert_eq!(
            state.read(cx).selected_index(cx).map(|index| index.row),
            Some(1),
            "at the row the new list gives it"
        );

        reseed(
            &state,
            vec!["b".into(), "a".into(), "c".into()],
            Some(2),
            window,
            cx,
        );
        assert_eq!(
            state.read(cx).selected_value(),
            Some(&"c".into()),
            "the seed's row is selected: it appeared with the new rows"
        );

        reseed(
            &state,
            vec!["b".into(), "a".into(), "c".into()],
            None,
            window,
            cx,
        );
        assert_eq!(
            state.read(cx).selected_value(),
            Some(&"c".into()),
            "a seed naming no row leaves what the select shows"
        );

        reseed(&state, vec!["b".into()], None, window, cx);
        assert_eq!(
            state.read(cx).selected_value(),
            None,
            "a selection the new rows dropped is dropped"
        );
    });
}
