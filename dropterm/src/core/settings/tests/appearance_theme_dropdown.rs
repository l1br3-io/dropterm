use super::*;
// --- the Appearance theme dropdown ---

#[test]
fn theme_preference_sits_in_appearance_after_the_scheme_rows() {
    // The "Application theme" row lands after the scheme rows, and
    // the three background rows close the section behind it
    // (pane-background G2).
    assert_eq!(
        Section::Appearance.keys(),
        &[
            ConfigKey::FontName,
            ConfigKey::FontSize,
            ConfigKey::Opacity,
            ConfigKey::ColorSchemeDark,
            ConfigKey::ColorSchemeLight,
            ConfigKey::ThemePreference,
            ConfigKey::BackgroundImage,
            ConfigKey::BackgroundImageMode,
            ConfigKey::BackgroundImageOpacity,
        ]
    );
    assert_eq!(ConfigKey::ThemePreference.label(), "Application theme");
}

#[test]
fn theme_preference_options_are_exactly_follow_system_dark_light() {
    // Follow system first, so the default config's selection is
    // index 0.
    assert_eq!(
        THEME_PREFERENCE_OPTIONS,
        &[
            (ThemePreference::System, "Follow system"),
            (ThemePreference::Dark, "Dark"),
            (ThemePreference::Light, "Light"),
        ]
    );
}

#[test]
fn theme_preference_picks_round_trip_and_out_of_range_rejects() {
    // A pick commits exactly its variant — the control can never
    // invent a value; indices past the table (including exactly
    // len) reject instead of panicking.
    assert_eq!(
        dropdown_write(ConfigKey::ThemePreference, 0, &[]),
        Some(PlannedWrite::ThemePreference(ThemePreference::System))
    );
    assert_eq!(
        dropdown_write(ConfigKey::ThemePreference, 1, &[]),
        Some(PlannedWrite::ThemePreference(ThemePreference::Dark))
    );
    assert_eq!(
        dropdown_write(ConfigKey::ThemePreference, 2, &[]),
        Some(PlannedWrite::ThemePreference(ThemePreference::Light))
    );
    assert_eq!(dropdown_write(ConfigKey::ThemePreference, 3, &[]), None);
    assert_eq!(dropdown_write(ConfigKey::ThemePreference, 99, &[]), None);
}

#[test]
fn theme_preference_selection_mirrors_the_config_value() {
    // Default config → Follow system → Some(0); every committed
    // variant re-selects its own position.
    let mut config = DropTermConfig::default();
    assert_eq!(
        dropdown_selected(ConfigKey::ThemePreference, &config, &[]),
        Some(0)
    );
    config.theme_preference = ThemePreference::Dark;
    assert_eq!(
        dropdown_selected(ConfigKey::ThemePreference, &config, &[]),
        Some(1)
    );
    config.theme_preference = ThemePreference::Light;
    assert_eq!(
        dropdown_selected(ConfigKey::ThemePreference, &config, &[]),
        Some(2)
    );
}

#[test]
fn the_window_card_carries_the_geometry_four() {
    // The Window card: the four keys describing the window's
    // shape, formerly the Geometry card minus the tab-bar
    // position (which leads the Tabs card below).
    assert_eq!(
        Section::Window.keys(),
        &[
            ConfigKey::HeightPercent,
            ConfigKey::WidthPercent,
            ConfigKey::HAlign,
            ConfigKey::Edge,
        ]
    );
}
