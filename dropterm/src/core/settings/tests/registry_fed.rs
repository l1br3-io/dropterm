use super::*;
// --- registry-fed scheme dropdowns ---

#[test]
fn scheme_keys_sit_in_appearance_after_opacity_and_leave_advanced() {
    // The two scheme rows land in Appearance after Opacity, the
    // theme preference closes the scheme cluster, and the three
    // background rows close the section after it (pane-background) —
    // the scheme pin untouched; Advanced keeps the
    // compositor-negotiation knobs behind it.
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
    assert_eq!(
        Section::Advanced.keys(),
        &[
            ConfigKey::RespectPanel,
            ConfigKey::Layer,
            ConfigKey::KeyboardMode,
        ]
    );
}

#[test]
fn the_terminal_card_joins_the_bell_after_scrollback() {
    // The Terminal card: the global shell defaults every profile
    // falls back to — shell, arguments, and the plain spawn's
    // default directory (default-spawn DS-1) — with the bell and
    // its finished-command sibling, terminal behavior, last. The
    // prompt-line surfaces moved to their own card (rich-input
    // RI-1): the culled three are gone, the provider knobs ride the
    // Auto complete card below.
    assert_eq!(
        Section::Terminal.keys(),
        &[
            ConfigKey::Shell,
            ConfigKey::Args,
            ConfigKey::DefaultCwd,
            ConfigKey::ScrollbackLines,
            ConfigKey::ScrollbarVisible,
            ConfigKey::BellNotificationEnabled,
            ConfigKey::CommandFinishNotificationEnabled,
            ConfigKey::CommandFinishNotificationAfterSecs,
            ConfigKey::ImagesEnabled,
            ConfigKey::ShellIntegration,
        ]
    );
    assert_eq!(
        Section::AutoComplete.keys(),
        &[
            ConfigKey::InputMode,
            ConfigKey::InputGhost,
            ConfigKey::InputMenu,
            ConfigKey::InputAutoPopup,
            ConfigKey::InputDescriptions,
            ConfigKey::InputBadges,
            ConfigKey::InputIcons,
            ConfigKey::InputArgumentHint,
            ConfigKey::InputCompactRows,
            ConfigKey::AutosuggestionsPathsEnabled,
            ConfigKey::AutosuggestionsCommandsEnabled,
            ConfigKey::AutosuggestionsCompletionsExtended,
            ConfigKey::AutosuggestionsDelayMs,
        ]
    );
    assert_eq!(
        toggle_write(ConfigKey::BellNotificationEnabled, false),
        Some(PlannedWrite::BellNotificationEnabled(false))
    );
    // The integration's kill switch rides the Terminal card too —
    // the toggle is the one write path (SI-1: vocabulary first, no
    // behavior behind it yet).
    assert_eq!(
        toggle_write(ConfigKey::ShellIntegration, false),
        Some(PlannedWrite::ShellIntegration(false))
    );
    // The scrollbar's toggle rides the scroll family's rows
    // (terminal-scrollbar spec): the strip stands or leaves live.
    assert_eq!(
        toggle_write(ConfigKey::ScrollbarVisible, false),
        Some(PlannedWrite::ScrollbarVisible(false))
    );
    // The ghost's own toggle rides the Auto complete card, flipping
    // live through the same single planned-write path — and the path
    // provider's own toggle rides beside it.
    assert_eq!(
        toggle_write(ConfigKey::InputGhost, false),
        Some(PlannedWrite::InputGhost(false))
    );
    assert_eq!(
        toggle_write(ConfigKey::AutosuggestionsPathsEnabled, false),
        Some(PlannedWrite::AutosuggestionsPathsEnabled(false))
    );
    assert_eq!(
        toggle_write(ConfigKey::AutosuggestionsCommandsEnabled, false),
        Some(PlannedWrite::AutosuggestionsCommandsEnabled(false))
    );
}

