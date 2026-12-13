use super::*;
// --- the page regrouping (settings-window SW1) ---

#[test]
fn the_pages_partition_every_section_exactly_once() {
    // The pages are a view-only regrouping: the six section
    // pages each host exactly one Section — Profiles and
    // Keybindings host none — so every Section is exactly one
    // page's and the union is Section::ALL. Pinned so regrouping
    // can never drop or duplicate a card.
    assert_eq!(
        page_section(SettingsPage::Appearance),
        Some(Section::Appearance)
    );
    assert_eq!(page_section(SettingsPage::Window), Some(Section::Window));
    assert_eq!(page_section(SettingsPage::Tabs), Some(Section::Tabs));
    assert_eq!(
        page_section(SettingsPage::Dropdown),
        Some(Section::Dropdown)
    );
    assert_eq!(
        page_section(SettingsPage::Terminal),
        Some(Section::Terminal)
    );
    assert_eq!(
        page_section(SettingsPage::Advanced),
        Some(Section::Advanced)
    );
    assert_eq!(page_section(SettingsPage::Profiles), None);
    assert_eq!(page_section(SettingsPage::Keybindings), None);
    let across_pages: Vec<Section> = SettingsPage::ALL
        .iter()
        .filter_map(|page| page_section(*page))
        .collect();
    assert_eq!(across_pages.len(), Section::ALL.len());
    for section in Section::ALL {
        assert_eq!(
            across_pages
                .iter()
                .filter(|listed| **listed == section)
                .count(),
            1,
            "{section:?} must appear in exactly one page"
        );
    }
}

#[test]
fn nav_groups_are_terminal_then_profiles_then_plugins_in_page_order() {
    // The sidebar's headers: the General page leads the Terminal
    // group's seven section pages and the Side panel page (owner
    // feedback on the settings-general spec, 2026-12-06 — the
    // strip's first link is the page a new reader wants), then the
    // two manager pages under "Profiles & keys", then the
    // plugin-declared rows' page under "Plugins". The flattened list
    // is ALL — the page order the palette's Settings rows follow.
    assert_eq!(
        NAV_GROUPS,
        [
            (
                "Terminal",
                &[
                    SettingsPage::Advanced,
                    SettingsPage::Appearance,
                    SettingsPage::Window,
                    SettingsPage::Tabs,
                    SettingsPage::SidePanel,
                    SettingsPage::Dropdown,
                    SettingsPage::Terminal,
                    SettingsPage::AutoComplete,
                ][..],
            ),
            (
                "Profiles & keys",
                &[SettingsPage::Profiles, SettingsPage::Keybindings][..],
            ),
            ("Plugins", &[SettingsPage::Plugins][..]),
        ]
    );
    let flattened: Vec<SettingsPage> = NAV_GROUPS
        .iter()
        .flat_map(|(_, pages)| pages.iter().copied())
        .collect();
    assert_eq!(flattened, SettingsPage::ALL);
}

#[test]
fn page_group_names_the_header_each_page_sits_under() {
    // The per-page view of NAV_GROUPS: one lookup, no second copy
    // of the grouping.
    for (header, pages) in NAV_GROUPS {
        for page in pages {
            assert_eq!(page_group(*page), header, "{page:?}'s group");
        }
    }
}

#[test]
fn page_titles_are_the_strip_labels() {
    // The section pages title themselves after their section (the
    // card's heading is the page's label); the two manager pages
    // carry their own. The one exception is the Advanced page: the
    // strip names it General (settings-general spec) while its
    // section keeps the Advanced heading under the General block.
    // Hardcoded English like every label here — no fluent/i18n in
    // this repo.
    assert_eq!(page_title(SettingsPage::Appearance), "Appearance");
    assert_eq!(page_title(SettingsPage::Window), "Window");
    assert_eq!(page_title(SettingsPage::Tabs), "Tabs");
    assert_eq!(page_title(SettingsPage::SidePanel), "Side panel");
    assert_eq!(page_title(SettingsPage::Dropdown), "Dropdown");
    assert_eq!(page_title(SettingsPage::Terminal), "Terminal");
    assert_eq!(page_title(SettingsPage::Advanced), "General");
    assert_eq!(page_title(SettingsPage::Profiles), "Profiles");
    assert_eq!(page_title(SettingsPage::Keybindings), "Keybindings");
}

