use super::*;
// --- the Tabs card ---

/// The Tabs card after the strip's rows left it (panel-bands PB17):
/// the hide button's switch leads (close-button R3), then new-tab
/// placement and its default directory, close confirmation, and
/// session persistence. The band's own rules took the strip's four.
#[test]
fn the_tabs_card_lists_the_hide_button_then_its_four_surviving_keys() {
    assert_eq!(
        Section::Tabs.keys(),
        &[
            ConfigKey::HideButtonEnabled,
            ConfigKey::NewTabAfterCurrent,
            ConfigKey::NewTabCwd,
            ConfigKey::CloseConfirmationEnabled,
            ConfigKey::SessionPersistenceEnabled,
        ]
    );
    assert_eq!(
        ConfigKey::NewTabAfterCurrent.label(),
        "New tabs after current tab"
    );
    assert_eq!(
        toggle_write(ConfigKey::NewTabAfterCurrent, false),
        Some(PlannedWrite::NewTabAfterCurrent(false))
    );
}

#[test]
fn scheme_dropdown_options_are_the_registry_and_every_option_resolves() {
    let options = crate::core::theme_source::scheme_names();
    // Twelve shipped schemes, GitHub pair first (the defaults) —
    // the picker's order is the registry's order.
    assert_eq!(options.len(), 12);
    assert_eq!(
        options.first(),
        Some(&crate::core::theme_source::GITHUB_THEME_DARK)
    );
    assert_eq!(
        options.get(1),
        Some(&crate::core::theme_source::GITHUB_THEME_LIGHT)
    );
    // What the picker offers is exactly what `by_name` serves, so
    // a pick can never name a scheme lookup would reject.
    for name in &options {
        assert!(
            crate::core::theme_source::by_name(name).is_some(),
            "{name:?} does not resolve"
        );
    }
}

#[test]
fn scheme_dropdown_picks_commit_registry_names_only() {
    // A pick commits exactly the option's name — the control can
    // never invent or misspell a value.
    assert_eq!(
        dropdown_write(ConfigKey::ColorSchemeDark, 0, &[]),
        Some(PlannedWrite::ColorSchemeDark("GitHub Dark".to_string()))
    );
    assert_eq!(
        dropdown_write(ConfigKey::ColorSchemeLight, 4, &[]),
        Some(PlannedWrite::ColorSchemeLight("Dracula".to_string()))
    );
    // Out of range (including exactly len) rejects instead of
    // panicking — no index past the table commits anything.
    let len = crate::core::theme_source::scheme_names().len();
    assert_eq!(dropdown_write(ConfigKey::ColorSchemeDark, len, &[]), None);
}

#[test]
fn scheme_selection_opens_on_the_config_name_and_unknowns_select_nothing() {
    let mut config = DropTermConfig::default();
    // Defaults are the GitHub pair — the registry's first two
    // entries — so both dropdowns open on a real selection.
    assert_eq!(
        dropdown_selected(ConfigKey::ColorSchemeDark, &config, &[]),
        Some(0)
    );
    assert_eq!(
        dropdown_selected(ConfigKey::ColorSchemeLight, &config, &[]),
        Some(1)
    );
    // A committed name selects its registry position.
    config.color_scheme_dark = "Dracula".to_string();
    assert_eq!(
        dropdown_selected(ConfigKey::ColorSchemeDark, &config, &[]),
        Some(4)
    );
    // An unknown name (stale, hand-typed, renamed upstream) shows
    // no selection — the control never invents one, while
    // `active_colors` keeps serving the GitHub fallback.
    config.color_scheme_dark = "Tokyo Night".to_string();
    assert_eq!(
        dropdown_selected(ConfigKey::ColorSchemeDark, &config, &[]),
        None
    );
}

