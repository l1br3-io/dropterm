// SPDX-License-Identifier: GPL-3.0-only

//! The writes: what a control commits, when it takes effect, the drafts buffered until it does.

use super::profiles::parse_cwd;
use super::{
    BackgroundImageMode, ConfigKey, DropTermConfig, Edge, HAlign, HashMap, InputMode, KeyboardMode,
    Layer, MAX_HEIGHT_PERCENT, MAX_WIDTH_PERCENT, MIN_HEIGHT_PERCENT, MIN_RAIL_WIDTH,
    MIN_WIDTH_PERCENT, NewTabCwd, Path, PathBuf, SETTINGS_FILE, ThemePreference, UserScheme, io,
    merged_scheme_names, store,
};

impl ConfigKey {
    /// The cosmic-config entry field name this key persists under —
    /// the exact spelling `DropTermConfig`'s field serializes as, and
    /// therefore the file-format contract a write must match.
    pub const fn key_name(self) -> &'static str {
        match self {
            ConfigKey::HeightPercent => "height_percent",
            ConfigKey::WidthPercent => "width_percent",
            ConfigKey::HAlign => "h_align",
            ConfigKey::Edge => "edge",
            ConfigKey::FontName => "font_name",
            ConfigKey::FontSize => "font_size",
            ConfigKey::Opacity => "opacity",
            ConfigKey::HideOnFocusLoss => "hide_on_focus_loss",
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            ConfigKey::Hotkey => "hotkey",
            ConfigKey::StartAtLogin => "start_at_login",
            ConfigKey::SessionPersistenceEnabled => "session_persistence_enabled",
            ConfigKey::SlideAnimationEnabled => "slide_animation_enabled",
            ConfigKey::BellNotificationEnabled => "bell_notification_enabled",
            ConfigKey::CommandFinishNotificationEnabled => "command_finish_notification_enabled",
            ConfigKey::CommandFinishNotificationAfterSecs => {
                "command_finish_notification_after_secs"
            }
            ConfigKey::InputMode => "input_mode",
            ConfigKey::InputGhost => "input_ghost",
            ConfigKey::InputMenu => "input_menu",
            ConfigKey::InputAutoPopup => "input_auto_popup",
            ConfigKey::InputDescriptions => "input_descriptions",
            ConfigKey::InputBadges => "input_badges",
            ConfigKey::InputIcons => "input_icons",
            ConfigKey::InputArgumentHint => "input_argument_hint",
            ConfigKey::InputCompactRows => "input_compact_rows",
            ConfigKey::AutosuggestionsPathsEnabled => "autosuggestions_paths_enabled",
            ConfigKey::AutosuggestionsCommandsEnabled => "autosuggestions_commands_enabled",
            ConfigKey::AutosuggestionsCompletionsExtended => "autosuggestions_completions_extended",
            ConfigKey::ImagesEnabled => "images_enabled",
            ConfigKey::ScrollbarVisible => "scrollbar_visible",
            ConfigKey::ShellIntegration => "shell_integration",
            ConfigKey::AutosuggestionsDelayMs => "autosuggestions_delay_ms",
            ConfigKey::NewTabAfterCurrent => "new_tab_after_current",
            ConfigKey::HideButtonEnabled => "hide_button_enabled",
            ConfigKey::NewTabCwd => "new_tab_cwd",
            ConfigKey::CloseConfirmationEnabled => "close_confirmation_enabled",
            ConfigKey::Shell => "shell",
            ConfigKey::Args => "args",
            ConfigKey::DefaultCwd => "default_cwd",
            ConfigKey::ScrollbackLines => "scrollback_lines",
            ConfigKey::Layer => "layer",
            ConfigKey::KeyboardMode => "keyboard_mode",
            ConfigKey::RespectPanel => "respect_panel",
            ConfigKey::ColorSchemeDark => "color_scheme_dark",
            ConfigKey::ColorSchemeLight => "color_scheme_light",
            ConfigKey::ThemePreference => "theme_preference",
            ConfigKey::BackgroundImage => "background_image",
            ConfigKey::BackgroundImageMode => "background_image_mode",
            ConfigKey::BackgroundImageOpacity => "background_image_opacity",
            ConfigKey::OnboardingDismissed => "onboarding_dismissed",
            ConfigKey::GnomeExtensionAsked => "gnome_extension_asked",
            ConfigKey::OnboardingAutocompleteSettled => "onboarding_autocomplete_settled",
            ConfigKey::OnboardingStartAtLoginSettled => "onboarding_start_at_login_settled",
            ConfigKey::OnboardingPluginsSettled => "onboarding_plugins_settled",
            ConfigKey::PanelRailEnabled => "panel_rail_enabled",
            ConfigKey::PanelRailSections => "panel_rail_sections",
            ConfigKey::PanelRailWidthPx => "panel_rail_width_px",
            ConfigKey::LeftRailEnabled => "left_rail_enabled",
            ConfigKey::LeftRailSections => "left_rail_sections",
            ConfigKey::LeftRailWidthPx => "left_rail_width_px",
        }
    }
}