/// The Side panel page (rail-settings spec, left-rail spec) carries
/// two switches and two lists that are no section card's keys: it
/// hosts no `Section`, and no `Section` lists any of its keys, so
/// their arrival leaves the section partition (the exactly-once pins
/// below) untouched.
#[test]
fn the_side_panel_page_hosts_no_section_and_no_section_lists_its_key() {
    assert_eq!(page_section(SettingsPage::SidePanel), None);
    assert!(
        !Section::ALL
            .iter()
            .flat_map(|section| section.keys())
            .any(|key| matches!(
                key,
                ConfigKey::PanelRailEnabled
                    | ConfigKey::PanelRailSections
                    | ConfigKey::LeftRailEnabled
                    | ConfigKey::LeftRailSections
            )),
        "the rails' keys sit outside the section map, like `onboarding_dismissed`"
    );
}

#[test]
fn a_close_clears_the_buffer_for_a_fresh_reopen() {
    // The close-clears rule the window carries: the buffer's own
    // `clear` is the whole story — the next open renders purely
    // from config, the reopen-fresh rule. A hide preserves by
    // default: nothing runs, the drafts stand for the next show.
    let config = DropTermConfig::default();
    let mut buffer = SettingsBuffer::default();
    buffer.set_text(TextField::Shell, "/bin/tcsh".to_string());
    buffer.set_slider(ConfigKey::Opacity, 42.0);
    buffer.clear();
    assert_eq!(
        buffer.text(TextField::Shell, &config),
        config.shell.clone().unwrap_or_default()
    );
    assert_eq!(
        buffer.slider_value(ConfigKey::Opacity, &config),
        f32::from(config.opacity)
    );
}

#[test]
fn the_exactly_once_count_is_46() {
    // One planned-write variant per exposed key, each in exactly one
    // section: forty-six rows across the eleven pages (the
    // scrollbar's row, terminal-scrollbar spec); macOS and Windows add
    // the summon hotkey's row (macos-hotkey mh-4) and the login
    // entry's switch (windows-hotkey P58, mac-login).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    assert_eq!(section_keys().len(), 48);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert_eq!(section_keys().len(), 46);
}

/// The window lists eleven pages and no Status bar page
/// (panel-bands PB17): the old band's rows went with the bar, and the
/// chips band answers to no key.
#[test]
fn the_window_lists_eleven_pages_and_no_status_bar_page() {
    assert_eq!(SettingsPage::ALL.len(), 11, "the pages, in page order");
    assert!(
        !SettingsPage::ALL
            .iter()
            .any(|page| page_title(*page) == "Status bar"),
        "no page is the old band's"
    );
    let nav: Vec<SettingsPage> = NAV_GROUPS
        .iter()
        .flat_map(|(_, pages)| pages.iter().copied())
        .collect();
    assert_eq!(nav, SettingsPage::ALL, "the nav lists those eleven");
}

#[test]
fn the_control_map_covers_every_exposed_key_exactly_once_and_never_output() {
    // One planned-write variant per config key — the writer side of
    // the control→key map — each landing in exactly one section.
    let writers = [
        PlannedWrite::HeightPercent(40),
        PlannedWrite::WidthPercent(100),
        PlannedWrite::HAlign(HAlign::Center),
        PlannedWrite::Edge(Edge::Top),
        PlannedWrite::FontName(String::new()),
        PlannedWrite::FontSize(14),
        PlannedWrite::Opacity(100),
        PlannedWrite::HideOnFocusLoss(true),
        PlannedWrite::SessionPersistenceEnabled(true),
        PlannedWrite::SlideAnimationEnabled(true),
        PlannedWrite::BellNotificationEnabled(true),
        PlannedWrite::CommandFinishNotificationEnabled(true),
        PlannedWrite::CommandFinishNotificationAfterSecs(5),
        PlannedWrite::InputMode(InputMode::Native),
        PlannedWrite::InputGhost(true),
        PlannedWrite::InputMenu(true),
        PlannedWrite::InputAutoPopup(true),
        PlannedWrite::InputDescriptions(true),
        PlannedWrite::InputBadges(true),
        PlannedWrite::InputIcons(true),
        PlannedWrite::InputArgumentHint(true),
        PlannedWrite::InputCompactRows(false),
        PlannedWrite::AutosuggestionsPathsEnabled(true),
        PlannedWrite::AutosuggestionsCommandsEnabled(true),
        PlannedWrite::AutosuggestionsCompletionsExtended(true),
        PlannedWrite::AutosuggestionsDelayMs(0),
        PlannedWrite::ImagesEnabled(true),
        PlannedWrite::ScrollbarVisible(true),
        PlannedWrite::ShellIntegration(true),
        PlannedWrite::HideButtonEnabled(true),
        PlannedWrite::NewTabAfterCurrent(true),
        PlannedWrite::NewTabCwd(NewTabCwd::Inherit),
        PlannedWrite::CloseConfirmationEnabled(true),
        PlannedWrite::DefaultCwd(None),
        PlannedWrite::Shell(String::new()),
        PlannedWrite::Args(Vec::new()),
        PlannedWrite::ScrollbackLines(10_000),
        PlannedWrite::Layer(Layer::Overlay),
        PlannedWrite::KeyboardMode(KeyboardMode::Exclusive),
        PlannedWrite::RespectPanel(true),
        PlannedWrite::ColorSchemeDark(String::new()),
        PlannedWrite::ColorSchemeLight(String::new()),
        PlannedWrite::ThemePreference(ThemePreference::System),
        // The three background rows (pane-background): the path
        // writes through `Option` like `default_cwd`, the fit is the
        // bare enum, the opacity rides the clamp band.
        PlannedWrite::BackgroundImage(None),
        PlannedWrite::BackgroundImageMode(BackgroundImageMode::Cover),
        PlannedWrite::BackgroundImageOpacity(100),
        // The summon hotkey's write (macos-hotkey mh-4; Windows's
        // twin is windows-hotkey task 4's).
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        PlannedWrite::Hotkey(String::new()),
        // The login entry's write (windows-hotkey P58; macOS's seat is
        // mac-login's): the seat exists wherever the entry can, so the
        // twin gates the same way.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        PlannedWrite::StartAtLogin(false),
    ];
    let keys = section_keys();
    assert_eq!(keys.len(), writers.len());
    for writer in &writers {
        let occurrences = keys.iter().filter(|key| **key == writer.key()).count();
        assert_eq!(
            occurrences,
            1,
            "{} missing from or duplicated in the section map",
            writer.key().key_name()
        );
    }
    // `output` is not writable from the UI.
    assert!(keys.iter().all(|key| key.key_name() != "output"));
}

