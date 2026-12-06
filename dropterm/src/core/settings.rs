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
    /// The prompt-line surfaces (rich-input spec): the mode and
    /// position dropdowns, the per-feature toggles, and the provider
    /// knobs that survived the cull.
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
                // The login entry's switch (windows-hotkey P58):
                // Start with Windows asks once in the wizard and
                // live-edits here; Windows only (W10).
                #[cfg(target_os = "windows")]
                ConfigKey::StartAtLogin,
            ],
            Section::Terminal => &[
                ConfigKey::Shell,
                ConfigKey::Args,
                ConfigKey::DefaultCwd,
                ConfigKey::ScrollbackLines,
                // The scrollbar's toggle (terminal-scrollbar spec):
                // the scroll family's strip, beside its capacity row.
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

/// Every config key the settings window exposes: all of
/// `DropTermConfig` except `output`, which is dead at runtime and
/// unreachable from the UI. The two drawer keys retired with the
/// window (settings-window SW6): the width key had no pane left to
/// drag and the click-close key no terminal beneath to click — a
/// file still carrying either retired line keeps loading and
/// ignores it (pinned by test).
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
    /// Run at login (windows-hotkey P58): the Drop-down card's
    /// switch on Windows writes it; on macOS and Linux the key
    /// loads and no row shows.
    StartAtLogin,
    SessionPersistenceEnabled,
    SlideAnimationEnabled,
    BellNotificationEnabled,
    /// The finished-command notification's kill switch
    /// (command-notify spec) — the Terminal card's toggle beside the
    /// bell, honored at the next finish.
    CommandFinishNotificationEnabled,
    /// The finished-command notification's minimum duration in
    /// seconds (command-notify spec, OQ-1) — the Terminal card's
    /// numeric row, the scrollback parse shape.
    CommandFinishNotificationAfterSecs,
    /// The suggestion mode (rich-input spec) — the Auto complete
    /// card's dropdown: `Native` (the default) is the bare shell,
    /// `Rich` the suggestions over the shell's line. Per-profile through
    /// `Profile::input_mode`; flips apply live on the echo.
    InputMode,
    /// The ghost's own toggle (rich-input spec) — the old
    /// `autosuggestions_enabled` role under its decoupled name:
    /// `false` darkens the ghost alone, flipping live.
    InputGhost,
    /// The completion menu's own toggle (rich-input spec) — the old
    /// `autosuggestions_menu_enabled` role: `false` removes the menu
    /// surface exactly, the ghost untouched; a showing menu closes
    /// the moment the switch lands.
    InputMenu,
    /// The auto-popup toggle (rich-input spec) — the old
    /// `autosuggestions_menu_auto` role: with it on the menu opens as
    /// you type behind the parity gates; `false` leaves the list to
    /// Tab and the chord.
    InputAutoPopup,
    /// The menu rows' corpus descriptions (rich-input spec).
    InputDescriptions,
    /// The menu rows' type badges — cmd/flag/folder/file/hist/env/sub
    /// (rich-input spec).
    InputBadges,
    /// The menu rows' icons (rich-input spec).
    InputIcons,
    /// The argument hint line above the menu (rich-input spec).
    InputArgumentHint,
    /// The menu's density switch (rich-input spec): comfortable rows
    /// (the default) or compact.
    InputCompactRows,
    /// The path provider's own toggle (path-suggest spec) — the
    /// Auto complete card's row beside the mode dropdowns, flipping
    /// live at the next typed prefix; `false` restores history-only
    /// suggestions exactly.
    AutosuggestionsPathsEnabled,
    /// The command-name provider's own toggle (command-catalog spec)
    /// — the Terminal card's row beside its siblings, flipping live
    /// at the next typed prefix; `false` restores history-only
    /// suggestions exactly.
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
    /// The autosuggest idle-delay display gate (suggest-delay spec) —
    /// the Auto complete card's numeric row beside the provider
    /// toggles: a qualifying suggestion waits until the typed segment
    /// has been stable this many milliseconds. `0` is fish parity
    /// (the ghost appears the moment it computes); the knob applies
    /// live, and it changes *when* a suggestion is seen, never
    /// *which* one wins.
    AutosuggestionsDelayMs,
    /// The inline-image kill switch (iterm-images spec) — the
    /// Terminal card's row: OSC 1337 sequences decode and ride the
    /// grid like text while on. An off flip makes the arm inert at
    /// the next arrival — nothing decodes, nothing places; placed
    /// cells and stored pixels stand either way. Sixel stays
    /// deferred; `inline=0` renders nothing whatever the key says.
    ImagesEnabled,
    /// The terminal scrollbar's toggle (terminal-scrollbar spec) —
    /// the Terminal card's switch beside the scrollback row: the
    /// pane's right-edge strip and its thumb stand while on, the
    /// grid taking the width back when off. Flips apply live.
    ScrollbarVisible,
    /// The shell-integration kill switch (shell-integration spec) —
    /// the Terminal card's toggle: on, spawned bash/zsh/fish — and
    /// PowerShell, on Windows — carry
    /// `DropTerm`'s own emitters (prompt marks, exit codes, cwd);
    /// `false` spawns every shell untouched. Read once per spawn.
    ShellIntegration,
    NewTabAfterCurrent,
    NewTabCwd,
    CloseConfirmationEnabled,
    /// The tab strip's hide button (close-button spec, R3, 2026-11-30):
    /// the Tabs card's "Show the hide button" switch. `true` (the
    /// default) lays the arrow left of the gear; a flip applies live.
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
    /// The setup wizard's GNOME extension page, settled
    /// (onboarding-extension R4): written programmatically from the
    /// page's two answers, never a Settings row.
    GnomeExtensionAsked,
    /// The setup wizard's suggestions page, settled
    /// (onboarding-autocomplete R6, 2026-11-29): written
    /// programmatically from the page's two answers — **Turn on
    /// suggestions** or **Skip** — never a Settings row.
    OnboardingAutocompleteSettled,
    /// The setup wizard's plugins page, settled
    /// (onboarding-plugins R5, 2026-12-01): written programmatically
    /// by the footer's forward button, **Skip** or **Next**; never a
    /// Settings row.
    OnboardingPluginsSettled,
    /// The setup wizard's Start with Windows page, settled
    /// (windows-hotkey P58): written programmatically from the
    /// page's answer — switch on or **Skip** — never a Settings
    /// row.
    OnboardingStartAtLoginSettled,
    /// The side panel's gate (rail-settings spec): the Side panel
    /// page's switch writes it, and the rail stands or leaves on the
    /// config echo's next view pass.
    PanelRailEnabled,
    /// The side panel's section list (rail-settings spec): the Side
    /// panel page's rows write it, one whole list per press.
    PanelRailSections,
    /// The left side panel's gate (left-rail spec): the Side panel
    /// page's second switch writes it, and the left rail stands or
    /// leaves on the next frame.
    LeftRailEnabled,
    /// The left side panel's section list (left-rail spec): the Side
    /// panel page's second list's rows write it, one whole list per
    /// press.
    LeftRailSections,
    /// The side panel's width in pixels (rail-resize spec): a
    /// settled rail drag writes it; no Settings row hosts it.
    PanelRailWidthPx,
    /// The left side panel's width in pixels (rail-resize spec): a
    /// settled left-rail drag writes it; no Settings row hosts it.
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
    /// The General page (settings-general spec): the General
    /// information block over the power controls — the Advanced
    /// section. The strip names the page General; the section keeps
    /// the Advanced heading.
    Advanced,
    /// The plugin-declared rows — no sections, so it never perturbs
    /// the section partition; the rows come from the manifest scan,
    /// not from any config key (plugin-manifest PM5).
    Plugins,
    /// The side panel's switch and its section list — no sections, so
    /// it never perturbs the section partition (rail-settings spec).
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
        // The strip names this page General (settings-general spec);
        // its section keeps the Advanced heading under the General
        // block — the one section page whose title is not its
        // section's.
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

/// The picker's row 0 label: the cleared key, plain shell.
pub const DEFAULT_PICKER_NONE_ROW: &str = "None (plain shell)";

/// The picker's rows: [`DEFAULT_PICKER_NONE_ROW`] first, then one
/// entry per profile in `profiles` Vec order — the same order the `+`
/// dropdown and the context-menu submenu serve.
pub fn default_picker_options(profiles: &[Profile]) -> Vec<String> {
    std::iter::once(DEFAULT_PICKER_NONE_ROW.to_string())
        .chain(profiles.iter().map(|profile| profile.name.clone()))
        .collect()
}

/// The list row [`crate::core::profile::effective_default`] resolves to —
/// the row the page's `default` tag marks. `None` when no default
/// resolves (unset, or dangling: read-side tolerance, no rewrite) —
/// the picker's row 0, plain shell.
pub fn effective_default_row(profiles: &[Profile], default: Option<&str>) -> Option<usize> {
    // The position is found by name (not pointer identity) against
    // the same list `effective_default` resolved it from, so it
    // always exists.
    crate::core::profile::effective_default(profiles, default)
        .and_then(|resolved| profiles.iter().position(|p| p.name == resolved.name))
}

/// The picker's selection row: the row
/// [`crate::core::profile::effective_default`] resolves to — row 0 when no
/// default resolves (unset, or dangling: the picker never displays a
/// name the list lacks; read-side tolerance, no rewrite). Always a
/// row; the caller's `Some` is the dropdown API's shape.
pub fn default_picker_selected(profiles: &[Profile], default: Option<&str>) -> usize {
    // Row 0 is the None row; a resolved default's list row follows.
    effective_default_row(profiles, default).map_or(0, |position| 1 + position)
}

/// The write a picker row commits: row 0 clears the key (`None`), a
/// profile row commits its name. Any other index is stale (the list
/// changed under the open dropdown) and rejects — no write, never an
/// invented value.
pub fn default_picker_write(profiles: &[Profile], index: usize) -> Option<ProfileWrite> {
    match index {
        0 => Some(ProfileWrite::DefaultProfile(None)),
        _ => profiles
            .get(index - 1)
            .map(|profile| ProfileWrite::DefaultProfile(Some(profile.name.clone()))),
    }
}

// --- the profile form's scheme picker: the shared swatch popover
// with a leading Inherit row ---

/// Which scheme picker the app holds open — the two global controls
/// (Appearance) and the profile form's override picker (Profiles).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemePickerId {
    /// A global scheme control — dark or light.
    Global(ConfigKey),
    /// The profile form's override picker.
    ProfileForm,
}