/// A planned config write: the key a control commits and the value
/// it persists — the pure half of the shared write path. One
/// variant per [`ConfigKey`], each carrying its key's typed value,
/// so the key↔value pairing cannot drift. Ranged keys clamp through
/// [`PlannedWrite::clamped`], which the write path applies before
/// persisting, so no out-of-range value is ever written.
#[derive(Debug, Clone, PartialEq)]
pub enum PlannedWrite {
    HeightPercent(u8),
    WidthPercent(u8),
    HAlign(HAlign),
    Edge(Edge),
    FontName(String),
    FontSize(u16),
    Opacity(u8),
    HideOnFocusLoss(bool),
    /// The summon hotkey's string write (macos-hotkey mh-4, mac
    /// only): the parser-validated spec, live-re-registering through
    /// the shell's echo path.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Hotkey(String),
    /// The login entry's switch write (windows-hotkey P58): the
    /// wizard's answer or the Drop-down card's switch sets it.
    StartAtLogin(bool),
    SessionPersistenceEnabled(bool),
    SlideAnimationEnabled(bool),
    BellNotificationEnabled(bool),
    CommandFinishNotificationEnabled(bool),
    CommandFinishNotificationAfterSecs(u16),
    InputMode(InputMode),
    InputGhost(bool),
    InputMenu(bool),
    InputAutoPopup(bool),
    InputDescriptions(bool),
    InputBadges(bool),
    InputIcons(bool),
    InputArgumentHint(bool),
    InputCompactRows(bool),
    AutosuggestionsPathsEnabled(bool),
    AutosuggestionsCommandsEnabled(bool),
    AutosuggestionsCompletionsExtended(bool),
    ImagesEnabled(bool),
    ScrollbarVisible(bool),
    ShellIntegration(bool),
    AutosuggestionsDelayMs(u16),
    NewTabAfterCurrent(bool),
    HideButtonEnabled(bool),
    NewTabCwd(NewTabCwd),
    CloseConfirmationEnabled(bool),
    Shell(String),
    Args(Vec<String>),
    /// The default directory `new_tab_cwd: Default` opens plain new
    /// tabs in (`None` clears the key back to the pty default) — the
    /// profile form's `parse_cwd` shape, `Option` on the wire like
    /// `default_profile`'s.
    DefaultCwd(Option<PathBuf>),
    ScrollbackLines(u32),
    Layer(Layer),
    KeyboardMode(KeyboardMode),
    RespectPanel(bool),
    ColorSchemeDark(String),
    ColorSchemeLight(String),
    ThemePreference(ThemePreference),
    /// The backdrop's path write (pane-background): `None` clears the
    /// image back to the flat background, `Some` lands the path
    /// verbatim — `Option` on the wire like `default_cwd`'s.
    BackgroundImage(Option<PathBuf>),
    /// The backdrop's fit write (pane-background): the bare enum,
    /// the dropdown's three rows.
    BackgroundImageMode(BackgroundImageMode),
    /// The backdrop's opacity write (pane-background): clamped to
    /// 0-100 through `clamp_opacity` like `Opacity`.
    BackgroundImageOpacity(u8),
    /// The wizard's summon page's settled write (onboarding-wizard
    /// spec, R9, 2026-11-29): the page's answers set it — a bound
    /// COSMIC shortcut satisfies the page without writing; the
    /// binding itself stays in the system config. Not a drawer
    /// control row (it is written programmatically), so it sits
    /// outside the section map like `output`.
    OnboardingDismissed(bool),
    /// The setup wizard's GNOME extension page, settled
    /// (onboarding-extension R4): either of the page's two answers —
    /// **Turn on** or **Skip** — sets it. Not a Settings row (it is
    /// written programmatically), so it sits outside the section map
    /// like the flag before it.
    GnomeExtensionAsked(bool),
    /// The setup wizard's suggestions page, settled
    /// (onboarding-autocomplete R6, 2026-11-29): either of the page's
    /// two answers — **Turn on suggestions** or **Skip** — sets it.
    /// Not a Settings row (it is written programmatically), so it
    /// sits outside the section map like the flags before it.
    OnboardingAutocompleteSettled(bool),
    /// The setup wizard's Start with Windows page, settled
    /// (windows-hotkey P58): either of the page's answers — switch
    /// on or **Skip** — sets it. Not a Settings row (it is written
    /// programmatically), so it sits outside the section map like
    /// the flags before it.
    OnboardingStartAtLoginSettled(bool),
    /// The setup wizard's plugins page, settled
    /// (onboarding-plugins R5, 2026-12-01): the footer's forward
    /// button, **Skip** or **Next**, sets it. Not a Settings row (it
    /// is written programmatically), so it sits outside the section
    /// map like the flags before it.
    OnboardingPluginsSettled(bool),
    /// The side panel's gate write (rail-settings spec): the rail
    /// stands or leaves on the config echo's next view pass.
    PanelRailEnabled(bool),
    /// The side panel's section list write (rail-settings spec): the
    /// whole list, the ticked rows in page order.
    PanelRailSections(Vec<String>),
    /// The left side panel's gate write (left-rail spec): the left
    /// rail stands or leaves on the next frame.
    LeftRailEnabled(bool),
    /// The left side panel's section list write (left-rail spec): the
    /// whole list, the ticked rows in page order.
    LeftRailSections(Vec<String>),
    PanelRailWidthPx(u32),
    LeftRailWidthPx(u32),
}

