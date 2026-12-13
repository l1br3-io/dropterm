// SPDX-License-Identifier: GPL-3.0-only

//! The settings drawer's model (moved here by the gpui-chrome spec,
//! framework-free): the shared config-write contract —
//! [`WriteKind`], the control→key map, the planned, range-clamped
//! writes both writers persist through the app's single write path —
//! plus the pure half of the drawer's content: event planning,
//! parsing, timing copy, and the display-only draft buffer. The view
//! builders stay with their frontends (the libcosmic crate's
//! `settings::view`, the GPUI drawer module); everything here is
//! plain data and pure functions over it, so the write contract and
//! commit rules are headless-testable.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};

use crate::core::config::store::{self, SETTINGS_FILE};
use crate::core::config::{
    BackgroundImageMode, DropTermConfig, Edge, HAlign, InputMode, KeybindsSection, KeyboardMode,
    Layer, MAX_HEIGHT_PERCENT, MAX_WIDTH_PERCENT, MIN_HEIGHT_PERCENT, MIN_RAIL_WIDTH,
    MIN_WIDTH_PERCENT, NewTabCwd, ProfilesSection, ThemePreference,
};
use crate::core::keybinds;
use crate::core::plugins_manifest::DeclaredProfile;
use crate::core::profile::Profile;
use crate::core::profile::command_line_parts;
use crate::core::theme_files::UserScheme;
use crate::core::theme_source::{SchemePreview, merged_scheme_names, merged_scheme_previews};

mod picks;

pub use picks::{
    BOOLEAN_PICK_ROWS, DEFAULT_PICKER_NONE_ROW, FONT_SIZE_MAX, FONT_SIZE_MIN, MODE_PICK_ROWS,
    PROFILE_PICK_ROWS, PickerId, ProfileBooleanPick, ProfileFontPick, ProfileModePick,
    ProfilePickControl, SchemePickerId, default_picker_options, default_picker_selected,
    default_picker_write, font_pick_write, font_picker_rows, font_picker_selected,
    inherit_scheme_preview, profile_boolean_selected, profile_boolean_write, profile_font_selected,
    profile_font_write, profile_mode_selected, profile_mode_write, profile_scheme_selected,
    profile_scheme_write, scheme_preview_by_name, shell_dropdown_options, shell_dropdown_selected,
    shell_dropdown_write, shell_label, shell_pick_write, shell_picker_options, toggle_write,
};

#[cfg(test)]
use picks::{ProfileSchemePick, windows_shell_options_from, with_wsl_rows};
mod profiles;

pub use profiles::{
    ProfileDeletePress, ProfileDraft, ProfileDraftMode, ProfileDraftTransition, ProfileEnvRow,
    ProfileField, ProfileFieldError, ProfileSavePlan, ProfileWrite, ReorderDirection,
    apply_profile_draft_transition, armed_profile_delete_row, can_move, clone_name,
    default_after_rename, draft_after_delete, env_map_from_rows, env_row_errors, env_rows_from_map,
    move_profile, plan_profile_delete, plan_profile_offer, plan_profile_reorder, plan_profile_save,
    plugin_pick_rows, plugin_pick_toggle, profile_named, selection_after_delete,
    selection_after_move, selection_after_save,
};

#[cfg(test)]
use profiles::{
    add_profile, apply_edit, default_after_delete, name_unique, parse_cwd, remove_profile,
};
mod search;
mod writes;

use writes::scheme_index;
pub use writes::{
    ApplyTiming, BACKGROUND_IMAGE_MODE_OPTIONS, BlurDecision, EDGE_OPTIONS, H_ALIGN_OPTIONS,
    INPUT_MODE_OPTIONS, KEYBOARD_MODE_OPTIONS, LAYER_OPTIONS, NEW_TAB_CWD_OPTIONS, PlannedWrite,
    SettingsBuffer, THEME_PREFERENCE_OPTIONS, TextField, apply_timing, blur_decision,
    clamp_height_percent, clamp_opacity, clamp_width_percent, dropdown_selected, dropdown_write,
    parse_args, parse_command_notify_secs, parse_scrollback, slider_release_write, submit_write,
};

pub use search::{
    SearchFilter, SearchRow, command_search_rows, page_after_clear, row_matches, search_filter,
    search_rows,
};