/// Which picker the app holds open — the scheme pickers (the two
/// global Appearance controls and the profile form's override picker)
/// and the Appearance card's font picker — so the one-open-picker
/// rule and the Escape ordering (popover first, then draft, then
/// drawer) cover every popover through one flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerId {
    /// A scheme picker — a global Appearance control or the profile
    /// form's override picker.
    Scheme(SchemePickerId),
    /// The Appearance card's font picker.
    Font,
}

/// The Inherit row's swatch: the global scheme the terminal renders
/// for the current system mode — the dark/light pair resolved for
/// `is_dark`, the same resolution the terminal's color chain applies
/// (user schemes included) — previewed as the popover rows preview
/// themselves. `None` when the configured global name is one the
/// merged registry lacks (the closed control's unknown-name rule: no
/// strip, never an invented palette).
pub fn inherit_scheme_preview(
    config: &DropTermConfig,
    is_dark: bool,
    user_schemes: &[UserScheme],
) -> Option<SchemePreview> {
    let name = crate::core::profile::effective_scheme_name(
        None,
        &config.color_scheme_dark,
        &config.color_scheme_light,
        is_dark,
        user_schemes,
    );
    scheme_preview_by_name(name, user_schemes)
}

/// The merged-registry preview a name resolves to, `None` for a name
/// it lacks — the picker's single find-by-name seam (the Inherit
/// row's resolution and a picked scheme's strip share it).
pub fn scheme_preview_by_name(name: &str, user_schemes: &[UserScheme]) -> Option<SchemePreview> {
    merged_scheme_previews(user_schemes)
        .iter()
        .find(|(option, _)| option == name)
        .map(|(_, preview)| *preview)
}