impl PlannedWrite {
    /// The config key this write targets.
    pub const fn key(&self) -> ConfigKey {
        match self {
            PlannedWrite::HeightPercent(_) => ConfigKey::HeightPercent,
            PlannedWrite::WidthPercent(_) => ConfigKey::WidthPercent,
            PlannedWrite::HAlign(_) => ConfigKey::HAlign,
            PlannedWrite::Edge(_) => ConfigKey::Edge,
            PlannedWrite::FontName(_) => ConfigKey::FontName,
            PlannedWrite::FontSize(_) => ConfigKey::FontSize,
            PlannedWrite::Opacity(_) => ConfigKey::Opacity,
            PlannedWrite::HideOnFocusLoss(_) => ConfigKey::HideOnFocusLoss,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            PlannedWrite::Hotkey(_) => ConfigKey::Hotkey,
            PlannedWrite::StartAtLogin(_) => ConfigKey::StartAtLogin,
            PlannedWrite::SessionPersistenceEnabled(_) => ConfigKey::SessionPersistenceEnabled,
            PlannedWrite::SlideAnimationEnabled(_) => ConfigKey::SlideAnimationEnabled,
            PlannedWrite::BellNotificationEnabled(_) => ConfigKey::BellNotificationEnabled,
            PlannedWrite::CommandFinishNotificationEnabled(_) => {
                ConfigKey::CommandFinishNotificationEnabled
            }
            PlannedWrite::CommandFinishNotificationAfterSecs(_) => {
                ConfigKey::CommandFinishNotificationAfterSecs
            }
            PlannedWrite::InputMode(_) => ConfigKey::InputMode,
            PlannedWrite::InputGhost(_) => ConfigKey::InputGhost,
            PlannedWrite::InputMenu(_) => ConfigKey::InputMenu,
            PlannedWrite::InputAutoPopup(_) => ConfigKey::InputAutoPopup,
            PlannedWrite::InputDescriptions(_) => ConfigKey::InputDescriptions,
            PlannedWrite::InputBadges(_) => ConfigKey::InputBadges,
            PlannedWrite::InputIcons(_) => ConfigKey::InputIcons,
            PlannedWrite::InputArgumentHint(_) => ConfigKey::InputArgumentHint,
            PlannedWrite::InputCompactRows(_) => ConfigKey::InputCompactRows,
            PlannedWrite::AutosuggestionsPathsEnabled(_) => ConfigKey::AutosuggestionsPathsEnabled,
            PlannedWrite::AutosuggestionsCommandsEnabled(_) => {
                ConfigKey::AutosuggestionsCommandsEnabled
            }
            PlannedWrite::AutosuggestionsCompletionsExtended(_) => {
                ConfigKey::AutosuggestionsCompletionsExtended
            }
            PlannedWrite::ImagesEnabled(_) => ConfigKey::ImagesEnabled,
            PlannedWrite::ScrollbarVisible(_) => ConfigKey::ScrollbarVisible,
            PlannedWrite::ShellIntegration(_) => ConfigKey::ShellIntegration,
            PlannedWrite::AutosuggestionsDelayMs(_) => ConfigKey::AutosuggestionsDelayMs,
            PlannedWrite::NewTabAfterCurrent(_) => ConfigKey::NewTabAfterCurrent,
            PlannedWrite::HideButtonEnabled(_) => ConfigKey::HideButtonEnabled,
            PlannedWrite::NewTabCwd(_) => ConfigKey::NewTabCwd,
            PlannedWrite::CloseConfirmationEnabled(_) => ConfigKey::CloseConfirmationEnabled,
            PlannedWrite::Shell(_) => ConfigKey::Shell,
            PlannedWrite::Args(_) => ConfigKey::Args,
            PlannedWrite::DefaultCwd(_) => ConfigKey::DefaultCwd,
            PlannedWrite::ScrollbackLines(_) => ConfigKey::ScrollbackLines,
            PlannedWrite::Layer(_) => ConfigKey::Layer,
            PlannedWrite::KeyboardMode(_) => ConfigKey::KeyboardMode,
            PlannedWrite::RespectPanel(_) => ConfigKey::RespectPanel,
            PlannedWrite::ColorSchemeDark(_) => ConfigKey::ColorSchemeDark,
            PlannedWrite::ColorSchemeLight(_) => ConfigKey::ColorSchemeLight,
            PlannedWrite::ThemePreference(_) => ConfigKey::ThemePreference,
            PlannedWrite::BackgroundImage(_) => ConfigKey::BackgroundImage,
            PlannedWrite::BackgroundImageMode(_) => ConfigKey::BackgroundImageMode,
            PlannedWrite::BackgroundImageOpacity(_) => ConfigKey::BackgroundImageOpacity,
            PlannedWrite::OnboardingDismissed(_) => ConfigKey::OnboardingDismissed,
            PlannedWrite::GnomeExtensionAsked(_) => ConfigKey::GnomeExtensionAsked,
            PlannedWrite::OnboardingAutocompleteSettled(_) => {
                ConfigKey::OnboardingAutocompleteSettled
            }
            PlannedWrite::OnboardingStartAtLoginSettled(_) => {
                ConfigKey::OnboardingStartAtLoginSettled
            }
            PlannedWrite::OnboardingPluginsSettled(_) => ConfigKey::OnboardingPluginsSettled,
            PlannedWrite::PanelRailEnabled(_) => ConfigKey::PanelRailEnabled,
            PlannedWrite::PanelRailSections(_) => ConfigKey::PanelRailSections,
            PlannedWrite::LeftRailEnabled(_) => ConfigKey::LeftRailEnabled,
            PlannedWrite::LeftRailSections(_) => ConfigKey::LeftRailSections,
            PlannedWrite::PanelRailWidthPx(_) => ConfigKey::PanelRailWidthPx,
            PlannedWrite::LeftRailWidthPx(_) => ConfigKey::LeftRailWidthPx,
        }
    }

    /// Clamp a ranged write into its key's band, passing every other
    /// key's value through untouched: the write path's guarantee that
    /// a malformed or stale control value can never reach the config
    /// file.
    pub fn clamped(&self) -> Self {
        match self {
            PlannedWrite::HeightPercent(raw) => {
                PlannedWrite::HeightPercent(clamp_height_percent(*raw))
            }
            PlannedWrite::WidthPercent(raw) => {
                PlannedWrite::WidthPercent(clamp_width_percent(*raw))
            }
            // The rail widths floor only (rail-resize spec): the
            // ceiling is the window's room, a render-time fact, so a
            // huge stored value rides the file whole and the painter
            // clamps at draw.
            PlannedWrite::PanelRailWidthPx(raw) => {
                PlannedWrite::PanelRailWidthPx(clamp_rail_width_px(*raw))
            }
            PlannedWrite::LeftRailWidthPx(raw) => {
                PlannedWrite::LeftRailWidthPx(clamp_rail_width_px(*raw))
            }
            PlannedWrite::Opacity(raw) => PlannedWrite::Opacity(clamp_opacity(*raw)),
            // The image opacity rides the same band as the surface's
            // own (pane-background): one clamp, not a twin.
            PlannedWrite::BackgroundImageOpacity(raw) => {
                PlannedWrite::BackgroundImageOpacity(clamp_opacity(*raw))
            }
            // Floor only — the cap needs the surface width the
            // render clamp owns; `None` (reset) passes through.
            other => other.clone(),
        }
    }