/// The write kind a config change came from, deciding echo handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteKind {
    /// Geometry was already applied before the write (drag release):
    /// absorb the echo, skip the reshape.
    PreApplied,
    /// Nothing applied yet (settings drawer): let the echo reshape.
    Bare,
}

/// A settings section: the grouping of the window's cards. The
/// sections' [`keys`](Section::keys) together are the
/// control→key map — every exposed key exactly once. The derived
/// order is the display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Appearance,
    Window,
    Tabs,
    Dropdown,
    Terminal,
    /// The prompt-line surfaces: the mode and position dropdowns, the
    /// per-feature toggles, and the provider knobs that survived the cull.
    AutoComplete,
    Advanced,
}

impl Section {
    /// Every section, in display order. Runtime iterates
    /// `tab_sections`; ALL is the registry whose partition the
    /// inline tests pin (every section exactly once, every exposed
    /// key exactly once) — a library export here, so it stood
    /// dead-code-marked only in the bin it left.
    pub const ALL: [Section; 7] = [
        Section::Appearance,
        Section::Window,
        Section::Tabs,
        Section::Dropdown,
        Section::Terminal,
        Section::AutoComplete,
        Section::Advanced,
    ];

    /// The config keys this section's controls write, in display
    /// order. Across all sections every exposed key appears exactly
    /// once — pinned by test.
    pub const fn keys(self) -> &'static [ConfigKey] {
        match self {
            Section::Appearance => &[
                ConfigKey::FontName,
                ConfigKey::FontSize,
                ConfigKey::Opacity,
                ConfigKey::ColorSchemeDark,
                ConfigKey::ColorSchemeLight,
                ConfigKey::ThemePreference,
                // The background rows (pane-background) close the
                // section: the scheme rows keep their placement pin.
                ConfigKey::BackgroundImage,
                ConfigKey::BackgroundImageMode,
                ConfigKey::BackgroundImageOpacity,
            ],
            Section::Window => &[
                ConfigKey::HeightPercent,
                ConfigKey::WidthPercent,
                ConfigKey::HAlign,
                ConfigKey::Edge,
            ],
            Section::Tabs => &[
                ConfigKey::HideButtonEnabled,
                ConfigKey::NewTabAfterCurrent,
                ConfigKey::NewTabCwd,
                ConfigKey::CloseConfirmationEnabled,
                ConfigKey::SessionPersistenceEnabled,
            ],
            Section::Dropdown => &[
                ConfigKey::HideOnFocusLoss,
                ConfigKey::SlideAnimationEnabled,
                // The summon hotkey's row (macos-hotkey mh-4): the
                // Dropdown section hosts it — the drop-down's own
                // behavior card, the summon being its front door.
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                ConfigKey::Hotkey,
                // The login entry's switch: it live-edits the setting
                // wherever the entry can exist — Windows's Run key,
                // macOS's LaunchAgents plist — and nowhere else.
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                ConfigKey::StartAtLogin,
            ],
            Section::Terminal => &[
                ConfigKey::Shell,
                ConfigKey::Args,
                ConfigKey::DefaultCwd,
                ConfigKey::ScrollbackLines,
                // The scrollbar's toggle: the scroll family's strip, beside
                // its capacity row.
                ConfigKey::ScrollbarVisible,
                ConfigKey::BellNotificationEnabled,
                ConfigKey::CommandFinishNotificationEnabled,
                ConfigKey::CommandFinishNotificationAfterSecs,
                ConfigKey::ImagesEnabled,
                ConfigKey::ShellIntegration,
            ],
            Section::AutoComplete => &[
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
            ],
            Section::Advanced => &[
                ConfigKey::RespectPanel,
                ConfigKey::Layer,
                ConfigKey::KeyboardMode,
            ],
        }
    }
}