#[test]
fn key_names_match_the_config_file_fields() {
    // The file-format contract: each key's name is the spelling
    // its `DropTermConfig` field serializes as, so a
    // `handler.set(key_name(), …)` merges with a hand-edited file.
    let expected = [
        (ConfigKey::HeightPercent, "height_percent"),
        (ConfigKey::WidthPercent, "width_percent"),
        (ConfigKey::HAlign, "h_align"),
        (ConfigKey::Edge, "edge"),
        (ConfigKey::FontName, "font_name"),
        (ConfigKey::FontSize, "font_size"),
        (ConfigKey::Opacity, "opacity"),
        (ConfigKey::HideOnFocusLoss, "hide_on_focus_loss"),
        (
            ConfigKey::SessionPersistenceEnabled,
            "session_persistence_enabled",
        ),
        (ConfigKey::SlideAnimationEnabled, "slide_animation_enabled"),
        (
            ConfigKey::BellNotificationEnabled,
            "bell_notification_enabled",
        ),
        (
            ConfigKey::CommandFinishNotificationEnabled,
            "command_finish_notification_enabled",
        ),
        (
            ConfigKey::CommandFinishNotificationAfterSecs,
            "command_finish_notification_after_secs",
        ),
        (ConfigKey::InputMode, "input_mode"),
        (ConfigKey::InputGhost, "input_ghost"),
        (ConfigKey::InputMenu, "input_menu"),
        (ConfigKey::InputAutoPopup, "input_auto_popup"),
        (ConfigKey::InputDescriptions, "input_descriptions"),
        (ConfigKey::InputBadges, "input_badges"),
        (ConfigKey::InputIcons, "input_icons"),
        (ConfigKey::InputArgumentHint, "input_argument_hint"),
        (ConfigKey::InputCompactRows, "input_compact_rows"),
        (
            ConfigKey::AutosuggestionsPathsEnabled,
            "autosuggestions_paths_enabled",
        ),
        (
            ConfigKey::AutosuggestionsCommandsEnabled,
            "autosuggestions_commands_enabled",
        ),
        (
            ConfigKey::AutosuggestionsCompletionsExtended,
            "autosuggestions_completions_extended",
        ),
        (
            ConfigKey::AutosuggestionsDelayMs,
            "autosuggestions_delay_ms",
        ),
        (ConfigKey::HideButtonEnabled, "hide_button_enabled"),
        (ConfigKey::NewTabAfterCurrent, "new_tab_after_current"),
        (ConfigKey::NewTabCwd, "new_tab_cwd"),
        (ConfigKey::DefaultCwd, "default_cwd"),
        (
            ConfigKey::CloseConfirmationEnabled,
            "close_confirmation_enabled",
        ),
        (ConfigKey::Shell, "shell"),
        (ConfigKey::Args, "args"),
        (ConfigKey::ScrollbackLines, "scrollback_lines"),
        (ConfigKey::ScrollbarVisible, "scrollbar_visible"),
        (ConfigKey::Layer, "layer"),
        (ConfigKey::KeyboardMode, "keyboard_mode"),
        (ConfigKey::RespectPanel, "respect_panel"),
        (ConfigKey::ColorSchemeDark, "color_scheme_dark"),
        (ConfigKey::ColorSchemeLight, "color_scheme_light"),
        (ConfigKey::ThemePreference, "theme_preference"),
        (ConfigKey::BackgroundImage, "background_image"),
        (ConfigKey::BackgroundImageMode, "background_image_mode"),
        (
            ConfigKey::BackgroundImageOpacity,
            "background_image_opacity",
        ),
        (ConfigKey::OnboardingDismissed, "onboarding_dismissed"),
        (ConfigKey::GnomeExtensionAsked, "gnome_extension_asked"),
        (
            ConfigKey::OnboardingAutocompleteSettled,
            "onboarding_autocomplete_settled",
        ),
        (
            ConfigKey::OnboardingPluginsSettled,
            "onboarding_plugins_settled",
        ),
        (ConfigKey::PanelRailEnabled, "panel_rail_enabled"),
        (ConfigKey::PanelRailSections, "panel_rail_sections"),
        (ConfigKey::PanelRailWidthPx, "panel_rail_width_px"),
        (ConfigKey::LeftRailEnabled, "left_rail_enabled"),
        (ConfigKey::LeftRailSections, "left_rail_sections"),
        (ConfigKey::LeftRailWidthPx, "left_rail_width_px"),
        (ConfigKey::StartAtLogin, "start_at_login"),
        (
            ConfigKey::OnboardingStartAtLoginSettled,
            "onboarding_start_at_login_settled",
        ),
    ];
    for (key, name) in expected {
        assert_eq!(key.key_name(), name);
    }
}