/// The picker's selection row for a draft's scheme: row 0 (Inherit)
/// when unset — or when the stored name is unknown (a hand-edited
/// config; the control shows the fallback the resolution chain is
/// already serving, never a value it invents) — and the name's
/// option row when set. Mirrors [`default_picker_selected`].
pub fn profile_scheme_selected(scheme: Option<&str>, user_schemes: &[UserScheme]) -> usize {
    scheme
        .and_then(|name| scheme_index(name, user_schemes).map(|position| position + 1))
        .unwrap_or(0)
}

/// What a picker row resolves to: the cleared field, a merged-registry
/// name, or nothing for an out-of-range row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileSchemePick {
    /// Row 0 (Inherit): unset the field — follow the global scheme.
    None,
    /// A scheme row: the name to set.
    Scheme(String),
}

impl ProfileSchemePick {
    /// The `color_scheme` field value the pick writes.
    pub fn field_value(self) -> Option<String> {
        match self {
            Self::None => None,
            Self::Scheme(name) => Some(name),
        }
    }
}

/// The field value a picker row commits: row 0 (Inherit) clears to
/// `None` — follow the global pick — and a scheme row sets its
/// name. Any other index is stale and rejects — no write, never an
/// invented value (the [`dropdown_write`] rule).
pub fn profile_scheme_write(
    index: usize,
    user_schemes: &[UserScheme],
) -> Option<ProfileSchemePick> {
    if index == 0 {
        return Some(ProfileSchemePick::None);
    }
    merged_scheme_names(user_schemes)
        .get(index - 1)
        .map(|name| ProfileSchemePick::Scheme(name.clone()))
}