/// Every config key the settings window exposes: all of `DropTermConfig`
/// except `output`, which is dead at runtime and unreachable from the UI.
/// The two drawer keys retired with the window: the width key had no pane
/// left to drag and the click-close key no terminal beneath to click, a
/// file still carrying either retired line keeps loading and ignores it
/// (pinned by test).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfigKey {
    HeightPercent,
    WidthPercent,
    HAlign,
    Edge,
    FontName,
    FontSize,
    Opacity,
    HideOnFocusLoss,
    /// The summon hotkey's field (macos-hotkey mh-4) — the mac-only
    /// row: the parser-validated `Modifier+…+Key` string, committed
    /// on submit, live-re-registering through the shell's echo path.
    /// The key itself serializes on both OSes (mh-1); this variant is
    /// the UI surface, absent on linux where the row never shows.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Hotkey,
    /// Run at login: the Drop-down card's switch writes it on Windows
    /// and macOS (mac-login); on Linux the key loads and no row shows.
    StartAtLogin,
    SessionPersistenceEnabled,
    SlideAnimationEnabled,
    BellNotificationEnabled,
    /// The finished-command notification's kill switch, the Terminal card's
    /// toggle beside the bell, honored at the next finish.
    CommandFinishNotificationEnabled,
    /// The finished-command notification's minimum duration in seconds, the
    /// Terminal card's numeric row, the scrollback parse shape.
    CommandFinishNotificationAfterSecs,
    /// The suggestion mode, the Auto complete card's dropdown: `Native`
    /// (the default) is the bare shell, `Rich` the suggestions over the
    /// shell's line. Per-profile through `Profile::input_mode`; flips apply
    /// live on the echo.
    InputMode,
    /// The ghost's own toggle, the old `autosuggestions_enabled` role under
    /// its decoupled name: `false` darkens the ghost alone, flipping live.
    InputGhost,
    /// The completion menu's own toggle, the old
    /// `autosuggestions_menu_enabled` role: `false` removes the menu
    /// surface exactly, the ghost untouched; a showing menu closes the
    /// moment the switch lands.
    InputMenu,
    /// The auto-popup toggle, the old `autosuggestions_menu_auto` role:
    /// with it on the menu opens as you type behind the parity gates;
    /// `false` leaves the list to Tab and the chord.
    InputAutoPopup,
    /// The menu rows' corpus descriptions.
    InputDescriptions,
    /// The menu rows' type badges, cmd/flag/folder/file/hist/env/sub.
    InputBadges,
    /// The menu rows' icons.
    InputIcons,
    /// The argument hint line above the menu.
    InputArgumentHint,
    /// The menu's density switch: comfortable rows (the default) or
    /// compact.
    InputCompactRows,
    /// The path provider's own toggle, the Auto complete card's row beside
    /// the mode dropdowns, flipping live at the next typed prefix; `false`
    /// restores history-only suggestions exactly.
    AutosuggestionsPathsEnabled,
    /// The command-name provider's own toggle, the Terminal card's row
    /// beside its siblings, flipping live at the next typed prefix; `false`
    /// restores history-only suggestions exactly.
    AutosuggestionsCommandsEnabled,
    /// The installed extended tier's kill switch (suggest-embed
    /// spec, the generous default) — the Terminal card's row beside
    /// its siblings: the packaged `completions-extended.toml` adds
    /// beside the embedded floor while on. An off flip reloads the
    /// table on the echo's `set_config` pass (the floor answers
    /// alone); on adds the tier again, the already-parsed file
    /// reused — a system data file does not change under a running
    /// app.
    AutosuggestionsCompletionsExtended,
    /// The autosuggest idle-delay display gate, the Auto complete card's
    /// numeric row beside the provider toggles: a qualifying suggestion
    /// waits until the typed segment has been stable this many
    /// milliseconds. `0` is fish parity (the ghost appears the moment it
    /// computes); the knob applies live, and it changes *when* a suggestion
    /// is seen, never *which* one wins.
    AutosuggestionsDelayMs,
    /// The inline-image kill switch, the Terminal card's row: OSC 1337
    /// sequences decode and ride the grid like text while on. An off flip
    /// makes the arm inert at the next arrival, nothing decodes, nothing
    /// places; placed cells and stored pixels stand either way. Sixel stays
    /// deferred; `inline=0` renders nothing whatever the key says.
    ImagesEnabled,
    /// The terminal scrollbar's toggle, the Terminal card's switch beside
    /// the scrollback row: the pane's right-edge strip and its thumb stand
    /// while on, the grid taking the width back when off. Flips apply live.
    ScrollbarVisible,
    /// The shell-integration kill switch, the Terminal card's toggle: on,
    /// spawned bash/zsh/fish, and PowerShell, on Windows, carry
    /// `DropTerm`'s own emitters (prompt marks, exit codes, cwd); `false`
    /// spawns every shell untouched. Read once per spawn.
    ShellIntegration,
    NewTabAfterCurrent,
    NewTabCwd,
    CloseConfirmationEnabled,
    /// The tab strip's hide button: the Tabs card's "Show the hide button"
    /// switch. `true` (the default) lays the arrow left of the gear; a flip
    /// applies live.
    HideButtonEnabled,
    Shell,
    Args,
    DefaultCwd,
    ScrollbackLines,
    Layer,
    KeyboardMode,
    RespectPanel,
    ColorSchemeDark,
    ColorSchemeLight,
    ThemePreference,
    /// The backdrop's path (pane-background): the text row through
    /// `parse_cwd` — an empty field clears to `None`, the path lands
    /// verbatim; `~` expands at resolve, never in the file.
    BackgroundImage,
    /// The backdrop's fit (pane-background): the three-option
    /// dropdown over [`BACKGROUND_IMAGE_MODE_OPTIONS`].
    BackgroundImageMode,
    /// The backdrop's readability knob (pane-background): the 0-100
    /// slider riding `clamp_opacity`.
    BackgroundImageOpacity,
    /// The wizard's summon page's settled flag (onboarding-wizard
    /// spec, R9, 2026-11-29) — written programmatically by the page's
    /// answers, never a drawer control row.
    OnboardingDismissed,
    /// The setup wizard's GNOME extension page, settled: written
    /// programmatically from the page's two answers, never a Settings row.
    GnomeExtensionAsked,
    /// The setup wizard's suggestions page, settled: written
    /// programmatically from the page's two answers, **Turn on
    /// suggestions** or **Skip**, never a Settings row.
    OnboardingAutocompleteSettled,
    /// The setup wizard's plugins page, settled: written programmatically
    /// by the footer's forward button, **Skip** or **Next**; never a
    /// Settings row.
    OnboardingPluginsSettled,
    /// The setup wizard's Start with Windows page, settled: written
    /// programmatically from the page's answer, switch on or **Skip**,
    /// never a Settings row.
    OnboardingStartAtLoginSettled,
    /// The side panel's gate: the Side panel page's switch writes it, and
    /// the rail stands or leaves on the config echo's next view pass.
    PanelRailEnabled,
    /// The side panel's section list: the Side panel page's rows write it,
    /// one whole list per press.
    PanelRailSections,
    /// The left side panel's gate: the Side panel page's second switch
    /// writes it, and the left rail stands or leaves on the next frame.
    LeftRailEnabled,
    /// The left side panel's section list: the Side panel page's second
    /// list's rows write it, one whole list per press.
    LeftRailSections,
    /// The side panel's width in pixels: a settled rail drag writes it; no
    /// Settings row hosts it.
    PanelRailWidthPx,
    /// The left side panel's width in pixels: a settled left-rail drag
    /// writes it; no Settings row hosts it.
    LeftRailWidthPx,
}