#[test]
fn slider_release_commits_the_ranged_keys_clamped() {
    // A stale or malformed buffered slider value can never
    // persist out of range.
    assert_eq!(
        slider_release_write(ConfigKey::HeightPercent, 250.0),
        Some(PlannedWrite::HeightPercent(MAX_HEIGHT_PERCENT))
    );
    assert_eq!(
        slider_release_write(ConfigKey::WidthPercent, 1.0),
        Some(PlannedWrite::WidthPercent(MIN_WIDTH_PERCENT))
    );
    assert_eq!(
        slider_release_write(ConfigKey::Opacity, 300.0),
        Some(PlannedWrite::Opacity(100))
    );
    assert_eq!(
        slider_release_write(ConfigKey::FontSize, 13.6),
        Some(PlannedWrite::FontSize(14))
    );
    // The image opacity rides the same clamp as the surface's own
    // (pane-background): release rounds, then clamps to at most 100.
    assert_eq!(
        slider_release_write(ConfigKey::BackgroundImageOpacity, 300.0),
        Some(PlannedWrite::BackgroundImageOpacity(100))
    );
    assert_eq!(
        slider_release_write(ConfigKey::BackgroundImageOpacity, 40.4),
        Some(PlannedWrite::BackgroundImageOpacity(40))
    );
}

#[test]
fn slider_release_rejects_keys_without_sliders() {
    assert!(slider_release_write(ConfigKey::Shell, 1.0).is_none());
    assert!(slider_release_write(ConfigKey::Layer, 0.0).is_none());
}

#[test]
fn buffer_text_falls_back_to_the_config_value() {
    let config = DropTermConfig::default();
    let buffer = SettingsBuffer::default();
    assert_eq!(buffer.text(TextField::Args, &config), "");
    assert_eq!(buffer.text(TextField::ScrollbackLines, &config), "10000");
    // The background path shows the stored path verbatim, empty for
    // `None` — the `default_cwd` display shape (pane-background).
    assert_eq!(buffer.text(TextField::BackgroundImage, &config), "");
    let with_image = DropTermConfig {
        background_image: Some(PathBuf::from("~/wall.jpg")),
        ..DropTermConfig::default()
    };
    assert_eq!(
        buffer.text(TextField::BackgroundImage, &with_image),
        "~/wall.jpg"
    );
}

#[test]
fn buffer_text_draft_wins_until_it_is_cleared() {
    let config = DropTermConfig::default();
    let mut buffer = SettingsBuffer::default();
    buffer.set_text(TextField::Args, "-l -i".to_string());
    assert_eq!(buffer.text(TextField::Args, &config), "-l -i");
    buffer.clear_text(TextField::Args);
    assert_eq!(buffer.text(TextField::Args, &config), "");
}

#[test]
fn buffer_slider_value_falls_back_to_the_config_value() {
    let config = DropTermConfig {
        height_percent: 40,
        ..DropTermConfig::default()
    };
    let mut buffer = SettingsBuffer::default();
    assert_eq!(buffer.slider_value(ConfigKey::HeightPercent, &config), 40.0);
    buffer.set_slider(ConfigKey::HeightPercent, 77.0);
    assert_eq!(buffer.slider_value(ConfigKey::HeightPercent, &config), 77.0);
}

#[test]
fn clearing_the_buffer_restores_full_config_fallback() {
    // Reopen freshness: nothing a previous window session
    // buffered survives into a reopened window.
    let config = DropTermConfig::default();
    let mut buffer = SettingsBuffer::default();
    buffer.set_text(TextField::Shell, "/bin/tcsh".to_string());
    buffer.set_slider(ConfigKey::Opacity, 12.0);
    buffer.clear();
    assert_eq!(buffer.text(TextField::Shell, &config), "");
    assert_eq!(buffer.slider_value(ConfigKey::Opacity, &config), 100.0);
}

#[test]
fn buffer_shell_text_shows_empty_for_an_unconfigured_shell() {
    // The *placeholder* carries resolved_shell(); the input's own
    // content stays faithful to the file — empty means unset.
    let config = DropTermConfig::default();
    assert_eq!(
        SettingsBuffer::default().text(TextField::Shell, &config),
        ""
    );
}