/// The profile form's font-family dropdown: the selection row for a
/// draft's family. Row 0 ("Use the global font") when unset, or when
/// the stored family is one the list no longer holds (uninstalled,
/// hand-edited): the control never invents a row, the scheme
/// picker's rule. A listed family selects its own row.
pub fn profile_font_selected(font_name: Option<&str>, families: &[String]) -> usize {
    font_name
        .and_then(|name| {
            families
                .iter()
                .position(|family| family == name)
                .map(|row| row + 1)
        })
        .unwrap_or(0)
}

/// What a font-family row resolves to: the cleared field, or a
/// family name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileFontPick {
    /// Row 0 ("Use the global font"): unset the field.
    Global,
    /// A family row: the family to set, verbatim.
    Family(String),
}

impl ProfileFontPick {
    /// The `font_name` field value the pick writes.
    pub fn field_value(self) -> Option<String> {
        match self {
            Self::Global => None,
            Self::Family(family) => Some(family),
        }
    }
}

/// The field value a font-family row commits: row 0 ("Use the global
/// font") clears to `None`, and a family row sets its name. Any
/// other index is stale and rejects, like [`profile_scheme_write`].
pub fn profile_font_write(index: usize, families: &[String]) -> Option<ProfileFontPick> {
    if index == 0 {
        return Some(ProfileFontPick::Global);
    }
    families
        .get(index - 1)
        .map(|family| ProfileFontPick::Family(family.clone()))
}

// --- the pane-option picks (per-profile settings,
// profile-pane-options): the font-family trio's shape over two fixed
// row lists, and the row table the form's "Input and suggestions"
// section renders from ---

/// The boolean dropdown's rows, in order: the global row, then on,
/// then off. [`profile_boolean_write`] reads the same order.
pub const BOOLEAN_PICK_ROWS: &[&str] = &["Use the global setting", "On", "Off"];

/// The mode dropdown's rows, in order. [`profile_mode_write`] reads
/// the same order.
pub const MODE_PICK_ROWS: &[&str] = &["Use the global setting", "Rich", "Native"];

/// The boolean dropdown's selection row for a stored pick: the global
/// row when unset, else "On" or "Off".
pub const fn profile_boolean_selected(pick: Option<bool>) -> usize {
    match pick {
        None => 0,
        Some(true) => 1,
        Some(false) => 2,
    }
}

/// What a boolean dropdown's row resolves to: the cleared field, or
/// an explicit on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileBooleanPick {
    /// Row 0 ("Use the global setting"): unset the field.
    Global,
    /// Row 1 ("On").
    On,
    /// Row 2 ("Off").
    Off,
}

impl ProfileBooleanPick {
    /// The field value the pick writes.
    pub const fn field_value(self) -> Option<bool> {
        match self {
            Self::Global => None,
            Self::On => Some(true),
            Self::Off => Some(false),
        }
    }
}

/// The field value a boolean dropdown's row commits: row 0 ("Use the
/// global setting") clears to `None`, row 1 sets `true`, row 2 sets
/// `false`. Any other index is stale and rejects — no write, never an
/// invented value (the [`dropdown_write`] rule).
pub const fn profile_boolean_write(index: usize) -> Option<ProfileBooleanPick> {
    match index {
        0 => Some(ProfileBooleanPick::Global),
        1 => Some(ProfileBooleanPick::On),
        2 => Some(ProfileBooleanPick::Off),
        _ => None,
    }
}

/// The mode dropdown's selection row for a stored pick: the global
/// row when unset, else the mode's own row.
pub const fn profile_mode_selected(pick: Option<InputMode>) -> usize {
    match pick {
        None => 0,
        Some(InputMode::Rich) => 1,
        Some(InputMode::Native) => 2,
    }
}