    /// Land a rail key's planned value on a running config
    /// (rail-settings spec). The write path calls this after the file
    /// took the write, because the config echo drops the signal of a
    /// write that lands inside its quiet window: without this step the
    /// running config would stay behind the file until a later echo
    /// landed. A rail variant answers `true`; every other key answers
    /// `false` and keeps the echo's rule, so a drawer write and a hand
    /// edit stay one event stream for every other key.
    pub fn apply_live(&self, config: &mut DropTermConfig) -> bool {
        match self {
            PlannedWrite::PanelRailEnabled(value) => {
                config.panel_rail_enabled = *value;
                true
            }
            PlannedWrite::PanelRailSections(value) => {
                config.panel_rail_sections = Some(value.clone());
                true
            }
            PlannedWrite::LeftRailEnabled(value) => {
                config.left_rail_enabled = *value;
                true
            }
            PlannedWrite::LeftRailSections(value) => {
                config.left_rail_sections = Some(value.clone());
                true
            }
            PlannedWrite::PanelRailWidthPx(value) => {
                config.panel_rail_width_px = *value;
                true
            }
            PlannedWrite::LeftRailWidthPx(value) => {
                config.left_rail_width_px = *value;
                true
            }
            _ => false,
        }
    }

    /// Persist through the config store — the I/O edge of the write
    /// path: re-read the settings section from `dir`, set this
    /// write's key into it, save the whole section atomically. The
    /// re-read is the whole merge story — one section file per
    /// writer, last-writer-wins within it — and it keeps every other
    /// key the file carried. A file that is missing or does not
    /// parse (the latter moved aside to `.bak` by the load) falls
    /// back to `live`, the settings the app is running with — never
    /// the defaults, so one write can never reset the rest. The
    /// failure is the caller's to log.
    ///
    /// # Errors
    ///
    /// Returns the store's [`io::Error`] when the section save
    /// fails; the file on disk is left intact (the atomic-write
    /// contract).
    pub fn persist(&self, dir: &Path, live: &DropTermConfig) -> Result<(), io::Error> {
        let path = dir.join(SETTINGS_FILE);
        let mut section: DropTermConfig = store::load(&path).unwrap_or_else(|| live.clone());
        match self {
            PlannedWrite::HeightPercent(value) => section.height_percent = *value,
            PlannedWrite::WidthPercent(value) => section.width_percent = *value,
            PlannedWrite::HAlign(value) => section.h_align = *value,
            PlannedWrite::Edge(value) => section.edge = *value,
            PlannedWrite::FontName(value) => section.font_name.clone_from(value),
            PlannedWrite::FontSize(value) => section.font_size = *value,
            PlannedWrite::Opacity(value) => section.opacity = *value,
            PlannedWrite::HideOnFocusLoss(value) => section.hide_on_focus_loss = *value,
            PlannedWrite::SessionPersistenceEnabled(value) => {
                section.session_persistence_enabled = *value;
            }
            PlannedWrite::SlideAnimationEnabled(value) => {
                section.slide_animation_enabled = *value;
            }
            PlannedWrite::BellNotificationEnabled(value) => {
                section.bell_notification_enabled = *value;
            }
            PlannedWrite::CommandFinishNotificationEnabled(value) => {
                section.command_finish_notification_enabled = *value;
            }
            PlannedWrite::CommandFinishNotificationAfterSecs(value) => {
                section.command_finish_notification_after_secs = *value;
            }
            PlannedWrite::InputMode(value) => section.input_mode = *value,
            PlannedWrite::InputGhost(value) => section.input_ghost = *value,
            PlannedWrite::InputMenu(value) => section.input_menu = *value,
            PlannedWrite::InputAutoPopup(value) => section.input_auto_popup = *value,
            PlannedWrite::InputDescriptions(value) => section.input_descriptions = *value,
            PlannedWrite::InputBadges(value) => section.input_badges = *value,
            PlannedWrite::InputIcons(value) => section.input_icons = *value,
            PlannedWrite::InputArgumentHint(value) => section.input_argument_hint = *value,
            PlannedWrite::InputCompactRows(value) => section.input_compact_rows = *value,
            PlannedWrite::AutosuggestionsPathsEnabled(value) => {
                section.autosuggestions_paths_enabled = *value;
            }
            PlannedWrite::AutosuggestionsCommandsEnabled(value) => {
                section.autosuggestions_commands_enabled = *value;
            }
            PlannedWrite::ImagesEnabled(value) => section.images_enabled = *value,
            PlannedWrite::ScrollbarVisible(value) => section.scrollbar_visible = *value,
            PlannedWrite::ShellIntegration(value) => section.shell_integration = *value,
            PlannedWrite::AutosuggestionsCompletionsExtended(value) => {
                section.autosuggestions_completions_extended = *value;
            }
            PlannedWrite::AutosuggestionsDelayMs(value) => {
                section.autosuggestions_delay_ms = *value;
            }
            PlannedWrite::NewTabAfterCurrent(value) => section.new_tab_after_current = *value,
            PlannedWrite::HideButtonEnabled(value) => section.hide_button_enabled = *value,
            PlannedWrite::NewTabCwd(value) => section.new_tab_cwd = *value,
            PlannedWrite::CloseConfirmationEnabled(value) => {
                section.close_confirmation_enabled = *value;
            }
            // `Some` matches the field's type — the section's shape.
            // (The pre-store backend serialized this write as a bare
            // String into an Option-typed field, which its own
            // reader rejected: the drawer's shell commit never
            // applied. `Some` is what always round-tripped.)
            PlannedWrite::Shell(value) => section.shell = Some(value.clone()),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            PlannedWrite::Hotkey(value) => section.hotkey.clone_from(value),
            PlannedWrite::StartAtLogin(value) => section.start_at_login = *value,
            PlannedWrite::Args(value) => section.args.clone_from(value),
            // `Option<PathBuf>` serializes like `default_profile`'s
            // `Option<String>` — absent/None merges cleanly with a
            // hand-edited file.
            PlannedWrite::DefaultCwd(value) => section.default_cwd.clone_from(value),
            PlannedWrite::ScrollbackLines(value) => section.scrollback_lines = *value,
            PlannedWrite::Layer(value) => section.layer = *value,
            PlannedWrite::KeyboardMode(value) => section.keyboard_mode = *value,
            PlannedWrite::RespectPanel(value) => section.respect_panel = *value,
            PlannedWrite::ColorSchemeDark(value) => section.color_scheme_dark.clone_from(value),
            PlannedWrite::ColorSchemeLight(value) => section.color_scheme_light.clone_from(value),
            PlannedWrite::ThemePreference(value) => section.theme_preference = *value,
            PlannedWrite::BackgroundImage(value) => section.background_image.clone_from(value),
            PlannedWrite::BackgroundImageMode(value) => section.background_image_mode = *value,
            PlannedWrite::BackgroundImageOpacity(value) => {
                section.background_image_opacity = *value;
            }
            PlannedWrite::OnboardingDismissed(value) => {
                section.onboarding_dismissed = *value;
            }
            PlannedWrite::GnomeExtensionAsked(value) => {
                section.gnome_extension_asked = *value;
            }
            PlannedWrite::OnboardingAutocompleteSettled(value) => {
                section.onboarding_autocomplete_settled = *value;
            }
            PlannedWrite::OnboardingStartAtLoginSettled(value) => {
                section.onboarding_start_at_login_settled = *value;
            }
            PlannedWrite::OnboardingPluginsSettled(value) => {
                section.onboarding_plugins_settled = *value;
            }
            PlannedWrite::PanelRailEnabled(value) => section.panel_rail_enabled = *value,
            PlannedWrite::PanelRailSections(value) => {
                section.panel_rail_sections = Some(value.clone());
            }
            PlannedWrite::LeftRailEnabled(value) => section.left_rail_enabled = *value,
            PlannedWrite::LeftRailSections(value) => {
                section.left_rail_sections = Some(value.clone());
            }
            PlannedWrite::PanelRailWidthPx(value) => section.panel_rail_width_px = *value,
            PlannedWrite::LeftRailWidthPx(value) => section.left_rail_width_px = *value,
        }
        store::save_atomic(&path, &section)
    }
}