/// A settings page: one sidebar entry and the rows its content
/// pane shows. The seven section pages each host exactly one
/// [`Section`] ([`page_section`]); Profiles, Keybindings, Plugins, and
/// Side panel host none (their pages are the manager, the editor, the
/// plugin-declared rows, and the rail's switch and list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    /// How the terminal looks: the Appearance section.
    Appearance,
    /// The drop-down's shape on screen: the Window section.
    Window,
    /// The tab strip's rows: the Tabs section.
    Tabs,
    /// The drop-down's mechanics: the Dropdown section.
    Dropdown,
    /// The terminal engine's rows: the Terminal section.
    Terminal,
    /// The prompt-line surfaces: the `AutoComplete` section.
    AutoComplete,
    /// The profile manager — no sections, so it never perturbs
    /// the section partition.
    Profiles,
    /// The keybinding editor — no sections, so it never perturbs
    /// the section partition.
    Keybindings,
    /// The General page: the General information block over the power
    /// controls, the Advanced section. The strip names the page General;
    /// the section keeps the Advanced heading.
    Advanced,
    /// The plugin-declared rows — no sections, so it never perturbs
    /// the section partition; the rows come from the manifest scan,
    /// not from any config key (plugin-manifest PM5).
    Plugins,
    /// The side panel's switch and its section list, no sections, so it
    /// never perturbs the section partition.
    SidePanel,
}