/// What the mode dropdown's row resolves to: the cleared field, or
/// one of the two modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileModePick {
    /// Row 0 ("Use the global setting"): unset the field.
    Global,
    /// Row 1 ("Rich").
    Rich,
    /// Row 2 ("Native").
    Native,
}

impl ProfileModePick {
    /// The `input_mode` field value the pick writes.
    pub const fn field_value(self) -> Option<InputMode> {
        match self {
            Self::Global => None,
            Self::Rich => Some(InputMode::Rich),
            Self::Native => Some(InputMode::Native),
        }
    }
}

/// The field value the mode dropdown's row commits: row 0 clears to
/// `None`, rows 1 and 2 set their mode. Any other index is stale and
/// rejects, like [`profile_boolean_write`].
pub const fn profile_mode_write(index: usize) -> Option<ProfileModePick> {
    match index {
        0 => Some(ProfileModePick::Global),
        1 => Some(ProfileModePick::Rich),
        2 => Some(ProfileModePick::Native),
        _ => None,
    }
}

/// The control a row of the "Input and suggestions" section renders
/// as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfilePickControl {
    /// The boolean dropdown ([`BOOLEAN_PICK_ROWS`]).
    Boolean,
    /// The mode dropdown ([`MODE_PICK_ROWS`]).
    Mode,
    /// The delay's text input: a whole number of milliseconds, empty
    /// = inherit.
    Delay,
}

/// One row of the profile form's "Input and suggestions" section: the
/// field its control writes, its label, and the control's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfilePickRow {
    pub field: ProfileField,
    pub label: &'static str,
    pub control: ProfilePickControl,
}

/// The section's rows, in form order: the fourteen "Input and
/// suggestions" fields, then the three behavior overrides
/// (per-profile settings, profile-behavior).
pub const PROFILE_PICK_ROWS: [ProfilePickRow; 17] = [
    ProfilePickRow {
        field: ProfileField::InputMode,
        label: "Suggestions",
        control: ProfilePickControl::Mode,
    },
    ProfilePickRow {
        field: ProfileField::InputGhost,
        label: "Ghost text",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputMenu,
        label: "Completion menu",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputAutoPopup,
        label: "Menu as you type",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputDescriptions,
        label: "Descriptions",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputBadges,
        label: "Badges",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputIcons,
        label: "Icons",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputArgumentHint,
        label: "Argument hint",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::InputCompactRows,
        label: "Compact rows",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::AutosuggestionsPathsEnabled,
        label: "Path completion",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::AutosuggestionsCommandsEnabled,
        label: "Command completion",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::AutosuggestionsHistoryContext,
        label: "History directory context",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::AutosuggestionsDelay,
        label: "Suggest delay (ms)",
        control: ProfilePickControl::Delay,
    },
    ProfilePickRow {
        field: ProfileField::ImagesEnabled,
        label: "Inline images",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::ShellIntegration,
        label: "Shell integration",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::BellNotificationEnabled,
        label: "Bell notifications",
        control: ProfilePickControl::Boolean,
    },
    ProfilePickRow {
        field: ProfileField::CloseConfirmationEnabled,
        label: "Close confirmation",
        control: ProfilePickControl::Boolean,
    },
];

/// The fallback rows offered when `/etc/shells` cannot be read (or
/// parses to nothing): the conventional quartet, static by ruling 1 —
/// a picker is always offered, whatever the file's state.
const SHELL_FALLBACK: &[&str] = &["/bin/bash", "/bin/zsh", "/bin/fish", "/bin/sh"];