/// Clamp a height percent into the config band (10–100).
pub fn clamp_height_percent(raw: u8) -> u8 {
    raw.clamp(MIN_HEIGHT_PERCENT, MAX_HEIGHT_PERCENT)
}

/// Clamp a width percent into the config band (30–100).
pub fn clamp_width_percent(raw: u8) -> u8 {
    raw.clamp(MIN_WIDTH_PERCENT, MAX_WIDTH_PERCENT)
}

/// Clamp a rail width into the config floor (rail-resize spec):
/// floor only - the ceiling is the window's room, a render-time fact
/// the drag's target math owns, so a huge stored value rides the
/// file whole and the painter clamps at draw.
pub fn clamp_rail_width_px(raw: u32) -> u32 {
    raw.max(MIN_RAIL_WIDTH)
}

/// Clamp an opacity into its range (0–100), mirroring
/// `DropTermConfig::clamped`'s upper-bound only check: zero is a
/// valid, fully transparent surface.
pub fn clamp_opacity(raw: u8) -> u8 {
    raw.min(100)
}

// --- the view's pure half: parsing, per-key commit planning, timing
// copy, and the in-window buffer ---

/// Which text input a settings draft belongs to. Drafts live in
/// [`SettingsBuffer`] display-only until the input is submitted. The
/// font control is a picker now (font-picker spec): `FontName` has no
/// text field, its write rides `font_pick_write`'s rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextField {
    Shell,
    Args,
    ScrollbackLines,
    CommandFinishNotificationAfterSecs,
    AutosuggestionsDelayMs,
    DefaultCwd,
    /// The background path's draft (pane-background): the
    /// `default_cwd` commit shape — empty clears to `None`.
    BackgroundImage,
    /// The summon hotkey's draft (macos-hotkey mh-4, mac only).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Hotkey,
}

/// Split an `args` draft into config tokens: whitespace-separated, no
/// quoting (the documented limitation — args containing spaces stay
/// config-file-only). Whitespace runs collapse; empty text is no
/// arguments.
pub fn parse_args(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(str::to_string).collect()
}

/// Parse a `scrollback_lines` draft (≥ 0): plain numbers land,
/// negatives clamp to zero, and anything without a number in it
/// rejects (`None` — no write, the draft stays for the user to fix).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to [0, u32::MAX] first, so the narrowing to u32 is lossless by construction"
)]
pub fn parse_scrollback(raw: &str) -> Option<u32> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    match raw.parse::<i128>() {
        // i128 so an absurdly large entry clamps instead of failing
        // to parse — the same "clamp, don't reject" call negatives
        // get.
        Ok(n) => Some(n.clamp(0, i128::from(u32::MAX)) as u32),
        Err(_) => None,
    }
}

/// Parse a `command_finish_notification_after_secs` draft
/// (command-notify spec): scrollback's parse shape over `u16` —
/// plain numbers land, negatives clamp to zero (every finish
/// notifies), an absurd entry saturates, and anything without a
/// number in it rejects (`None` — no write, the draft stays).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to [0, u16::MAX] first, so the narrowing to u16 is lossless by construction"
)]
pub fn parse_command_notify_secs(raw: &str) -> Option<u16> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    match raw.parse::<i128>() {
        Ok(n) => Some(n.clamp(0, i128::from(u16::MAX)) as u16),
        Err(_) => None,
    }
}

/// Parse an `autosuggestions_delay_ms` draft (suggest-delay spec): a
/// plain `u16` parse, ruled no-clamp — the knob's band is the type's
/// band, so an entry outside it (a negative, an absurd value) rejects
/// and the draft stays for the user to fix; saturation or a zero
/// floor would invent a value the user never typed. An empty field
/// is no write, the text-input contract.
pub fn parse_autosuggestions_delay_ms(raw: &str) -> Option<u16> {
    raw.trim().parse::<u16>().ok()
}