/// The [`Section`] a page hosts: exactly one for the seven section
/// pages, none for Profiles, Keybindings, Plugins, and Side panel.
/// Every [`Section`] is exactly one page's — the exposed-key
/// exactly-once pin is re-expressed over this partition, so
/// regrouping can never drop or duplicate a card.
pub const fn page_section(page: SettingsPage) -> Option<Section> {
    match page {
        SettingsPage::Appearance => Some(Section::Appearance),
        SettingsPage::Window => Some(Section::Window),
        SettingsPage::Tabs => Some(Section::Tabs),
        SettingsPage::Dropdown => Some(Section::Dropdown),
        SettingsPage::Terminal => Some(Section::Terminal),
        SettingsPage::AutoComplete => Some(Section::AutoComplete),
        SettingsPage::Advanced => Some(Section::Advanced),
        SettingsPage::Profiles
        | SettingsPage::Keybindings
        | SettingsPage::Plugins
        | SettingsPage::SidePanel => None,
    }
}

/// The sidebar's three headers and their pages, in page order — the
/// nav's single source, so no row can exist without a page to
/// serve it. The palette's Settings rows follow the same order.
/// General leads the Terminal group (owner feedback on the
/// settings-general spec, 2026-12-06): the strip's first link is the
/// page a new reader wants.
pub const NAV_GROUPS: [(&str, &[SettingsPage]); 3] = [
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
        ],
    ),
    (
        "Profiles & keys",
        &[SettingsPage::Profiles, SettingsPage::Keybindings],
    ),
    ("Plugins", &[SettingsPage::Plugins]),
];

/// The header a page sits under — [`NAV_GROUPS`]'s per-page view,
/// so the grouping has one copy.
pub const fn page_group(page: SettingsPage) -> &'static str {
    match page {
        SettingsPage::Profiles | SettingsPage::Keybindings => "Profiles & keys",
        SettingsPage::Plugins => "Plugins",
        _ => "Terminal",
    }
}

/// The page's label — the section's title, or `Profiles` /
/// `Keybindings`. Hardcoded English like every label in this
/// window.
pub const fn page_title(page: SettingsPage) -> &'static str {
    match page {
        SettingsPage::Appearance => Section::Appearance.title(),
        SettingsPage::Window => Section::Window.title(),
        SettingsPage::Tabs => Section::Tabs.title(),
        SettingsPage::Dropdown => Section::Dropdown.title(),
        SettingsPage::Terminal => Section::Terminal.title(),
        SettingsPage::AutoComplete => Section::AutoComplete.title(),
        // The strip names this page General ; its section keeps the
        // Advanced heading under the General block, the one section page
        // whose title is not its section's.
        SettingsPage::Advanced => "General",
        SettingsPage::Profiles => "Profiles",
        SettingsPage::Keybindings => "Keybindings",
        SettingsPage::Plugins => "Plugins",
        SettingsPage::SidePanel => "Side panel",
    }
}

impl SettingsPage {
    /// Every page, in page order (General first — [`NAV_GROUPS`]'s
    /// lead) — the nav's rows come from this list and nothing else,
    /// and the palette's Settings rows follow it too.
    pub const ALL: [SettingsPage; 11] = [
        SettingsPage::Advanced,
        SettingsPage::Appearance,
        SettingsPage::Window,
        SettingsPage::Tabs,
        SettingsPage::SidePanel,
        SettingsPage::Dropdown,
        SettingsPage::Terminal,
        SettingsPage::AutoComplete,
        SettingsPage::Profiles,
        SettingsPage::Keybindings,
        SettingsPage::Plugins,
    ];
}

// --- the sidebar search's pure half (settings-search SS1): the
// searchable rows, the word matcher, the filter's selection, and the
// clear's landing. Display-only — nothing here writes. ---

// --- the Profiles page's pure half: the write-time contract over the
// profile model (cascades, seeding, list transforms, draft gating) ---