#[test]
fn the_dropdown_card_hosts_the_dropdown_mechanics() {
    // The Dropdown page: the drop-down's own mechanics — the
    // focus-loss hide and the slide; macOS adds the summon hotkey's
    // row (macos-hotkey mh-4). The drawer's click-close row retired
    // with the drawer (settings-window SW6), and the Settings
    // window's coexist sever with the window (settings-popup R5).
    // The card carries the login entry's switch after the summon
    // hotkey's row wherever the entry can exist: the Windows Run key
    // (windows-hotkey P58, W10) and the macOS LaunchAgents plist
    // (mac-login). The switch's label names its OS's entry.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        // The switch's label names its OS's entry: macOS signs in to
        // no "Windows" (mac-login).
        #[cfg(target_os = "macos")]
        const START_AT_LOGIN_LABEL: &str = "Start at login";
        #[cfg(not(target_os = "macos"))]
        const START_AT_LOGIN_LABEL: &str = "Start with Windows";
        assert_eq!(
            Section::Dropdown.keys(),
            &[
                ConfigKey::HideOnFocusLoss,
                ConfigKey::SlideAnimationEnabled,
                ConfigKey::Hotkey,
                ConfigKey::StartAtLogin
            ]
        );
        assert_eq!(ConfigKey::StartAtLogin.label(), START_AT_LOGIN_LABEL);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert_eq!(
        Section::Dropdown.keys(),
        &[ConfigKey::HideOnFocusLoss, ConfigKey::SlideAnimationEnabled]
    );
}

#[test]
fn close_confirmation_joins_the_tabs_card() {
    // Close-confirm criterion 1's toggle home: the "Confirm
    // closing a tab with a running process" row sits in the Tabs
    // card (its full key list pinned by the Tabs-card test
    // above); its flip commits the config bool through the single
    // PlannedWrite path, under the field's exact file spelling.
    assert_eq!(
        ConfigKey::CloseConfirmationEnabled.label(),
        "Confirm closing a tab with a running process"
    );
    assert_eq!(
        ConfigKey::CloseConfirmationEnabled.key_name(),
        "close_confirmation_enabled"
    );
    assert_eq!(
        toggle_write(ConfigKey::CloseConfirmationEnabled, true),
        Some(PlannedWrite::CloseConfirmationEnabled(true))
    );
    assert_eq!(
        toggle_write(ConfigKey::CloseConfirmationEnabled, false),
        Some(PlannedWrite::CloseConfirmationEnabled(false))
    );
    assert_eq!(
        toggle_write(ConfigKey::CloseConfirmationEnabled, true)
            .expect("a toggle key always plans a write")
            .key(),
        ConfigKey::CloseConfirmationEnabled
    );
}

/// The hide button's switch joins the Tabs card (close-button R3):
/// its flip commits the config bool through the single `PlannedWrite`
/// path, under the field's exact file spelling.
#[test]
fn the_hide_button_joins_the_tabs_card() {
    assert_eq!(ConfigKey::HideButtonEnabled.label(), "Show the hide button");
    assert_eq!(
        ConfigKey::HideButtonEnabled.key_name(),
        "hide_button_enabled"
    );
    assert_eq!(
        toggle_write(ConfigKey::HideButtonEnabled, true),
        Some(PlannedWrite::HideButtonEnabled(true))
    );
    assert_eq!(
        toggle_write(ConfigKey::HideButtonEnabled, false),
        Some(PlannedWrite::HideButtonEnabled(false))
    );
    assert_eq!(
        toggle_write(ConfigKey::HideButtonEnabled, true)
            .expect("a toggle key always plans a write")
            .key(),
        ConfigKey::HideButtonEnabled
    );
}

/// The Side panel page's switch (rail-settings spec). `toggle_write`
/// falls through to `None` for a key it does not name, so its arm is
/// pinned: a switch without it would write nothing, whatever the
/// user pressed.
#[test]
fn the_rail_gate_s_switch_plans_its_write_under_its_own_spelling() {
    assert_eq!(ConfigKey::PanelRailEnabled.key_name(), "panel_rail_enabled");
    assert_eq!(ConfigKey::PanelRailEnabled.label(), "Show the side panel");
    assert_eq!(
        toggle_write(ConfigKey::PanelRailEnabled, true),
        Some(PlannedWrite::PanelRailEnabled(true))
    );
    assert_eq!(
        toggle_write(ConfigKey::PanelRailEnabled, false),
        Some(PlannedWrite::PanelRailEnabled(false))
    );
    assert_eq!(
        toggle_write(ConfigKey::PanelRailEnabled, true)
            .expect("a toggle key always plans a write")
            .key(),
        ConfigKey::PanelRailEnabled
    );
}

/// The Side panel page's list key (rail-settings RT4): it spells the
/// config field, applies live, and is no toggle, since a whole list is
/// not a switch. `toggle_write` answers `None` for a key it does not
/// name, and here that silence is the right answer, so it is pinned.
#[test]
fn the_rail_list_s_key_is_no_toggle_and_reads_as_the_page_s_list() {
    assert_eq!(
        ConfigKey::PanelRailSections.key_name(),
        "panel_rail_sections"
    );
    assert_eq!(ConfigKey::PanelRailSections.label(), "Side panel sections");
    assert_eq!(
        apply_timing(ConfigKey::PanelRailSections),
        ApplyTiming::Live
    );
    assert_eq!(toggle_write(ConfigKey::PanelRailSections, true), None);
    assert_eq!(
        PlannedWrite::PanelRailSections(Vec::new()).key(),
        ConfigKey::PanelRailSections
    );
}