/// A picker row's label: the path's basename (`zsh`), the whole path
/// when it has no final component. Basenames only, no suffixes —
/// OQ-1's default ruling. A value naming WSL labels the
/// distribution instead (windows-wsl, P10): `WSL: <name>` for a
/// `wsl.exe -d <name>` value, `WSL` for a bare one.
pub fn shell_label(path: &str) -> String {
    if crate::core::wsl::names_wsl(path) {
        return wsl_value_label(path);
    }
    Path::new(path).file_name().map_or_else(
        || path.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The WSL value's label (windows-wsl, P10): the `-d` pair's value as
/// the rest of the line — a distribution name may carry spaces — the
/// `=` spellings taking their value to the word's end, `WSL` when no
/// pair names one. The first pair answers; the dropdown only ever
/// writes one.
fn wsl_value_label(path: &str) -> String {
    let Some((_, rest)) = path.split_once(char::is_whitespace) else {
        return "WSL".to_owned();
    };
    let mut rest = rest.trim_start();
    while !rest.is_empty() {
        let (word, tail) = match rest.split_once(char::is_whitespace) {
            Some((word, tail)) => (word, tail.trim_start()),
            None => (rest, ""),
        };
        if let Some(value) = word
            .strip_prefix("-d=")
            .or_else(|| word.strip_prefix("--distribution="))
        {
            return format!("WSL: {value}");
        }
        if word == "-d" || word == "--distribution" {
            return if tail.is_empty() {
                "WSL".to_owned()
            } else {
                format!("WSL: {tail}")
            };
        }
        rest = tail;
    }
    "WSL".to_owned()
}

/// The shell picker's options from `/etc/shells` content (`None` =
/// unreadable): one path per non-comment line, deduped by basename
/// (first occurrence wins — `/bin/sh` keeps its file-order priority
/// over `/usr/bin/sh`), then filtered to entries that exist on this
/// system. Unreadable or barren content degrades to the static
/// fallback quartet — never an empty dropdown. Pure over the content
/// string; the existence check is the one machine-dependent leg.
pub fn shell_picker_options(content: Option<&str>) -> Vec<String> {
    let Some(content) = content else {
        return SHELL_FALLBACK
            .iter()
            .map(|path| (*path).to_string())
            .collect();
    };
    let mut basenames: Vec<String> = Vec::new();
    let mut options: Vec<String> = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let basename = shell_label(line);
        if basenames.contains(&basename) {
            continue;
        }
        if !Path::new(line).exists() {
            continue;
        }
        basenames.push(basename);
        options.push(line.to_string());
    }
    if options.is_empty() {
        return SHELL_FALLBACK
            .iter()
            .map(|path| (*path).to_string())
            .collect();
    }
    options
}

/// The write a shell-dropdown pick commits: the option's full path
/// under the existing `shell` key. An index past the list (the file
/// changed under the open dropdown) rejects — the `dropdown_write`
/// rule, dynamic-table edition.
pub fn shell_dropdown_write(options: &[String], index: usize) -> Option<PlannedWrite> {
    options
        .get(index)
        .map(|path| PlannedWrite::Shell(path.clone()))
}

/// The stored shell's dropdown row: the option carrying the exact
/// path. `None` for an off-list value — unset, a custom path, a stale
/// name — so the free-text row remains its editor and the control
/// never invents a selection.
pub fn shell_dropdown_selected(options: &[String], stored: Option<&str>) -> Option<usize> {
    stored.and_then(|path| options.iter().position(|option| option == path))
}

/// `/etc/shells` content, `None` when the file cannot be read — the
/// picker's fallback trigger. Options are built per view (ruling 1),
/// so the view and the pick handler each read it fresh.
pub fn etc_shells_content() -> Option<String> {
    std::fs::read_to_string("/etc/shells").ok()
}

/// The shell dropdown's options, per view (windows-boot, P46): the
/// Linux arm reads `/etc/shells` — the same expression as before the
/// seam — and the Windows arm walks `PATH` for the shells Windows
/// runs, never offering a Unix path. The WSL rows follow (windows-wsl,
/// P64): one row per distribution [`crate::core::wsl::listed`] holds,
/// in list order.
pub fn shell_dropdown_options() -> Vec<String> {
    #[cfg(not(target_os = "windows"))]
    {
        with_wsl_rows(
            shell_picker_options(etc_shells_content().as_deref()),
            &crate::core::wsl::listed(),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .as_deref()
            .map(std::env::split_paths)
            .map(Iterator::collect)
            .unwrap_or_default();
        with_wsl_rows(
            windows_shell_options_from(
                &dirs,
                &["pwsh.exe", "powershell.exe", "cmd.exe"],
                crate::core::config::program_is_runnable,
            ),
            &crate::core::wsl::listed(),
        )
    }
}

/// The dropdown's WSL rows (windows-wsl, P64, P10): one
/// `wsl.exe -d <name>` per distribution, in list order, after the
/// shells. No names, no rows, no message — absent WSL is silence. A
/// name carrying whitespace lists no row: the value grammar spells
/// the pair in words, so such a row could not round-trip a pick (the
/// review's fix; the gap rides the known-issues page).
fn with_wsl_rows(options: Vec<String>, names: &[String]) -> Vec<String> {
    let mut rows = options;
    rows.extend(
        names
            .iter()
            .filter(|name| !name.chars().any(char::is_whitespace))
            .map(|name| format!("wsl.exe -d {name}")),
    );
    rows
}

/// The Windows dropdown's pure core (windows-boot, P46), every input
/// explicit so the rules are table-testable: for each of `names` in
/// the chain's order, the first directory of `dirs` holding it, as
/// its full path; a missing directory contributes nothing; with
/// nothing found the two literals `powershell.exe` and `cmd.exe`, so
/// the dropdown is never empty. The PowerShell entries carry the
/// extras, cmd does not (windows-powershell).
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "only the Windows arm calls it; its pin runs everywhere"
    )
)]
fn windows_shell_options_from(
    dirs: &[PathBuf],
    names: &[&str],
    runnable: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut options: Vec<String> = Vec::new();
    for name in names {
        let found = dirs.iter().find_map(|dir| {
            let spelled = dir.join(name).to_string_lossy().into_owned();
            runnable(&spelled).then_some(spelled)
        });
        if let Some(spelled) = found {
            options.push(spelled);
        }
    }
    if options.is_empty() {
        options.push("powershell.exe".to_string());
        options.push("cmd.exe".to_string());
    }
    options
}