/// The write a submitted text input commits (text inputs commit on
/// submit, never per keystroke). `None` means the draft did not parse
/// and nothing is written.
pub fn submit_write(field: TextField, raw: &str) -> Option<PlannedWrite> {
    match field {
        // Empty shell text commits `""` — `resolved_shell` filters it
        // back to the `$SHELL` fallback, same effect as a hand-edited
        // empty value in the file.
        TextField::Shell => Some(PlannedWrite::Shell(raw.trim().to_string())),
        TextField::Args => Some(PlannedWrite::Args(parse_args(raw))),
        TextField::ScrollbackLines => parse_scrollback(raw).map(PlannedWrite::ScrollbackLines),
        TextField::CommandFinishNotificationAfterSecs => {
            parse_command_notify_secs(raw).map(PlannedWrite::CommandFinishNotificationAfterSecs)
        }
        TextField::AutosuggestionsDelayMs => {
            parse_autosuggestions_delay_ms(raw).map(PlannedWrite::AutosuggestionsDelayMs)
        }
        // The profile form's `parse_cwd` rule: empty clears to `None`
        // (the pty default), any other path lands verbatim — a cwd can
        // never reject.
        TextField::DefaultCwd => Some(PlannedWrite::DefaultCwd(parse_cwd(raw))),
        // The background path's commit (pane-background): the same
        // `parse_cwd` rule, reused — an empty field clears the image
        // to `None`, any other path lands verbatim (no expansion,
        // no existence check; the resolve owns both).
        TextField::BackgroundImage => Some(PlannedWrite::BackgroundImage(parse_cwd(raw))),
        // The hotkey's parse gate (macos-hotkey mh-4): the parser's
        // own verdict — an invalid spec returns None, no write is
        // planned, and the blur-revert machinery snaps the display
        // back to the stored value (the field's visible refusal).
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        TextField::Hotkey => {
            let trimmed = raw.trim();
            crate::core::hotkey::parse_hotkey(trimmed)
                .ok()
                .map(|_| PlannedWrite::Hotkey(trimmed.to_string()))
        }
    }
}

/// What focus leaving a text field does with its typed edit (the
/// audit's F1): the display never shows a value the app doesn't
/// hold. Pure, so the drawer's subscriber and the tests share it.
#[derive(Debug, Clone, PartialEq)]
pub enum BlurDecision {
    /// The field already reads the stored value — no write, no
    /// revert.
    Noop,
    /// A valid edit: write it (already clamped), the write's echo
    /// re-seeds the field from the file.
    Commit(PlannedWrite),
    /// An invalid edit: no write is coming, so the display reverts
    /// to the stored text.
    Revert,
}

/// The blur-commit decision for one field's typed text against the
/// stored text: equal is the no-op, a valid edit commits through
/// [`submit_write`]'s own path, an invalid one reverts.
pub fn blur_decision(field: TextField, raw: &str, stored: &str) -> BlurDecision {
    if raw == stored {
        return BlurDecision::Noop;
    }
    match submit_write(field, raw).map(|w| w.clamped()) {
        Some(write) => BlurDecision::Commit(write),
        None => BlurDecision::Revert,
    }
}

/// When a field's edit takes effect — the copy the view states next
/// to every control so instant-apply never misleads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyTiming {
    /// Reshapes or re-renders a shown surface immediately.
    Live,
    /// Affects terminals spawned after the edit.
    NewTab,
    /// Applies when the surface is next created.
    NextShow,
    /// Honored at the feature's next trigger (save/restore, show/hide).
    NextTrigger,
}

impl ApplyTiming {
    /// The human-readable copy the view shows beside the control.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Live => "applies live",
            Self::NewTab => "new tabs only",
            Self::NextShow => "next show",
            Self::NextTrigger => "next trigger",
        }
    }
}

/// The documented apply timing of an exposed key.
pub const fn apply_timing(key: ConfigKey) -> ApplyTiming {
    match key {
        ConfigKey::HeightPercent
        | ConfigKey::WidthPercent
        | ConfigKey::HAlign
        | ConfigKey::Edge
        | ConfigKey::FontName
        | ConfigKey::FontSize
        | ConfigKey::Opacity
        | ConfigKey::ColorSchemeDark
        | ConfigKey::ColorSchemeLight
        // A showing suggestion disappears the moment the kill switch
        // lands: the echo runs set_config, the next update's guard
        // chain yields None, and re-enabling suggests again at the
        // next typed prefix (autosuggest spec). The path and
        // command-name providers' own toggles ride the same timing:
        // a flip applies at the next typed prefix, history untouched
        // either way.
        | ConfigKey::AutosuggestionsPathsEnabled
        | ConfigKey::AutosuggestionsCommandsEnabled
        | ConfigKey::AutosuggestionsCompletionsExtended
        // The rich-input keys ride the same live pass (rich-input
        // spec): the mode flip applies on the config echo's apply
        // pass, and every surface toggle lands at the
        // next render or typed prefix the same way the overlay keys
        // always have.
        | ConfigKey::InputMode
        | ConfigKey::InputGhost
        | ConfigKey::InputMenu
        | ConfigKey::InputAutoPopup
        | ConfigKey::InputDescriptions
        | ConfigKey::InputBadges
        | ConfigKey::InputIcons
        | ConfigKey::InputArgumentHint
        | ConfigKey::InputCompactRows
        // The images kill switch rides the same live pass
        // (iterm-images spec): the echo's set_config swaps the flag,
        // the next 1337 arrival answers it.
        | ConfigKey::ImagesEnabled
        // The scrollbar's toggle rides the tick's fleet pass
        // (terminal-scrollbar spec): the strip stands or leaves on
        // the next apply point, the grid reflowing to the new width.
        | ConfigKey::ScrollbarVisible
        // The summon page's settled flag rides the same live pass
        // (onboarding-wizard spec, R9, 2026-11-29): an answer
        // persists at once; the landing re-reads it at the next cold
        // boot.
        | ConfigKey::OnboardingDismissed
        // The extension page's settled flag rides the same live pass
        // (onboarding-extension R4): the page's answer persists at
        // once, and the next cold boot reads it.
        | ConfigKey::GnomeExtensionAsked
        // The suggestions page's settled flag rides the same live
        // pass (onboarding-autocomplete R6/assumption 8,
        // 2026-11-29): the page's answer persists at once, and the
        // next cold boot reads it.
        | ConfigKey::OnboardingAutocompleteSettled
        // The plugins page's settled flag rides the same live pass
        // (the onboarding-plugins spec, "The config key"): the
        // footer's answer persists at once, and the next cold boot
        // reads it.
        | ConfigKey::OnboardingPluginsSettled
        // The delay resolves per update like the toggles
        // (suggest-delay spec): a lowered value can reveal a
        // withheld suggestion at the next update, a raised one
        // re-arms the wait — no restart needed.
        | ConfigKey::AutosuggestionsDelayMs
        | ConfigKey::ThemePreference
        // The three background rows (pane-background): a changed
        // path, fit, or image opacity lands on the running panes
        // through the tick's reconcile — live, no restart.
        | ConfigKey::BackgroundImage
        | ConfigKey::BackgroundImageMode
        | ConfigKey::BackgroundImageOpacity
        // The panel-respect flip rezones a shown surface on the echo
        // itself (the `Rezone` intent, one recreate with the shape
        // standing); a hidden surface picks the zone up at its next
        // show — live either way.
        | ConfigKey::RespectPanel
        // The side panel's keys (rail-settings spec): the rail stands
        // or leaves, or lays its sections in a new order, on the next
        // frame. The left side panel's keys ride the same frame
        // (left-rail spec).
        | ConfigKey::PanelRailEnabled
        | ConfigKey::PanelRailSections
        | ConfigKey::PanelRailWidthPx
        | ConfigKey::LeftRailEnabled
        | ConfigKey::LeftRailSections
        | ConfigKey::LeftRailWidthPx
        // The hide button's switch (close-button spec, R3): the
        // button leaves or returns on the strip's next frame.
        | ConfigKey::HideButtonEnabled
        // The login entry's flip writes the entry (or removes it)
        // on the echo itself (windows-hotkey task 7): the switch's
        // effect lands at once, no restart.
        | ConfigKey::StartAtLogin
        // The Start-with-Windows page's settled flag rides the same
        // live pass (windows-hotkey P58): the page's answer
        // persists at once, and the next cold boot reads it.
        | ConfigKey::OnboardingStartAtLoginSettled
        // The stay-open flip re-holds a shown surface on the echo
        // itself (the `Hold` intent): an exclusive grab held by a
        // stay-open surface must downgrade to `OnDemand` before the
        // next focus loss, not at it; a hidden surface resolves at
        // its next show — live either way.
        | ConfigKey::HideOnFocusLoss => ApplyTiming::Live,
        // The summon hotkey's edit re-registers through the echo
        // path before the next trigger could matter (macos-hotkey
        // mh-4).
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        ConfigKey::Hotkey => ApplyTiming::Live,
        ConfigKey::Layer | ConfigKey::KeyboardMode => ApplyTiming::NextShow,
        ConfigKey::Shell
        | ConfigKey::Args
        | ConfigKey::ScrollbackLines
        | ConfigKey::NewTabCwd
        | ConfigKey::DefaultCwd
        // The integration's decision runs once per spawn (the
        // shell-integration spec): a flip governs the shells spawned
        // after it; a standing shell keeps the integration it was
        // spawned with until it exits.
        | ConfigKey::ShellIntegration => ApplyTiming::NewTab,
        ConfigKey::SessionPersistenceEnabled
        | ConfigKey::SlideAnimationEnabled
        | ConfigKey::BellNotificationEnabled
        | ConfigKey::CommandFinishNotificationEnabled
        | ConfigKey::CommandFinishNotificationAfterSecs
        | ConfigKey::NewTabAfterCurrent
        | ConfigKey::CloseConfirmationEnabled => ApplyTiming::NextTrigger,
    }
}