/// The Keybindings tab's whole-map write: the complete
/// `custom_key_binds` map, persisted in one section save — the
/// [`ProfileWrite`] precedent for a map-shaped key. A rebind, a
/// clear (the empty-key entry), and a revert (entry removal) are the
/// same whole-map write, and the
/// scalar [`PlannedWrite`]/[`ConfigKey`] surface stays untouched —
/// the 23 exposed keys never grow a 24th — close-confirm and
/// drawer-click-close since grew the count to 25, default-spawn's
/// two rows to 27, the band's per-segment Show rows to 35, the
/// un-parked click-close's own row beyond that.
#[derive(Debug, Clone, PartialEq)]
pub struct KeybindsWrite(pub std::collections::BTreeMap<String, crate::core::keybinds::Binding>);

impl KeybindsWrite {
    /// Persist through the config store — [`ProfileWrite::persist`]'s
    /// discipline for the one-key section: re-read the keybinds
    /// section (a file that does not parse is moved aside to `.bak`
    /// by the load, its text kept before the overwrite), replace the
    /// whole map, save the section atomically. No live fallback is
    /// needed — the write replaces the section's only key. The
    /// failure is the caller's to log.
    ///
    /// # Errors
    ///
    /// Returns the store's [`io::Error`] when the section save
    /// fails; the file on disk is left intact.
    pub fn persist(&self, dir: &Path) -> Result<(), io::Error> {
        let path = dir.join(store::KEYBINDS_FILE);
        let mut section: KeybindsSection = store::load(&path).unwrap_or_default();
        section.custom_key_binds = self.0.clone();
        store::save_atomic(&path, &section)
    }
}

// --- the default-profile picker ---

impl ConfigKey {
    /// The control's human-facing label (its file field is
    /// [`ConfigKey::key_name`]). (Moved from the libcosmic view by
    /// the gpui-chrome spec: the labels are the control map's face,
    /// every frontend's drawer renders them.)
    pub const fn label(self) -> &'static str {
        match self {
            ConfigKey::HeightPercent => "Height",
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            ConfigKey::Hotkey => "Summon hotkey",
            ConfigKey::OnboardingDismissed => "Summon key page answered",
            ConfigKey::GnomeExtensionAsked => "GNOME extension page answered",
            ConfigKey::OnboardingAutocompleteSettled => "Suggestions page answered",
            ConfigKey::OnboardingStartAtLoginSettled => "Start with Windows page answered",
            // The switch's label names its OS's entry: macOS signs in
            // to no "Windows" (mac-login).
            #[cfg(target_os = "macos")]
            ConfigKey::StartAtLogin => "Start at login",
            #[cfg(not(target_os = "macos"))]
            ConfigKey::StartAtLogin => "Start with Windows",
            ConfigKey::OnboardingPluginsSettled => "Plugins page answered",
            ConfigKey::WidthPercent => "Width",
            ConfigKey::HAlign => "Alignment",
            ConfigKey::Edge => "Edge",
            ConfigKey::FontName => "Font",
            ConfigKey::FontSize => "Font size",
            ConfigKey::Opacity => "Opacity",
            ConfigKey::HideOnFocusLoss => "Hide on focus loss",
            ConfigKey::SessionPersistenceEnabled => "Session persistence",
            ConfigKey::SlideAnimationEnabled => "Slide animation",
            ConfigKey::BellNotificationEnabled => "Bell notifications",
            ConfigKey::CommandFinishNotificationEnabled => "Command finish notifications",
            ConfigKey::CommandFinishNotificationAfterSecs => "Command finish threshold (seconds)",
            ConfigKey::InputMode => "Input mode",
            ConfigKey::InputGhost => "Ghost text",
            ConfigKey::InputMenu => "Completion menu",
            ConfigKey::InputAutoPopup => "Auto-popup while typing",
            ConfigKey::InputDescriptions => "Row descriptions",
            ConfigKey::InputBadges => "Type badges",
            ConfigKey::InputIcons => "Row icons",
            ConfigKey::InputArgumentHint => "Argument hint line",
            ConfigKey::InputCompactRows => "Compact rows",
            ConfigKey::AutosuggestionsPathsEnabled => "Path completion",
            ConfigKey::AutosuggestionsCommandsEnabled => "Command completion",
            ConfigKey::AutosuggestionsCompletionsExtended => "Extended completions",
            ConfigKey::ImagesEnabled => "Inline images",
            ConfigKey::ScrollbarVisible => "Show the scrollbar",
            ConfigKey::ShellIntegration => "Shell integration",
            ConfigKey::AutosuggestionsDelayMs => "Suggestion delay (milliseconds)",
            ConfigKey::NewTabAfterCurrent => "New tabs after current tab",
            ConfigKey::HideButtonEnabled => "Show the hide button",
            ConfigKey::NewTabCwd => "New tab directory",
            ConfigKey::CloseConfirmationEnabled => "Confirm closing a tab with a running process",
            ConfigKey::RespectPanel => "Respect panel",
            ConfigKey::Shell => "Shell",
            ConfigKey::Args => "Arguments",
            ConfigKey::DefaultCwd => "Default directory",
            ConfigKey::ScrollbackLines => "Scrollback lines",
            ConfigKey::Layer => "Layer",
            ConfigKey::KeyboardMode => "Keyboard mode",
            ConfigKey::ColorSchemeDark => "Dark color scheme",
            ConfigKey::ColorSchemeLight => "Light color scheme",
            ConfigKey::ThemePreference => "Application theme",
            ConfigKey::BackgroundImage => "Background image",
            ConfigKey::BackgroundImageMode => "Background image fit",
            ConfigKey::BackgroundImageOpacity => "Background image opacity",
            ConfigKey::PanelRailEnabled => "Show the side panel",
            ConfigKey::PanelRailSections => "Side panel sections",
            ConfigKey::PanelRailWidthPx => "Side panel width",
            ConfigKey::LeftRailEnabled => "Show the left side panel",
            ConfigKey::LeftRailSections => "Left side panel sections",
            ConfigKey::LeftRailWidthPx => "Left side panel width",
        }
    }
}