/// The update-path half of a shell-picker pick: rebuild the per-view
/// options from `/etc/shells` and map the row through
/// [`shell_dropdown_write`]. The rebuild is the point — a stale index
/// against a changed file rejects instead of writing the wrong
/// shell.
pub fn shell_pick_write(index: usize) -> Option<PlannedWrite> {
    shell_dropdown_write(&shell_dropdown_options(), index)
}

// --- the font picker's planner trio: the shell dropdown's
// dynamic-list pattern over the app-owned family scan ---

/// The picker's rows under a stored `font_name`: the families in
/// list order, preceded by the stored name itself when no family
/// matches — a hand-edited or uninstalled value stays visible and
/// selectable, never an empty picker.
pub fn font_picker_rows(families: &[String], stored: &str) -> Vec<String> {
    if families.iter().any(|family| family == stored) {
        return families.to_vec();
    }
    // The synthetic leader: the stored value's own row.
    let mut rows = Vec::with_capacity(families.len() + 1);
    rows.push(stored.to_string());
    rows.extend(families.iter().cloned());
    rows
}

/// The picker's selection row for a stored `font_name`: the matching
/// family's row, else the synthetic leading row — the stored value is
/// always the selected one. The match is exact and case-sensitive
/// (`Family::Name`'s own match is exact; a case variant is a
/// different family).
pub fn font_picker_selected(families: &[String], stored: &str) -> usize {
    // A match selects its family's row (no leader exists to offset
    // past); anything else selects the leader at 0 — one expression
    // covers both row spaces.
    families
        .iter()
        .position(|family| family == stored)
        .unwrap_or(0)
}

/// The write a font-picker pick commits: the synthetic leading row
/// commits the stored name itself, a family row its family. An index
/// past the rows (the system's list changed under the open popover)
/// rejects — the [`dropdown_write`] rule, [`shell_pick_write`]'s
/// dynamic-list edition over the app-owned family scan.
pub fn font_pick_write(families: &[String], stored: &str, index: usize) -> Option<PlannedWrite> {
    font_picker_rows(families, stored)
        .get(index)
        .map(|family| PlannedWrite::FontName(family.clone()))
}