pub const H_ALIGN_OPTIONS: &[(HAlign, &str)] = &[
    (HAlign::Left, "Left"),
    (HAlign::Center, "Center"),
    (HAlign::Right, "Right"),
];
pub const EDGE_OPTIONS: &[(Edge, &str)] = &[(Edge::Top, "Top"), (Edge::Bottom, "Bottom")];
pub const NEW_TAB_CWD_OPTIONS: &[(NewTabCwd, &str)] = &[
    (NewTabCwd::Inherit, "Inherit active tab"),
    (NewTabCwd::Default, "Default directory"),
];
pub const LAYER_OPTIONS: &[(Layer, &str)] = &[(Layer::Overlay, "Overlay"), (Layer::Top, "Top")];
pub const KEYBOARD_MODE_OPTIONS: &[(KeyboardMode, &str)] = &[
    (KeyboardMode::Exclusive, "Exclusive"),
    (KeyboardMode::OnDemand, "OnDemand"),
];
pub const THEME_PREFERENCE_OPTIONS: &[(ThemePreference, &str)] = &[
    (ThemePreference::System, "Follow system"),
    (ThemePreference::Dark, "Dark"),
    (ThemePreference::Light, "Light"),
];
pub const INPUT_MODE_OPTIONS: &[(InputMode, &str)] = &[
    (InputMode::Native, "Native (the shell's line)"),
    (InputMode::Rich, "Rich (suggestions on the shell's line)"),
];
pub const BACKGROUND_IMAGE_MODE_OPTIONS: &[(BackgroundImageMode, &str)] = &[
    (BackgroundImageMode::Cover, "Cover"),
    (BackgroundImageMode::Contain, "Contain"),
    (BackgroundImageMode::Stretch, "Stretch"),
];

/// A scheme dropdown's selection: the config name's position in the
/// merged options (the registry's names then the user schemes',
/// behind). An unknown name selects nothing — the control never
/// invents a value; `active_colors()` keeps serving the COSMIC
/// fallback meanwhile.
pub(super) fn scheme_index(name: &str, user_schemes: &[UserScheme]) -> Option<usize> {
    merged_scheme_names(user_schemes)
        .iter()
        .position(|option| option == name)
}

/// The currently-selected dropdown index for `key` under `config`, so
/// the control opens on the file's value. `None` for keys without a
/// dropdown.
pub fn dropdown_selected(
    key: ConfigKey,
    config: &DropTermConfig,
    user_schemes: &[UserScheme],
) -> Option<usize> {
    match key {
        ConfigKey::HAlign => H_ALIGN_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.h_align),
        ConfigKey::Edge => EDGE_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.edge),
        ConfigKey::NewTabCwd => NEW_TAB_CWD_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.new_tab_cwd),
        ConfigKey::Layer => LAYER_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.layer),
        ConfigKey::KeyboardMode => KEYBOARD_MODE_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.keyboard_mode),
        ConfigKey::ColorSchemeDark => scheme_index(&config.color_scheme_dark, user_schemes),
        ConfigKey::ColorSchemeLight => scheme_index(&config.color_scheme_light, user_schemes),
        ConfigKey::ThemePreference => THEME_PREFERENCE_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.theme_preference),
        ConfigKey::InputMode => INPUT_MODE_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.input_mode),
        ConfigKey::BackgroundImageMode => BACKGROUND_IMAGE_MODE_OPTIONS
            .iter()
            .position(|(value, _)| *value == config.background_image_mode),
        _ => None,
    }
}