impl Section {
    /// The card's heading text. (Moved from the libcosmic view by
    /// the gpui-chrome spec: the headings are the control map's
    /// face, every frontend's drawer renders them.)
    pub const fn title(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Window => "Window",
            Section::Tabs => "Tabs",
            Section::Dropdown => "Dropdown",
            Section::Terminal => "Terminal",
            Section::AutoComplete => "Auto complete",
            Section::Advanced => "Advanced",
        }
    }
}

/// The item description a key renders: one short line on what the
/// field does, the wording table of SPEC-settings-captions.md. A
/// wording change edits that table and this match in the same
/// commit; the pin is `tests/captions.rs`. Timing appears only where
/// it would surprise (the new-tabs family, the next-show pair, the
/// session save); a live key's line names none. (Pure control-map
/// data, both frontends' drawers render it.)
pub fn drawer_description(key: ConfigKey) -> String {
    match key {
        ConfigKey::FontName => "Typeface the terminal renders in".into(),
        ConfigKey::FontSize => "Point size of the terminal text".into(),
        ConfigKey::Opacity => "How opaque the terminal background is".into(),
        ConfigKey::ColorSchemeDark => "Scheme while the system is in dark mode".into(),
        ConfigKey::ColorSchemeLight => "Scheme while the system is in light mode".into(),
        ConfigKey::ThemePreference => "Follow the OS theme, or pin dark or light".into(),
        ConfigKey::BackgroundImage => "Image painted under the terminal grid".into(),
        ConfigKey::BackgroundImageMode => "How the image fills the pane".into(),
        ConfigKey::BackgroundImageOpacity => "How much of the image shows through".into(),
        ConfigKey::HeightPercent => "Surface height as a share of the screen".into(),
        ConfigKey::WidthPercent => "Surface width as a share of the screen".into(),
        ConfigKey::HAlign => "Horizontal placement when narrower than full width".into(),
        ConfigKey::Edge => "The screen edge the terminal drops from".into(),
        ConfigKey::HideButtonEnabled => "The hide arrow at the strip's left end".into(),
        ConfigKey::NewTabAfterCurrent => {
            "New tabs land beside the active tab instead of the list's end".into()
        }
        // A set, existing default still owns command, cwd, env, and
        // colors outright (ruling 4); the picker and `default_cwd`
        // govern only the no-default path.
        ConfigKey::NewTabCwd => {
            "Where plain new tabs open — a default profile still owns plain spawns".into()
        }
        ConfigKey::CloseConfirmationEnabled => "Ask first while a foreground process runs".into(),
        ConfigKey::SessionPersistenceEnabled => {
            "Save on change, restore on launch — a flip lands at the next save".into()
        }
        ConfigKey::HideOnFocusLoss => "Hide the terminal when another window takes focus".into(),
        ConfigKey::SlideAnimationEnabled => "Animate show and hide with a 150 ms slide".into(),
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        ConfigKey::Hotkey => "The global key that shows and hides the terminal".into(),
        // The variant loads on every OS; only macOS and Windows host
        // the row, so Linux never renders this line.
        ConfigKey::StartAtLogin => "Run at sign-in, hidden, ready to summon".into(),
        ConfigKey::Shell => {
            "The shell new tabs run — a default profile still owns plain spawns".into()
        }
        ConfigKey::Args => "Extra arguments for the shell — new tabs only".into(),
        ConfigKey::DefaultCwd => {
            "Where the Default mode opens new tabs — a default profile still owns plain spawns"
                .into()
        }
        ConfigKey::ScrollbackLines => "Lines of history each tab keeps — new tabs only".into(),
        ConfigKey::ScrollbarVisible => "The scrollbar at the pane's right edge".into(),
        ConfigKey::BellNotificationEnabled => "Notify when a bell rings while hidden".into(),
        ConfigKey::CommandFinishNotificationEnabled => {
            "Notify when a command finishes while hidden".into()
        }
        ConfigKey::CommandFinishNotificationAfterSecs => {
            "Minimum run time a command needs to notify".into()
        }
        ConfigKey::ImagesEnabled => "Decode and render inline images in the grid".into(),
        ConfigKey::ShellIntegration => {
            "Prompt marks, exit codes, and cwd for spawned shells — new tabs only".into()
        }
        ConfigKey::InputMode => "Rich suggestions over the prompt, or the bare shell".into(),
        ConfigKey::InputGhost => "The grey inline suggestion ahead of the cursor".into(),
        ConfigKey::InputMenu => "The suggestion menu above the prompt line".into(),
        ConfigKey::InputAutoPopup => "Pop the menu as you type; off leaves it to Tab".into(),
        ConfigKey::InputDescriptions => "One-line command descriptions on menu rows".into(),
        ConfigKey::InputBadges => "Type marks — cmd, flag, folder — on menu rows".into(),
        ConfigKey::InputIcons => "An icon on each menu row".into(),
        ConfigKey::InputArgumentHint => "The argument hint above the menu".into(),
        ConfigKey::InputCompactRows => "Denser menu rows".into(),
        ConfigKey::AutosuggestionsPathsEnabled => {
            "Suggest file and folder paths as you type".into()
        }
        ConfigKey::AutosuggestionsCommandsEnabled => "Suggest command names as you type".into(),
        // The extended tier's honest state line (suggest-embed spec,
        // OQ-1's recommended wording): the count and the path — the
        // one thing a user needs when it reads "not installed".
        ConfigKey::AutosuggestionsCompletionsExtended => {
            match crate::core::terminal::suggest::extended_tier_status() {
                Some((count, path)) => {
                    format!("{count} more commands — found at {}", path.display())
                }
                None => "not installed".into(),
            }
        }
        ConfigKey::AutosuggestionsDelayMs => {
            "Typing pause before a suggestion appears; 0 is immediate".into()
        }
        ConfigKey::RespectPanel => "Keep the drop-down below panels and docks".into(),
        ConfigKey::Layer => "The Wayland layer the surface sits on — next show".into(),
        ConfigKey::KeyboardMode => "How the surface takes keyboard focus — next show".into(),
        ConfigKey::PanelRailEnabled => "The rail of sections beside the pane".into(),
        ConfigKey::LeftRailEnabled => "The same rail on the pane's left".into(),
        // These keys host no caption row: the five wizard flags are
        // written programmatically, and the rail section lists and
        // width rows draw their own copy.
        ConfigKey::OnboardingDismissed
        | ConfigKey::GnomeExtensionAsked
        | ConfigKey::OnboardingAutocompleteSettled
        | ConfigKey::OnboardingPluginsSettled
        | ConfigKey::OnboardingStartAtLoginSettled
        | ConfigKey::PanelRailSections
        | ConfigKey::LeftRailSections
        | ConfigKey::PanelRailWidthPx
        | ConfigKey::LeftRailWidthPx => String::new(),
    }
}

#[cfg(test)]
mod tests;