/// The left side panel's switch (left-rail spec), the right's shape.
/// `toggle_write` falls through to `None` for a key it does not name,
/// so its arm is pinned: the switch would write nothing without it.
#[test]
fn the_left_rail_gate_s_switch_plans_its_write_under_its_own_spelling() {
    assert_eq!(ConfigKey::LeftRailEnabled.key_name(), "left_rail_enabled");
    assert_eq!(
        ConfigKey::LeftRailEnabled.label(),
        "Show the left side panel"
    );
    assert_eq!(apply_timing(ConfigKey::LeftRailEnabled), ApplyTiming::Live);
    assert_eq!(
        toggle_write(ConfigKey::LeftRailEnabled, true),
        Some(PlannedWrite::LeftRailEnabled(true))
    );
    assert_eq!(
        toggle_write(ConfigKey::LeftRailEnabled, false),
        Some(PlannedWrite::LeftRailEnabled(false))
    );
    assert_eq!(
        PlannedWrite::LeftRailEnabled(true).key(),
        ConfigKey::LeftRailEnabled
    );
}

/// The at-once step for the left rail's gate (left-rail spec, RT2's
/// shape): the planned value lands on the running config, and the
/// write answers `true`. `apply_live` answers `false` for a key that
/// is neither a rail key nor the login entry's switch, as the pin
/// below it holds.
#[test]
fn apply_live_lands_the_left_rail_gate_on_a_running_config() {
    let mut config = DropTermConfig::default();
    assert!(!config.left_rail_enabled, "the gate starts off");
    assert!(
        PlannedWrite::LeftRailEnabled(true).apply_live(&mut config),
        "the left rail's gate is a rail key"
    );
    assert!(config.left_rail_enabled, "the planned value landed");
}

/// The left rail gate's write lands under its own field and keeps the
/// rest of the section file as the file had it (left-rail spec): one
/// switch press must never read as a reset of anything else.
#[test]
fn a_left_rail_gate_write_persists_its_key_and_keeps_the_rest() {
    let dir = TempDir::new("left-rail-gate-write");
    std::fs::write(dir.join("config.ron"), "(height_percent: 70)").expect("seed section");

    PlannedWrite::LeftRailEnabled(true)
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the left rail gate");

    let loaded = DropTermConfig::load_from(&dir.0);
    assert!(loaded.left_rail_enabled, "the gate lands");
    assert_eq!(loaded.height_percent, 70, "the file's own value is kept");
}

/// The left side panel's list key (left-rail spec), RT4's shape: it
/// spells the config field, applies live, and is no toggle, since a
/// whole list is not a switch. `toggle_write` answers `None` for a key
/// it does not name, and here that silence is the right answer.
#[test]
fn the_left_rail_list_s_key_is_no_toggle_and_reads_as_the_page_s_list() {
    assert_eq!(ConfigKey::LeftRailSections.key_name(), "left_rail_sections");
    assert_eq!(
        ConfigKey::LeftRailSections.label(),
        "Left side panel sections"
    );
    assert_eq!(apply_timing(ConfigKey::LeftRailSections), ApplyTiming::Live);
    assert_eq!(toggle_write(ConfigKey::LeftRailSections, true), None);
    assert_eq!(
        PlannedWrite::LeftRailSections(Vec::new()).key(),
        ConfigKey::LeftRailSections
    );
}

/// A left list write lands under its own field as the whole list, and
/// lands on the running config through the at-once step, like the
/// right list's (left-rail spec, RT4's shape).
#[test]
fn a_left_rail_list_write_persists_its_list_and_lands_on_a_running_config() {
    let list = vec!["notes".to_owned(), "scratch".to_owned()];
    let dir = TempDir::new("left-rail-list-write");
    PlannedWrite::LeftRailSections(list.clone())
        .persist(&dir.0, &DropTermConfig::default())
        .expect("persist the left rail list");
    assert_eq!(
        DropTermConfig::load_from(&dir.0).left_rail_sections,
        Some(list.clone()),
        "the file holds the whole list"
    );

    let mut config = DropTermConfig::default();
    assert!(
        PlannedWrite::LeftRailSections(list.clone()).apply_live(&mut config),
        "the left rail list is a rail key"
    );
    assert_eq!(config.left_rail_sections, Some(list));
}