/// The write a dropdown pick commits (dropdowns commit on change).
/// `None` when `key` has no dropdown or `index` is out of its range —
/// a pick can never invent a value.
pub fn dropdown_write(
    key: ConfigKey,
    index: usize,
    user_schemes: &[UserScheme],
) -> Option<PlannedWrite> {
    match key {
        ConfigKey::HAlign => H_ALIGN_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::HAlign(*value)),
        ConfigKey::Edge => EDGE_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::Edge(*value)),
        ConfigKey::NewTabCwd => NEW_TAB_CWD_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::NewTabCwd(*value)),
        ConfigKey::Layer => LAYER_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::Layer(*value)),
        ConfigKey::KeyboardMode => KEYBOARD_MODE_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::KeyboardMode(*value)),
        ConfigKey::ColorSchemeDark => merged_scheme_names(user_schemes)
            .get(index)
            .map(|name| PlannedWrite::ColorSchemeDark(name.clone())),
        ConfigKey::ColorSchemeLight => merged_scheme_names(user_schemes)
            .get(index)
            .map(|name| PlannedWrite::ColorSchemeLight(name.clone())),
        ConfigKey::ThemePreference => THEME_PREFERENCE_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::ThemePreference(*value)),
        ConfigKey::InputMode => INPUT_MODE_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::InputMode(*value)),
        ConfigKey::BackgroundImageMode => BACKGROUND_IMAGE_MODE_OPTIONS
            .get(index)
            .map(|(value, _)| PlannedWrite::BackgroundImageMode(*value)),
        _ => None,
    }
}

/// The write a slider release commits (sliders commit on release;
/// `on_change` is display-only). Ranged keys clamp — float-to-int
/// `as` casts saturate in Rust, so a negative buffered value clamps
/// up to the band's floor, not wrap. `None` for keys without a
/// slider.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded slider values clamped into each key's band before the narrowing cast"
)]
pub fn slider_release_write(key: ConfigKey, value: f32) -> Option<PlannedWrite> {
    let value = value.round();
    match key {
        ConfigKey::HeightPercent => Some(PlannedWrite::HeightPercent(clamp_height_percent(
            value as u8,
        ))),
        ConfigKey::WidthPercent => {
            Some(PlannedWrite::WidthPercent(clamp_width_percent(value as u8)))
        }
        ConfigKey::Opacity => Some(PlannedWrite::Opacity(clamp_opacity(value as u8))),
        ConfigKey::BackgroundImageOpacity => Some(PlannedWrite::BackgroundImageOpacity(
            clamp_opacity(value as u8),
        )),
        ConfigKey::FontSize => Some(PlannedWrite::FontSize(value.max(0.0) as u16)),
        _ => None,
    }
}

/// Settings' in-flight state: text drafts buffered only until
/// submit, slider positions buffered for the live value readout
/// until the next change. Both are display-only — the view renders
/// from `DropTermConfig` with a draft winning over the file's value
/// while one exists — and [`SettingsBuffer::clear`] on close is what
/// makes reopening fresh.
#[derive(Debug, Default)]
pub struct SettingsBuffer {
    texts: HashMap<TextField, String>,
    sliders: HashMap<ConfigKey, f32>,
}

impl SettingsBuffer {
    /// The text a field's input shows: its draft if one is buffered,
    /// else the config file's value (empty for an unset shell — the
    /// placeholder carries `resolved_shell()`).
    pub fn text(&self, field: TextField, config: &DropTermConfig) -> String {
        if let Some(draft) = self.texts.get(&field) {
            return draft.clone();
        }
        match field {
            TextField::Shell => config.shell.clone().unwrap_or_default(),
            TextField::Args => config.args.join(" "),
            TextField::ScrollbackLines => config.scrollback_lines.to_string(),
            TextField::CommandFinishNotificationAfterSecs => {
                config.command_finish_notification_after_secs.to_string()
            }
            TextField::AutosuggestionsDelayMs => config.autosuggestions_delay_ms.to_string(),
            // The profile form's `cwd_text` shape: the path verbatim,
            // empty for `None`.
            TextField::DefaultCwd => config
                .default_cwd
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            // The background path's display (pane-background): the
            // same shape — the path verbatim, empty for `None`.
            TextField::BackgroundImage => config
                .background_image
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            // The summon hotkey's stored spec (macos-hotkey mh-4).
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            TextField::Hotkey => config.hotkey.clone(),
        }
    }

    /// Buffer a field's draft (display-only until submit).
    pub fn set_text(&mut self, field: TextField, draft: String) {
        self.texts.insert(field, draft);
    }

    /// Drop a field's draft — after a submit, so the input falls back
    /// to the (echo-updated) config value.
    pub fn clear_text(&mut self, field: TextField) {
        self.texts.remove(&field);
    }

    /// Buffer a slider's position (display-only until release).
    pub fn set_slider(&mut self, key: ConfigKey, value: f32) {
        self.sliders.insert(key, value);
    }

    /// The value a slider shows: its buffered position if it has
    /// moved, else the config file's value.
    pub fn slider_value(&self, key: ConfigKey, config: &DropTermConfig) -> f32 {
        self.sliders.get(&key).copied().unwrap_or(match key {
            ConfigKey::HeightPercent => f32::from(config.height_percent),
            ConfigKey::WidthPercent => f32::from(config.width_percent),
            ConfigKey::Opacity => f32::from(config.opacity),
            ConfigKey::FontSize => f32::from(config.font_size),
            ConfigKey::BackgroundImageOpacity => f32::from(config.background_image_opacity),
            _ => 0.0,
        })
    }

    /// Drop everything (window close): the next window renders purely
    /// from config — reopen freshness by construction. The close's
    /// whole story now: every close clears, a hide preserves by
    /// default (nothing runs).
    pub fn clear(&mut self) {
        self.texts.clear();
        self.sliders.clear();
    }
}