/// The write a toggle flip commits. `None` for keys without a toggle.
pub const fn toggle_write(key: ConfigKey, checked: bool) -> Option<PlannedWrite> {
    match key {
        ConfigKey::HideOnFocusLoss => Some(PlannedWrite::HideOnFocusLoss(checked)),
        ConfigKey::SessionPersistenceEnabled => {
            Some(PlannedWrite::SessionPersistenceEnabled(checked))
        }
        ConfigKey::SlideAnimationEnabled => Some(PlannedWrite::SlideAnimationEnabled(checked)),
        ConfigKey::BellNotificationEnabled => Some(PlannedWrite::BellNotificationEnabled(checked)),
        ConfigKey::CommandFinishNotificationEnabled => {
            Some(PlannedWrite::CommandFinishNotificationEnabled(checked))
        }
        ConfigKey::InputGhost => Some(PlannedWrite::InputGhost(checked)),
        ConfigKey::InputMenu => Some(PlannedWrite::InputMenu(checked)),
        ConfigKey::InputAutoPopup => Some(PlannedWrite::InputAutoPopup(checked)),
        ConfigKey::InputDescriptions => Some(PlannedWrite::InputDescriptions(checked)),
        ConfigKey::InputBadges => Some(PlannedWrite::InputBadges(checked)),
        ConfigKey::InputIcons => Some(PlannedWrite::InputIcons(checked)),
        ConfigKey::InputArgumentHint => Some(PlannedWrite::InputArgumentHint(checked)),
        ConfigKey::InputCompactRows => Some(PlannedWrite::InputCompactRows(checked)),
        ConfigKey::AutosuggestionsPathsEnabled => {
            Some(PlannedWrite::AutosuggestionsPathsEnabled(checked))
        }
        ConfigKey::AutosuggestionsCommandsEnabled => {
            Some(PlannedWrite::AutosuggestionsCommandsEnabled(checked))
        }
        ConfigKey::AutosuggestionsCompletionsExtended => {
            Some(PlannedWrite::AutosuggestionsCompletionsExtended(checked))
        }
        ConfigKey::ImagesEnabled => Some(PlannedWrite::ImagesEnabled(checked)),
        ConfigKey::ScrollbarVisible => Some(PlannedWrite::ScrollbarVisible(checked)),
        ConfigKey::ShellIntegration => Some(PlannedWrite::ShellIntegration(checked)),
        ConfigKey::NewTabAfterCurrent => Some(PlannedWrite::NewTabAfterCurrent(checked)),
        ConfigKey::HideButtonEnabled => Some(PlannedWrite::HideButtonEnabled(checked)),
        ConfigKey::CloseConfirmationEnabled => {
            Some(PlannedWrite::CloseConfirmationEnabled(checked))
        }
        ConfigKey::RespectPanel => Some(PlannedWrite::RespectPanel(checked)),
        ConfigKey::OnboardingDismissed => Some(PlannedWrite::OnboardingDismissed(checked)),
        ConfigKey::GnomeExtensionAsked => Some(PlannedWrite::GnomeExtensionAsked(checked)),
        ConfigKey::OnboardingAutocompleteSettled => {
            Some(PlannedWrite::OnboardingAutocompleteSettled(checked))
        }
        ConfigKey::OnboardingStartAtLoginSettled => {
            Some(PlannedWrite::OnboardingStartAtLoginSettled(checked))
        }
        ConfigKey::StartAtLogin => Some(PlannedWrite::StartAtLogin(checked)),
        ConfigKey::OnboardingPluginsSettled => {
            Some(PlannedWrite::OnboardingPluginsSettled(checked))
        }
        ConfigKey::PanelRailEnabled => Some(PlannedWrite::PanelRailEnabled(checked)),
        ConfigKey::LeftRailEnabled => Some(PlannedWrite::LeftRailEnabled(checked)),
        _ => None,
    }
}

/// The font-size band every font input shares: the global slider's
/// range, which the profile form's Save enforces on its override
/// text as "the global range" the profile-manager spec names.
pub const FONT_SIZE_MIN: u16 = 6;
pub const FONT_SIZE_MAX: u16 = 32;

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

/// The item description a key renders: its apply-timing label, with
/// the three plain-spawn rows carrying the `default_profile` note
/// (ruling 4) — a set, existing default still owns command, cwd, env,
/// and colors outright; the picker and `default_cwd` govern only the
/// no-default path. (Moved from the libcosmic view by the
/// gpui-chrome spec: pure control-map data, both frontends' drawers
/// render it.)
pub fn drawer_description(key: ConfigKey) -> String {
    match key {
        ConfigKey::Shell | ConfigKey::NewTabCwd | ConfigKey::DefaultCwd => format!(
            "{} — a default profile still owns plain spawns",
            apply_timing(key).label()
        ),
        // The extended tier's honest state line (suggest-embed spec,
        // OQ-1's recommended wording): the count and the path — the
        // one thing a user needs when it reads "not installed".
        ConfigKey::AutosuggestionsCompletionsExtended => {
            let timing = apply_timing(key).label();
            match crate::core::terminal::suggest::extended_tier_status() {
                Some((count, path)) => {
                    format!(
                        "{timing} — {count} more commands — found at {}",
                        path.display()
                    )
                }
                None => format!("{timing} — not installed"),
            }
        }
        _ => apply_timing(key).label().to_string(),
    }
}

#[cfg(test)]
mod tests;