#[test]
fn height_writes_clamp_into_the_band() {
    assert_eq!(clamp_height_percent(0), MIN_HEIGHT_PERCENT);
    assert_eq!(clamp_height_percent(9), MIN_HEIGHT_PERCENT);
    assert_eq!(clamp_height_percent(10), MIN_HEIGHT_PERCENT);
    assert_eq!(clamp_height_percent(60), 60);
    assert_eq!(clamp_height_percent(100), MAX_HEIGHT_PERCENT);
    assert_eq!(clamp_height_percent(255), MAX_HEIGHT_PERCENT);
}

#[test]
fn width_writes_clamp_into_the_band() {
    assert_eq!(clamp_width_percent(0), MIN_WIDTH_PERCENT);
    assert_eq!(clamp_width_percent(29), MIN_WIDTH_PERCENT);
    assert_eq!(clamp_width_percent(30), MIN_WIDTH_PERCENT);
    assert_eq!(clamp_width_percent(60), 60);
    assert_eq!(clamp_width_percent(100), MAX_WIDTH_PERCENT);
    assert_eq!(clamp_width_percent(255), MAX_WIDTH_PERCENT);
}

#[test]
fn opacity_writes_clamp_to_at_most_100() {
    // Zero is valid (fully transparent), so only the upper bound
    // clamps — mirroring `DropTermConfig::clamped`.
    assert_eq!(clamp_opacity(0), 0);
    assert_eq!(clamp_opacity(50), 50);
    assert_eq!(clamp_opacity(100), 100);
    assert_eq!(clamp_opacity(101), 100);
    assert_eq!(clamp_opacity(255), 100);
}

#[test]
fn planned_writes_clamp_the_ranged_keys_and_pass_others_through() {
    assert_eq!(
        PlannedWrite::HeightPercent(255).clamped(),
        PlannedWrite::HeightPercent(MAX_HEIGHT_PERCENT)
    );
    assert_eq!(
        PlannedWrite::WidthPercent(0).clamped(),
        PlannedWrite::WidthPercent(MIN_WIDTH_PERCENT)
    );
    assert_eq!(
        PlannedWrite::Opacity(255).clamped(),
        PlannedWrite::Opacity(100)
    );
    // Keys without a documented range pass through byte-identical.
    let unchanged = PlannedWrite::FontSize(999);
    assert_eq!(unchanged.clamped(), unchanged);
    let enum_key = PlannedWrite::Layer(Layer::Top);
    assert_eq!(enum_key.clamped(), enum_key);
}
