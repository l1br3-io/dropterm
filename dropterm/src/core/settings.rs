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

/// The Profiles row's keywords (spec assumption 3): the page matches
/// as a whole, by these words alone.
const PROFILES_KEYWORDS: [&str; 4] = ["profile", "shell", "command", "environment"];

/// The Global group's row title — the summon row's label the
/// Keybindings page renders (the view's `summon_group`).
const GLOBAL_ROW_TITLE: &str = "Toggle the overlay";

/// One searchable row: where it lives and the text a query matches.
pub struct SearchRow {
    pub page: SettingsPage,
    /// The config key for a section row; `None` for a Keybindings or
    /// Profiles row.
    pub key: Option<ConfigKey>,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
}

impl SearchRow {
    /// The section row a key hosts: its label, its live description
    /// (the text the row renders), and its file key name as a
    /// keyword, so `font_size` and "font size" both find it.
    fn for_key(page: SettingsPage, key: ConfigKey) -> Self {
        Self {
            page,
            key: Some(key),
            title: key.label().to_string(),
            description: drawer_description(key),
            keywords: vec![key.key_name().to_string()],
        }
    }

    /// The built-in binding row's search row: the binding's label and
    /// its persisted id as a keyword, with the effective chord — the
    /// live text the row's chip renders — as the description.
    fn for_binding(row: &keybinds::BindingRow, config: &DropTermConfig) -> Self {
        Self {
            page: SettingsPage::Keybindings,
            key: None,
            title: row.label.to_string(),
            description: keybinds::effective_binding(row.id, &config.custom_key_binds)
                .unwrap_or_default(),
            keywords: vec![row.id.to_string()],
        }
    }
}

/// Every searchable row, in page order — built from the live config,
/// because a description can carry live state: every section-hosted
/// key, the Profiles page as one row, the Global group's summon row,
/// and every built-in binding row. The script-command rows are
/// runtime state, not config — the view appends them through
/// [`command_search_rows`].
pub fn search_rows(config: &DropTermConfig) -> Vec<SearchRow> {
    let mut rows: Vec<SearchRow> = Vec::new();
    for page in SettingsPage::ALL {
        if let Some(section) = page_section(page) {
            for key in section.keys() {
                rows.push(SearchRow::for_key(page, *key));
            }
        }
    }
    rows.push(SearchRow {
        page: SettingsPage::Profiles,
        key: None,
        title: page_title(SettingsPage::Profiles).to_string(),
        description: String::new(),
        keywords: PROFILES_KEYWORDS
            .iter()
            .map(|kw| (*kw).to_string())
            .collect(),
    });
    rows.push(SearchRow {
        page: SettingsPage::Keybindings,
        key: None,
        title: GLOBAL_ROW_TITLE.to_string(),
        description: String::new(),
        keywords: Vec::new(),
    });
    for row in keybinds::binding_rows() {
        rows.push(SearchRow::for_binding(row, config));
    }
    rows
}

/// The script-command rows the view appends after the built-ins: one
/// row per live command on the Keybindings page, matched by its
/// name, its description, and its persisted id.
pub fn command_search_rows(commands: &[keybinds::CommandRow]) -> Vec<SearchRow> {
    commands
        .iter()
        .map(|command| SearchRow {
            page: SettingsPage::Keybindings,
            key: None,
            title: command.name.clone(),
            description: command.description.clone(),
            keywords: vec![command.id()],
        })
        .collect()
}

/// Whether the row answers the query (spec assumption 2): every
/// whitespace-separated word of the query appears in the title, the
/// description, or a keyword, ignoring case — words may span the
/// fields. A blank query is true for any row.
pub fn row_matches(row: &SearchRow, query: &str) -> bool {
    let title = row.title.to_lowercase();
    let description = row.description.to_lowercase();
    let keywords: Vec<String> = row.keywords.iter().map(|kw| kw.to_lowercase()).collect();
    query.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        title.contains(&word)
            || description.contains(&word)
            || keywords.iter().any(|keyword| keyword.contains(&word))
    })
}

/// The pages with at least one match, and the selection to show.
pub struct SearchFilter {
    /// The pages with at least one matching row, in page order.
    pub pages: Vec<SettingsPage>,
    /// The page the content pane shows: the current page while it
    /// has a match, else the first matching page; with no match, the
    /// current page stands (spec assumption 4).
    pub show: SettingsPage,
}

/// Filter the rows by the query: the matching pages in page order,
/// and the page to show — the current page while it carries a
/// match, the first match otherwise, the standing page on none.
pub fn search_filter(rows: &[SearchRow], query: &str, current: SettingsPage) -> SearchFilter {
    let pages: Vec<SettingsPage> = SettingsPage::ALL
        .into_iter()
        .filter(|page| {
            rows.iter()
                .any(|row| row.page == *page && row_matches(row, query))
        })
        .collect();
    let show = if pages.contains(&current) {
        current
    } else {
        pages.first().copied().unwrap_or(current)
    };
    SearchFilter { pages, show }
}

/// The page a cleared query lands on (spec assumption 4): the page
/// the user picked while searching, else the page that was open
/// before the query was typed.
pub const fn page_after_clear(picked: Option<SettingsPage>, origin: SettingsPage) -> SettingsPage {
    match picked {
        Some(picked) => picked,
        None => origin,
    }
}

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
fn scheme_index(name: &str, user_schemes: &[UserScheme]) -> Option<usize> {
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

// --- the Profiles page's pure half: the write-time contract over the
// profile model (cascades, seeding, list transforms, draft gating) ---

/// Which direction a reorder press moves a profile: one slot toward
/// the list's head (`Up`) or tail (`Down`) — pure data for
/// [`move_profile`], one write per press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderDirection {
    /// Move one slot toward index 0.
    Up,
    /// Move one slot toward the list's end.
    Down,
}

/// Whether `name` is free to commit under the model's id rule: exact,
/// case-sensitive equality against every profile except the one being
/// edited (`editing`), whose own name is self-excluded — re-committing
/// a profile's own name is not a collision. The write-time half of
/// name-as-id; read time tolerates hand-edited duplicates.
pub fn name_unique(profiles: &[Profile], editing: Option<usize>, name: &str) -> bool {
    !profiles
        .iter()
        .enumerate()
        .any(|(index, profile)| Some(index) != editing && profile.name == name)
}

/// The `default_profile` value after renaming `old_name` to
/// `new_name`: the key follows the rename when it named the renamed
/// profile — the cascade's paired write — and is untouched otherwise
/// (an absent default stays absent).
pub fn default_after_rename(
    default: Option<&str>,
    old_name: &str,
    new_name: &str,
) -> Option<String> {
    match default {
        Some(default_name) if default_name == old_name => Some(new_name.to_string()),
        Some(default_name) => Some(default_name.to_string()),
        None => None,
    }
}

/// The `default_profile` value after deleting `name`: the delete
/// proceeds and the key auto-clears when it named the deleted
/// profile — a write must never dangle (owner ruling 2026-10-05).
pub fn default_after_delete(default: Option<&str>, name: &str) -> Option<String> {
    match default {
        Some(default_name) if default_name != name => Some(default_name.to_string()),
        _ => None,
    }
}

/// The name a cloned draft seeds: the source's name suffixed
/// `(copy)`, escalating to `(copy 2)`, `(copy 3)`, … past collisions,
/// so the seed is always unique against the list it will join — the
/// draft still validates before any write.
pub fn clone_name(profiles: &[Profile], source: &Profile) -> String {
    let mut candidate = format!("{} (copy)", source.name);
    let mut suffix = 2;
    while crate::core::profile::find(profiles, &candidate).is_some() {
        candidate = format!("{} (copy {suffix})", source.name);
        suffix += 1;
    }
    candidate
}

/// Append `addition` at the end of the list: config order is the `+`
/// dropdown / context-menu order, so add lands last by construction.
pub fn add_profile(profiles: &[Profile], addition: Profile) -> Vec<Profile> {
    let mut list = profiles.to_vec();
    list.push(addition);
    list
}

/// Replace the profile at `index` with `edited`, every other slot
/// byte-identical. A stale out-of-bounds index (the config shrank
/// under the click) is a pure no-op, never a panic.
pub fn apply_edit(profiles: &[Profile], index: usize, edited: Profile) -> Vec<Profile> {
    match profiles.get(index) {
        Some(_) => {
            let mut list = profiles.to_vec();
            list[index] = edited;
            list
        }
        None => profiles.to_vec(),
    }
}

/// Drop the profile at `index`; a stale out-of-bounds index is a pure
/// no-op (deleting what is already gone writes nothing).
pub fn remove_profile(profiles: &[Profile], index: usize) -> Vec<Profile> {
    match profiles.get(index) {
        Some(_) => {
            let mut list = profiles.to_vec();
            list.remove(index);
            list
        }
        None => profiles.to_vec(),
    }
}

/// Move the profile at `index` one slot in `direction`, swapping with
/// its neighbor. Boundary rows (and stale out-of-bounds indices) are
/// pure no-ops — the view disables the direction with no neighbor to
/// swap into.
pub fn move_profile(
    profiles: &[Profile],
    index: usize,
    direction: ReorderDirection,
) -> Vec<Profile> {
    let neighbor = match direction {
        ReorderDirection::Up => index.checked_sub(1),
        ReorderDirection::Down => Some(index + 1),
    };
    match neighbor.filter(|neighbor| *neighbor < profiles.len()) {
        Some(neighbor) => {
            let mut list = profiles.to_vec();
            list.swap(index, neighbor);
            list
        }
        None => profiles.to_vec(),
    }
}

/// Parse a `cwd` draft: empty (or whitespace-only) text clears to
/// `None` — the model's default cwd — and any other path is accepted
/// verbatim. Existence is never checked at define time; spawn-time
/// fallback is `profile-launch`'s.
pub fn parse_cwd(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

/// Parse a whole-number override draft — the font size and the
/// autosuggestion delay: empty (or whitespace-only) text clears to
/// `None`, inherit the global value, and any other text parses as the
/// number it must be for Save to have passed (the font size its band,
/// the delay the `u16` it fits). `None` is also the floor for text
/// that does not parse: Save's gate rejects that first, so this arm
/// never carries a planned write.
fn parse_override_whole_number(raw: &str) -> Option<u16> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    raw.parse().ok()
}

// --- the profile form: draft, transactional save, lifecycle ---

/// One of the form's text inputs: the three whole-profile fields,
/// plus the env rows' key and value inputs at their row index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileField {
    /// The profile's name — also its id.
    Name,
    /// The command line to run.
    Command,
    /// The optional working directory (raw path text).
    Cwd,
    /// The scheme pick. No text input exists — the arm is where a
    /// rejected Save's scheme error lives (under the picker).
    Scheme,
    /// The plugin pick list. No text input exists, and no error
    /// state: every pick is valid.
    Plugins,
    /// The font-size override input (raw text; empty = inherit).
    FontSize,
    /// The scrollback-override input (raw text; empty = inherit).
    Scrollback,
    /// The font-family dropdown. No text input exists, and no error
    /// state: a family name is stored verbatim, like the global pick.
    FontName,
    /// The opacity override's toggle and slider. No text input
    /// exists; the arm is where a rejected Save's opacity error lives
    /// (under the control).
    Opacity,
    /// The pane-option dropdowns of "Input and suggestions" (per-
    /// profile settings, profile-pane-options): the suggestion mode
    /// and the twelve booleans. No text input exists, and no error
    /// state — every pick is valid.
    InputMode,
    InputGhost,
    InputMenu,
    InputAutoPopup,
    InputDescriptions,
    InputBadges,
    InputIcons,
    InputArgumentHint,
    InputCompactRows,
    AutosuggestionsPathsEnabled,
    AutosuggestionsCommandsEnabled,
    AutosuggestionsHistoryContext,
    ImagesEnabled,
    /// The behavior dropdowns (per-profile settings, profile-behavior):
    /// the shell-integration, bell-notification, and close-confirmation
    /// overrides. No text input exists, and no error state: every pick
    /// is valid.
    ShellIntegration,
    BellNotificationEnabled,
    CloseConfirmationEnabled,
    /// The autosuggestion-delay override input (raw text; empty =
    /// inherit).
    AutosuggestionsDelay,
    /// Env row `index`'s key input. Also where a rejected Save's row
    /// error renders — the key is the row's name, so the error
    /// belongs under it.
    EnvKey(usize),
    /// Env row `index`'s value input.
    EnvValue(usize),
}

/// Why a form commit rejected, for the inline error under the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileFieldError {
    /// The name is empty or whitespace.
    BlankName,
    /// Another profile already carries the exact name.
    DuplicateName,
    /// The command line has no program to run.
    BlankCommand,
    /// The scheme name is not one of the built-in registry's.
    UnknownScheme,
    /// The font size falls outside the global band ([`FONT_SIZE_MIN`]
    /// – [`FONT_SIZE_MAX`]) or is not a whole number.
    FontOutOfRange,
    /// The scrollback text has no number in it (the parse's clamp
    /// rules absorb everything else, like the global input).
    UnparsableScrollback,
    /// The opacity falls outside the global control's band: above
    /// [`clamp_opacity`]'s ceiling. Zero is a valid, fully
    /// transparent surface.
    OpacityOutOfRange,
    /// The autosuggestion-delay text has no whole number of
    /// milliseconds in it (any `u16` is the global key's, so the
    /// parse is the only rule).
    UnparsableDelay,
    /// An env row carries a value but no key.
    BlankEnvKey,
    /// An env row's key contains `=` — a character environ entry
    /// names cannot carry; splitting a pair is the shell's job.
    EnvKeyEquals,
}

impl ProfileFieldError {
    /// The inline error copy shown under the field.
    pub const fn message(self) -> &'static str {
        match self {
            Self::BlankName => "Name is required",
            Self::DuplicateName => "That name is already taken",
            Self::BlankCommand => "Command needs a program to run",
            Self::UnknownScheme => "Not one of the built-in schemes",
            Self::FontOutOfRange => "Font size must be between 6 and 32",
            Self::UnparsableScrollback => "Scrollback must be a number",
            Self::OpacityOutOfRange => "Opacity must be between 0 and 100",
            Self::UnparsableDelay => "Delay must be a whole number of milliseconds",
            Self::BlankEnvKey => "Variable needs a key",
            Self::EnvKeyEquals => "Keys can't contain '='",
        }
    }
}

/// One env row's buffered text: the key input and the value input.
/// Rows commit as one map — an Enter in either input writes the
/// whole list through [`env_map_from_rows`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileEnvRow {
    /// The key input's buffered text.
    pub key: String,
    /// The value input's buffered text.
    pub value: String,
}

/// The draft rows a stored map seeds: one row per entry, in the
/// map's `BTree` order — the same profile opens the same form every
/// time. `None` (no variables) seeds no rows.
pub fn env_rows_from_map(map: Option<&BTreeMap<String, String>>) -> Vec<ProfileEnvRow> {
    map.map(|entries| {
        entries
            .iter()
            .map(|(key, value)| ProfileEnvRow {
                key: key.clone(),
                value: value.clone(),
            })
            .collect()
    })
    .unwrap_or_default()
}

/// The env map a write lands from the draft's rows. Wholly blank
/// rows drop silently (an abandoned row holds nothing); keys and
/// values trim (the form's uniform write rule — interior characters
/// are verbatim, `=` in a value included); a repeated key keeps its
/// last row (`BTreeMap` insert — the editor offers discrete rows, so
/// duplicates are a non-concern, ruling 1). Rows whose trimmed key is
/// empty or `=`-bearing also drop: [`env_row_errors`] rejects them
/// at Save for the user, and this floor keeps any path that
/// somehow skips the gate from landing a broken environ entry in the
/// store. An empty result is `None` — "no variables" is the field's
/// unset shape, never an empty map.
pub fn env_map_from_rows(rows: &[ProfileEnvRow]) -> Option<BTreeMap<String, String>> {
    let map: BTreeMap<String, String> = rows
        .iter()
        .filter(|row| {
            let key = row.key.trim();
            !key.is_empty() && !key.contains('=')
        })
        .map(|row| (row.key.trim().to_string(), row.value.trim().to_string()))
        .collect();
    (!map.is_empty()).then_some(map)
}

/// Every row that could not enter a map — each as its field-and-
/// error pair, in row order — for the whole-draft gate: a Save
/// rejects with every offending row at once, where the per-field
/// commits stopped at the first. Wholly blank
/// rows never reject (the transform drops them); an empty value is
/// legitimate (`FOO=` is a real variable).
pub fn env_row_errors(rows: &[ProfileEnvRow]) -> Vec<(ProfileField, ProfileFieldError)> {
    rows.iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let key = row.key.trim();
            if key.is_empty() {
                (!row.value.trim().is_empty())
                    .then_some((ProfileField::EnvKey(index), ProfileFieldError::BlankEnvKey))
            } else if key.contains('=') {
                Some((ProfileField::EnvKey(index), ProfileFieldError::EnvKeyEquals))
            } else {
                None
            }
        })
        .collect()
}

/// A plugin list in the store's shape for a set of ids: sorted, and
/// without duplicates.
fn sorted_deduplicated(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids.dedup();
    ids
}

/// One press on the profile form's plugin pick list
/// (profile-plugin-scope): the draft's next list once `id` reads
/// `checked`. `None` is every plugin, so an uncheck from it writes
/// every other scanned id, and a list that ends up checking every
/// scanned id is every plugin again and returns to `None`. A listed
/// id nothing scans is kept through another id's toggle and drops
/// with that normalization, since it names nothing.
pub fn plugin_pick_toggle(
    scanned_ids: &[&str],
    picked: Option<&[String]>,
    id: &str,
    checked: bool,
) -> Option<Vec<String>> {
    let mut ids: Vec<String> = match picked {
        Some(list) => list.to_vec(),
        None if checked => return None,
        None => scanned_ids
            .iter()
            .map(|scanned| (*scanned).to_string())
            .collect(),
    };
    ids.retain(|other| other != id);
    if checked {
        ids.push(id.to_string());
    }
    let ids = sorted_deduplicated(ids);
    let every_scanned_checked = scanned_ids
        .iter()
        .all(|scanned| ids.iter().any(|picked| picked == *scanned));
    (!every_scanned_checked).then_some(ids)
}

/// The pick list's rows over the scanned plugin ids and the draft's
/// list: `(id, checked, installed)`. Every scanned id stands in the
/// scan's order, then each listed id nothing scans once, checked and
/// marked not installed. An unset list checks every row.
pub fn plugin_pick_rows(
    scanned_ids: &[&str],
    picked: Option<&[String]>,
) -> Vec<(String, bool, bool)> {
    let mut rows: Vec<(String, bool, bool)> = scanned_ids
        .iter()
        .map(|id| {
            let checked = picked.is_none_or(|ids| ids.iter().any(|picked| picked == *id));
            ((*id).to_string(), checked, true)
        })
        .collect();
    for id in picked.unwrap_or_default() {
        if !scanned_ids.contains(&id.as_str()) && !rows.iter().any(|(row, ..)| row == id) {
            rows.push((id.clone(), true, false));
        }
    }
    rows
}

/// What the draft is committing as: a fresh profile (Add), a copy of
/// one (Clone), or an edit of the list profile at `index` (Edit).
#[expect(
    clippy::large_enum_variant,
    reason = "one draft exists at a time, so the Clone payload's size costs nothing"
)]
#[derive(Debug, Clone, PartialEq)]
pub enum ProfileDraftMode {
    /// The Add button: empty fields, appended on first valid commit.
    Add,
    /// A row's Clone button: seeded from `source`.
    Clone { source: Profile },
    /// A row selection: seeded from the profile at `index`.
    Edit { index: usize },
}

/// The form's one-at-a-time draft: the six raw fields (name,
/// command, cwd, scheme, font size, scrollback — the last two as
/// text, empty = inherit), the env rows, plus the per-field error
/// state of the last rejected commit. Not a [`SettingsBuffer`]
/// extension — the page owns its lifecycle (see
/// [`ProfileDraftTransition`]), and [`TextField`]'s arms stay pinned
/// to the Settings page's keys.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileDraft {
    /// What a commit writes this draft as.
    pub mode: ProfileDraftMode,
    /// The name input's buffered text.
    pub name: String,
    /// The command input's buffered text.
    pub command: String,
    /// The cwd input's buffered raw path text.
    pub cwd: String,
    /// The scheme dropdown's buffered pick: `None` = follow the
    /// global scheme. The pick buffers in every mode — the recolor
    /// lands on Save with the rest of the draft (a profile's running
    /// tabs take it when the written config echoes).
    pub scheme: Option<String>,
    /// The font-size input's buffered text: empty = inherit the
    /// global size; any other text must parse into the global band
    /// at Save.
    pub font_size: String,
    /// The scrollback input's buffered text: empty = inherit the
    /// global capacity; any other text must parse at Save.
    pub scrollback: String,
    /// The font-family dropdown's buffered pick: `None` = follow the
    /// global family. Only a picker row sets it (a family name,
    /// stored verbatim like the global pick); it rides Save with the
    /// rest of the draft.
    pub font_name: Option<String>,
    /// The opacity override's buffered value: `None` = follow the
    /// global opacity, `Some` the toggle on with the slider's figure.
    /// A profile's stored figure seeds into it verbatim, so one
    /// outside the global band is Save's to reject, never the
    /// seed's to rewrite.
    pub opacity: Option<u8>,
    /// The "Input and suggestions" picks (per-profile settings,
    /// profile-pane-options): one buffered pane-option override each,
    /// `None` = follow the global, riding Save with the rest of the
    /// draft in every mode. A profile's stored values seed them
    /// verbatim. The dropdowns write the mode and the twelve
    /// booleans; the delay is raw text, like the font size.
    pub input_mode: Option<InputMode>,
    pub input_ghost: Option<bool>,
    pub input_menu: Option<bool>,
    pub input_auto_popup: Option<bool>,
    pub input_descriptions: Option<bool>,
    pub input_badges: Option<bool>,
    pub input_icons: Option<bool>,
    pub input_argument_hint: Option<bool>,
    pub input_compact_rows: Option<bool>,
    pub autosuggestions_paths_enabled: Option<bool>,
    pub autosuggestions_commands_enabled: Option<bool>,
    pub autosuggestions_history_context: Option<bool>,
    /// The autosuggestion-delay input's buffered text: empty =
    /// inherit the global delay; any other text must parse into a
    /// `u16` at Save.
    pub autosuggestions_delay_ms: String,
    pub images_enabled: Option<bool>,
    /// The behavior picks (per-profile settings, profile-behavior): the
    /// profile's `shell_integration`, `bell_notification_enabled`, and
    /// `close_confirmation_enabled` overrides, each `None` = follow the
    /// global, buffered and seeded like the pane-option picks.
    pub shell_integration: Option<bool>,
    pub bell_notification_enabled: Option<bool>,
    pub close_confirmation_enabled: Option<bool>,
    /// The plugin pick list's buffered value: `None` runs every
    /// plugin. The checkboxes buffer into it through
    /// [`plugin_pick_toggle`], and the whole list rides Save like the
    /// env rows, sorted and deduplicated.
    pub plugins: Option<Vec<String>>,
    /// The env rows' buffered text ([`env_rows_from_map`] seeds them
    /// from the profile). The whole row list rides Save
    /// ([`env_map_from_rows`]); add/remove are buffered list edits,
    /// not writes — the form has no gesture but Save that writes.
    pub env_rows: Vec<ProfileEnvRow>,
    /// Every offending field from the last rejected Save — one pair
    /// per input, all rendered at once, each under its own field.
    pub errors: Vec<(ProfileField, ProfileFieldError)>,
}

impl ProfileDraft {
    /// The Add button's empty draft.
    pub fn add() -> Self {
        Self {
            mode: ProfileDraftMode::Add,
            name: String::new(),
            command: String::new(),
            cwd: String::new(),
            scheme: None,
            font_size: String::new(),
            scrollback: String::new(),
            font_name: None,
            opacity: None,
            input_mode: None,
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
            autosuggestions_delay_ms: String::new(),
            images_enabled: None,
            shell_integration: None,
            bell_notification_enabled: None,
            close_confirmation_enabled: None,
            plugins: None,
            env_rows: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// A row's Clone draft: the source's fields with the name
    /// re-seeded unique by [`clone_name`]. Seeding writes nothing.
    pub fn clone_of(source: &Profile, profiles: &[Profile]) -> Self {
        Self {
            mode: ProfileDraftMode::Clone {
                source: source.clone(),
            },
            name: clone_name(profiles, source),
            command: source.command.clone(),
            cwd: cwd_text(source),
            scheme: source.color_scheme.clone(),
            font_size: override_text(source.font_size),
            scrollback: override_text(source.scrollback_lines),
            font_name: source.font_name.clone(),
            opacity: source.opacity,
            // The pane-option and behavior picks seed from the source's
            // own values (the delay as its text), so a Clone carries
            // them and never drops a hand-set value.
            input_mode: source.input_mode,
            input_ghost: source.input_ghost,
            input_menu: source.input_menu,
            input_auto_popup: source.input_auto_popup,
            input_descriptions: source.input_descriptions,
            input_badges: source.input_badges,
            input_icons: source.input_icons,
            input_argument_hint: source.input_argument_hint,
            input_compact_rows: source.input_compact_rows,
            autosuggestions_paths_enabled: source.autosuggestions_paths_enabled,
            autosuggestions_commands_enabled: source.autosuggestions_commands_enabled,
            autosuggestions_history_context: source.autosuggestions_history_context,
            autosuggestions_delay_ms: override_text(source.autosuggestions_delay_ms),
            images_enabled: source.images_enabled,
            shell_integration: source.shell_integration,
            bell_notification_enabled: source.bell_notification_enabled,
            close_confirmation_enabled: source.close_confirmation_enabled,
            plugins: source.plugins.clone(),
            env_rows: env_rows_from_map(source.env.as_ref()),
            errors: Vec::new(),
        }
    }

    /// A row selection's Edit draft, seeded from the profile at
    /// `index`.
    pub fn edit(index: usize, profile: &Profile) -> Self {
        Self {
            mode: ProfileDraftMode::Edit { index },
            name: profile.name.clone(),
            command: profile.command.clone(),
            cwd: cwd_text(profile),
            scheme: profile.color_scheme.clone(),
            font_size: override_text(profile.font_size),
            scrollback: override_text(profile.scrollback_lines),
            font_name: profile.font_name.clone(),
            opacity: profile.opacity,
            input_mode: profile.input_mode,
            input_ghost: profile.input_ghost,
            input_menu: profile.input_menu,
            input_auto_popup: profile.input_auto_popup,
            input_descriptions: profile.input_descriptions,
            input_badges: profile.input_badges,
            input_icons: profile.input_icons,
            input_argument_hint: profile.input_argument_hint,
            input_compact_rows: profile.input_compact_rows,
            autosuggestions_paths_enabled: profile.autosuggestions_paths_enabled,
            autosuggestions_commands_enabled: profile.autosuggestions_commands_enabled,
            autosuggestions_history_context: profile.autosuggestions_history_context,
            autosuggestions_delay_ms: override_text(profile.autosuggestions_delay_ms),
            images_enabled: profile.images_enabled,
            shell_integration: profile.shell_integration,
            bell_notification_enabled: profile.bell_notification_enabled,
            close_confirmation_enabled: profile.close_confirmation_enabled,
            plugins: profile.plugins.clone(),
            env_rows: env_rows_from_map(profile.env.as_ref()),
            errors: Vec::new(),
        }
    }

    /// Buffer a field's text (a keystroke): display-only, and that
    /// field's stale error clears — it described text that no longer
    /// exists. The other fields' errors stay: they describe text
    /// that still does.
    pub fn set_field_text(&mut self, field: ProfileField, text: String) {
        self.errors.retain(|(at, _)| *at != field);
        match field {
            ProfileField::Name => self.name = text,
            ProfileField::Command => self.command = text,
            ProfileField::Cwd => self.cwd = text,
            // No text input buffers the scheme or the family: a pick
            // lands through the pick's own handler, which clears a
            // stale scheme error when it re-picks. The plugin list
            // and the family have no error to clear at all. The
            // opacity lands through [`Self::set_opacity_override`],
            // and every pane-option and behavior dropdown writes its
            // draft field directly: none of them has an error to clear.
            ProfileField::Scheme
            | ProfileField::Plugins
            | ProfileField::FontName
            | ProfileField::Opacity
            | ProfileField::InputMode
            | ProfileField::InputGhost
            | ProfileField::InputMenu
            | ProfileField::InputAutoPopup
            | ProfileField::InputDescriptions
            | ProfileField::InputBadges
            | ProfileField::InputIcons
            | ProfileField::InputArgumentHint
            | ProfileField::InputCompactRows
            | ProfileField::AutosuggestionsPathsEnabled
            | ProfileField::AutosuggestionsCommandsEnabled
            | ProfileField::AutosuggestionsHistoryContext
            | ProfileField::ImagesEnabled
            | ProfileField::ShellIntegration
            | ProfileField::BellNotificationEnabled
            | ProfileField::CloseConfirmationEnabled => {}
            ProfileField::FontSize => self.font_size = text,
            ProfileField::Scrollback => self.scrollback = text,
            ProfileField::AutosuggestionsDelay => self.autosuggestions_delay_ms = text,
            ProfileField::EnvKey(index) => {
                if let Some(row) = self.env_rows.get_mut(index) {
                    row.key = text;
                }
            }
            ProfileField::EnvValue(index) => {
                if let Some(row) = self.env_rows.get_mut(index) {
                    row.value = text;
                }
            }
        }
    }

    /// The opacity control's pick (the follow-global toggle with the
    /// slider beside it): off writes `None`, on writes the slider's
    /// figure. The keystroke rule's contract holds here too: the
    /// value buffers, and the field's stale error retires with the
    /// pick that replaced its value.
    pub fn set_opacity_override(&mut self, on: bool, value: u8) {
        self.errors.retain(|(at, _)| *at != ProfileField::Opacity);
        self.opacity = on.then_some(value);
    }

    /// The draft's boolean pick for `field` (a pane option or a
    /// behavior key): `None` when the field is unset, and for a field
    /// outside the boolean group alike. The one place a
    /// [`ProfileField`] meets the draft field it buffers — the form's
    /// dropdowns open on this, and [`Self::set_boolean_pick`] writes
    /// through the same mapping.
    pub fn boolean_pick(&self, field: ProfileField) -> Option<bool> {
        match field {
            ProfileField::InputGhost => self.input_ghost,
            ProfileField::InputMenu => self.input_menu,
            ProfileField::InputAutoPopup => self.input_auto_popup,
            ProfileField::InputDescriptions => self.input_descriptions,
            ProfileField::InputBadges => self.input_badges,
            ProfileField::InputIcons => self.input_icons,
            ProfileField::InputArgumentHint => self.input_argument_hint,
            ProfileField::InputCompactRows => self.input_compact_rows,
            ProfileField::AutosuggestionsPathsEnabled => self.autosuggestions_paths_enabled,
            ProfileField::AutosuggestionsCommandsEnabled => self.autosuggestions_commands_enabled,
            ProfileField::AutosuggestionsHistoryContext => self.autosuggestions_history_context,
            ProfileField::ImagesEnabled => self.images_enabled,
            ProfileField::ShellIntegration => self.shell_integration,
            ProfileField::BellNotificationEnabled => self.bell_notification_enabled,
            ProfileField::CloseConfirmationEnabled => self.close_confirmation_enabled,
            _ => None,
        }
    }

    /// Write a boolean pick (a pane option or a behavior key) into its
    /// draft field, under the keystroke rule's contract (the value
    /// buffers; none of these fields has an error to retire). `false`
    /// for a field outside the boolean group: nothing moved.
    pub fn set_boolean_pick(&mut self, field: ProfileField, pick: Option<bool>) -> bool {
        match field {
            ProfileField::InputGhost => self.input_ghost = pick,
            ProfileField::InputMenu => self.input_menu = pick,
            ProfileField::InputAutoPopup => self.input_auto_popup = pick,
            ProfileField::InputDescriptions => self.input_descriptions = pick,
            ProfileField::InputBadges => self.input_badges = pick,
            ProfileField::InputIcons => self.input_icons = pick,
            ProfileField::InputArgumentHint => self.input_argument_hint = pick,
            ProfileField::InputCompactRows => self.input_compact_rows = pick,
            ProfileField::AutosuggestionsPathsEnabled => self.autosuggestions_paths_enabled = pick,
            ProfileField::AutosuggestionsCommandsEnabled => {
                self.autosuggestions_commands_enabled = pick;
            }
            ProfileField::AutosuggestionsHistoryContext => {
                self.autosuggestions_history_context = pick;
            }
            ProfileField::ImagesEnabled => self.images_enabled = pick,
            ProfileField::ShellIntegration => self.shell_integration = pick,
            ProfileField::BellNotificationEnabled => self.bell_notification_enabled = pick,
            ProfileField::CloseConfirmationEnabled => self.close_confirmation_enabled = pick,
            _ => return false,
        }
        true
    }

    /// Remove one env row, a stale index removing nothing: the form's
    /// "-" button captures a render-time index, and a double-fire
    /// before the re-render can hand over an index past the end —
    /// answered with `get_mut`'s own silence, never a panic (ra-3).
    pub fn remove_env_row(&mut self, index: usize) -> bool {
        if index < self.env_rows.len() {
            self.env_rows.remove(index);
            true
        } else {
            false
        }
    }
}

/// The override input's text for a profile's set override: the
/// number verbatim, empty for `None` (inherit) — the seeding half of
/// empty-means-inherit, so an untouched Edit draft round-trips.
fn override_text<T: std::fmt::Display>(override_value: Option<T>) -> String {
    override_value.map_or_else(String::new, |value| value.to_string())
}

/// The cwd input's text for a profile's cwd: the path verbatim, empty
/// for `None`.
fn cwd_text(profile: &Profile) -> String {
    profile
        .cwd
        .as_ref()
        .map_or_else(String::new, |path| path.display().to_string())
}

// --- the transactional save: one write per Save, whole-draft
// validation (profile-form-commit) ---

/// What a Save of the whole draft produced: the write to land, the
/// rejections to show, the empty transaction, or the stale-edit
/// drop — the per-field commits' plan vocabulary, evaluated over
/// the whole draft at once.
#[derive(Debug, Clone, PartialEq)]
pub enum ProfileSavePlan {
    /// A valid save: one whole-list write, plus the paired
    /// `default_profile` write when the save renamed the
    /// default-named profile ([`default_after_rename`] — `None`
    /// means no paired write).
    Write {
        /// The new `profiles` list.
        profiles: Vec<Profile>,
        /// The rename cascade's new default, if the save hit it.
        default_after_rename: Option<String>,
    },
    /// An invalid save: every offending field and why, one pair per
    /// input. Nothing is written; the draft keeps its text and every
    /// error renders under its own field simultaneously.
    Invalid {
        /// Each offending field with its rejection reason.
        errors: Vec<(ProfileField, ProfileFieldError)>,
    },
    /// An Edit draft whose fields all compare equal against the
    /// committed profile: the transaction is empty — no write, the
    /// draft simply closes (the `echo_retitles_tabs` anti-churn
    /// idiom).
    Unchanged,
    /// The edited profile is gone (the list changed under the open
    /// draft): nothing to save — the draft is stale and drops.
    StaleEdit,
}

/// Plan the Save a whole draft produces — the pure heart of the
/// transactional form.
///
/// Every rule the form knows evaluates at once — the name (blank,
/// then unique), the command line ([`command_line_parts`]), the
/// scheme name (registry), the font size (the global band), the
/// scrollback text ([`parse_scrollback`]), and every env row
/// ([`env_row_errors`]) — so a rejection names every
/// offending field, not the first. A valid Edit replaces its profile
/// with the whole draft and cascades `default_profile` iff the
/// rename hit the default-named profile; a valid Add/Clone appends
/// (the clone seed already derives its unique name). An Edit that
/// compares equal against the committed profile plans no write at
/// all.
pub fn plan_profile_save(
    draft: &ProfileDraft,
    profiles: &[Profile],
    default: Option<&str>,
    user_schemes: &[UserScheme],
) -> ProfileSavePlan {
    match &draft.mode {
        ProfileDraftMode::Edit { index } => {
            let Some(base) = profiles.get(*index) else {
                return ProfileSavePlan::StaleEdit;
            };
            let errors = whole_draft_errors(profiles, draft, Some(*index), user_schemes);
            if !errors.is_empty() {
                return ProfileSavePlan::Invalid { errors };
            }
            let mut edited = base.clone();
            edited.name = draft.name.trim().to_string();
            edited.command = draft.command.trim().to_string();
            edited.cwd = parse_cwd(&draft.cwd);
            edited.color_scheme.clone_from(&draft.scheme);
            edited.font_size = parse_override_whole_number(&draft.font_size);
            edited.scrollback_lines = parse_scrollback(&draft.scrollback);
            edited.font_name.clone_from(&draft.font_name);
            edited.opacity = draft.opacity;
            // The pane-option and behavior picks are the draft's own,
            // like the family and the opacity.
            edited.input_mode = draft.input_mode;
            edited.input_ghost = draft.input_ghost;
            edited.input_menu = draft.input_menu;
            edited.input_auto_popup = draft.input_auto_popup;
            edited.input_descriptions = draft.input_descriptions;
            edited.input_badges = draft.input_badges;
            edited.input_icons = draft.input_icons;
            edited.input_argument_hint = draft.input_argument_hint;
            edited.input_compact_rows = draft.input_compact_rows;
            edited.autosuggestions_paths_enabled = draft.autosuggestions_paths_enabled;
            edited.autosuggestions_commands_enabled = draft.autosuggestions_commands_enabled;
            edited.autosuggestions_history_context = draft.autosuggestions_history_context;
            edited.autosuggestions_delay_ms =
                parse_override_whole_number(&draft.autosuggestions_delay_ms);
            edited.images_enabled = draft.images_enabled;
            edited.shell_integration = draft.shell_integration;
            edited.bell_notification_enabled = draft.bell_notification_enabled;
            edited.close_confirmation_enabled = draft.close_confirmation_enabled;
            edited.env = env_map_from_rows(&draft.env_rows);
            edited.plugins = draft
                .plugins
                .as_deref()
                .map(|ids| sorted_deduplicated(ids.to_vec()));
            if edited == *base {
                return ProfileSavePlan::Unchanged;
            }
            // The cascade: only a real rename of the default-named
            // profile re-points the key (a same-name save is not a
            // rename), and only when the key's value actually
            // changes — an unchanged default writes nothing extra.
            let default_after_rename = if edited.name == base.name {
                None
            } else {
                match default_after_rename(default, &base.name, &edited.name) {
                    Some(new_default) if Some(new_default.as_str()) != default => Some(new_default),
                    _ => None,
                }
            };
            ProfileSavePlan::Write {
                profiles: apply_edit(profiles, *index, edited),
                default_after_rename,
            }
        }
        ProfileDraftMode::Add | ProfileDraftMode::Clone { .. } => {
            let errors = whole_draft_errors(profiles, draft, None, user_schemes);
            if !errors.is_empty() {
                return ProfileSavePlan::Invalid { errors };
            }
            let added = Profile {
                name: draft.name.trim().to_string(),
                command: draft.command.trim().to_string(),
                cwd: parse_cwd(&draft.cwd),
                color_scheme: draft.scheme.clone(),
                env: env_map_from_rows(&draft.env_rows),
                // The override text is the draft's own in every mode:
                // seeding copied the source's values into a Clone,
                // so the round-trip preserves them without a
                // mode-special case here.
                font_size: parse_override_whole_number(&draft.font_size),
                scrollback_lines: parse_scrollback(&draft.scrollback),
                // The family and the opacity are the draft's own in
                // every mode, like the override text: seeding copied
                // the source's values into a Clone.
                font_name: draft.font_name.clone(),
                opacity: draft.opacity,
                // The pane-option and behavior picks are the draft's own
                // in every mode, like the family and the opacity:
                // seeding copied the source's values into a Clone, so a
                // Clone carries them, an Add carries none, and the form
                // never drops a hand-set value. Edit's `base.clone()`
                // keeps the profile's own picks the same way.
                input_mode: draft.input_mode,
                input_ghost: draft.input_ghost,
                input_menu: draft.input_menu,
                input_auto_popup: draft.input_auto_popup,
                input_descriptions: draft.input_descriptions,
                input_badges: draft.input_badges,
                input_icons: draft.input_icons,
                input_argument_hint: draft.input_argument_hint,
                input_compact_rows: draft.input_compact_rows,
                autosuggestions_paths_enabled: draft.autosuggestions_paths_enabled,
                autosuggestions_commands_enabled: draft.autosuggestions_commands_enabled,
                autosuggestions_history_context: draft.autosuggestions_history_context,
                autosuggestions_delay_ms: parse_override_whole_number(
                    &draft.autosuggestions_delay_ms,
                ),
                images_enabled: draft.images_enabled,
                // The plugin list is the draft's own in every mode,
                // like the override text: seeding copied the source's
                // list into a Clone.
                plugins: draft
                    .plugins
                    .as_deref()
                    .map(|ids| sorted_deduplicated(ids.to_vec())),
                shell_integration: draft.shell_integration,
                bell_notification_enabled: draft.bell_notification_enabled,
                close_confirmation_enabled: draft.close_confirmation_enabled,
            };
            ProfileSavePlan::Write {
                profiles: add_profile(profiles, added),
                default_after_rename: None,
            }
        }
    }
}

/// The profile a declared name addresses: the one whose name equals
/// it once the form's own trim applies — [`plan_profile_save`]
/// commits `draft.name.trim()`, so this compares the committed name.
/// Matching stays exact and case-sensitive: `"SSH"` is not `"ssh"`.
pub fn profile_named(profiles: &[Profile], name: &str) -> Option<usize> {
    let name = name.trim();
    profiles.iter().position(|profile| profile.name == name)
}

/// Plan adding or updating one declared profile (profile-contrib
/// PR2): the declaration becomes a profile-form draft and crosses
/// [`plan_profile_save`], so every rule the form knows applies and
/// none is repeated here. A profile already carrying the name turns
/// the draft into that row's edit — an in-place replacement, or no
/// write when the two already agree; otherwise it is a fresh Add.
pub fn plan_profile_offer(
    offer: &DeclaredProfile,
    profiles: &[Profile],
    default: Option<&str>,
    user_schemes: &[UserScheme],
) -> ProfileSavePlan {
    let declared = &offer.profile;
    // The written profile a declaration naming it updates in place.
    let written = profile_named(profiles, &declared.name).and_then(|index| profiles.get(index));
    let draft = ProfileDraft {
        mode: ProfileDraftMode::Add,
        name: declared.name.clone(),
        command: declared.command.clone(),
        cwd: cwd_text(declared),
        scheme: declared.color_scheme.clone(),
        font_size: override_text(declared.font_size),
        scrollback: override_text(declared.scrollback_lines),
        // A declaration has no `plugins`, `font_name`, `opacity`,
        // pane-option, or behavior field: an Add carries nothing to
        // carry, and an in-place edit keeps what the user wrote, since
        // the form never drops a hand-set value.
        input_mode: written.and_then(|profile| profile.input_mode),
        input_ghost: written.and_then(|profile| profile.input_ghost),
        input_menu: written.and_then(|profile| profile.input_menu),
        input_auto_popup: written.and_then(|profile| profile.input_auto_popup),
        input_descriptions: written.and_then(|profile| profile.input_descriptions),
        input_badges: written.and_then(|profile| profile.input_badges),
        input_icons: written.and_then(|profile| profile.input_icons),
        input_argument_hint: written.and_then(|profile| profile.input_argument_hint),
        input_compact_rows: written.and_then(|profile| profile.input_compact_rows),
        autosuggestions_paths_enabled: written
            .and_then(|profile| profile.autosuggestions_paths_enabled),
        autosuggestions_commands_enabled: written
            .and_then(|profile| profile.autosuggestions_commands_enabled),
        autosuggestions_history_context: written
            .and_then(|profile| profile.autosuggestions_history_context),
        autosuggestions_delay_ms: override_text(
            written.and_then(|profile| profile.autosuggestions_delay_ms),
        ),
        images_enabled: written.and_then(|profile| profile.images_enabled),
        shell_integration: written.and_then(|profile| profile.shell_integration),
        bell_notification_enabled: written.and_then(|profile| profile.bell_notification_enabled),
        close_confirmation_enabled: written.and_then(|profile| profile.close_confirmation_enabled),
        plugins: written.and_then(|profile| profile.plugins.clone()),
        font_name: written.and_then(|profile| profile.font_name.clone()),
        opacity: written.and_then(|profile| profile.opacity),
        env_rows: env_rows_from_map(declared.env.as_ref()),
        errors: Vec::new(),
    };
    let draft = match profile_named(profiles, &declared.name) {
        Some(index) => ProfileDraft {
            mode: ProfileDraftMode::Edit { index },
            ..draft
        },
        None => draft,
    };
    plan_profile_save(&draft, profiles, default, user_schemes)
}

/// The whole-draft gate: every form rule evaluated at once — the
/// name (blank, then unique), the command line, the scheme name
/// (the merged registry — a user scheme is a valid pick,
/// theme-files F3), the font size (the global band), the scrollback
/// text, the autosuggestion delay (a whole `u16`), the opacity (the
/// global control's band), and every env row — so one Save rejects
/// with every offending field, in form order.
fn whole_draft_errors(
    profiles: &[Profile],
    draft: &ProfileDraft,
    editing: Option<usize>,
    user_schemes: &[UserScheme],
) -> Vec<(ProfileField, ProfileFieldError)> {
    let mut errors = Vec::new();
    let name = draft.name.trim();
    if name.is_empty() {
        errors.push((ProfileField::Name, ProfileFieldError::BlankName));
    } else if !name_unique(profiles, editing, name) {
        errors.push((ProfileField::Name, ProfileFieldError::DuplicateName));
    }
    if command_line_parts(draft.command.trim()).is_none() {
        errors.push((ProfileField::Command, ProfileFieldError::BlankCommand));
    }
    if draft
        .scheme
        .as_deref()
        .is_some_and(|name| scheme_index(name, user_schemes).is_none())
    {
        errors.push((ProfileField::Scheme, ProfileFieldError::UnknownScheme));
    }
    let font = draft.font_size.trim();
    if !font.is_empty()
        && !font
            .parse::<u16>()
            .is_ok_and(|size| (FONT_SIZE_MIN..=FONT_SIZE_MAX).contains(&size))
    {
        errors.push((ProfileField::FontSize, ProfileFieldError::FontOutOfRange));
    }
    if !draft.scrollback.trim().is_empty() && parse_scrollback(&draft.scrollback).is_none() {
        errors.push((
            ProfileField::Scrollback,
            ProfileFieldError::UnparsableScrollback,
        ));
    }
    // Any `u16` is the delay's, the global key's own band, so the
    // parse is the only rule — the font size's shape without a band.
    if !draft.autosuggestions_delay_ms.trim().is_empty()
        && parse_override_whole_number(&draft.autosuggestions_delay_ms).is_none()
    {
        errors.push((
            ProfileField::AutosuggestionsDelay,
            ProfileFieldError::UnparsableDelay,
        ));
    }
    // The band is the global control's own: whatever its clamp would
    // change is outside it.
    if draft
        .opacity
        .is_some_and(|opacity| clamp_opacity(opacity) != opacity)
    {
        errors.push((ProfileField::Opacity, ProfileFieldError::OpacityOutOfRange));
    }
    errors.extend(env_row_errors(&draft.env_rows));
    errors
}

/// The selection after a Save lands: an Edit keeps the row it
/// rewrote; an Add/Clone selects the row the append created —
/// `profiles_len` is the pre-append length (the Save's own write
/// owns the +1). A `Write` plan guarantees the index is live.
pub const fn selection_after_save(mode: &ProfileDraftMode, profiles_len: usize) -> usize {
    match mode {
        ProfileDraftMode::Edit { index } => *index,
        ProfileDraftMode::Add | ProfileDraftMode::Clone { .. } => profiles_len,
    }
}

/// A Profiles-page draft lifecycle transition — the page-local half
/// of the close-clears/hide-preserves rule: focus-loss hides preserve
/// the open draft (and its buffered text) for the next show; the
/// window's explicit close and leaving the page both clear it, so a
/// reopened page starts from config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileDraftTransition {
    /// The surface hid with the drawer open: keep everything.
    Hide,
    /// An explicit drawer close, or leaving the page: drop the draft.
    Clear,
}

/// Apply a draft lifecycle transition to the page's optional draft.
pub fn apply_profile_draft_transition(
    draft: &mut Option<ProfileDraft>,
    transition: ProfileDraftTransition,
) {
    if matches!(transition, ProfileDraftTransition::Clear) {
        *draft = None;
    }
}

// --- row actions: delete + auto-clear, reorder ---

/// One press of a row's delete cluster — the armed-delete state
/// machine's whole vocabulary. `Arm` is the row's Delete press (the
/// row then renders its inline Confirm/Keep pair); `Confirm` deletes
/// through [`plan_profile_delete`] (default auto-clear intact);
/// `Keep` disarms without deleting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileDeletePress {
    /// The row's Delete press: arm this row's inline pair.
    Arm(usize),
    /// The armed row's Confirm press: delete it.
    Confirm(usize),
    /// The armed row's Keep press: disarm, delete nothing.
    Keep,
}

/// The armed row after `press` — the armed-delete state machine's
/// one pure transition: arming a row arms exactly that row (the
/// pair renders inline on one row, so arming another row disarms the
/// first), and both ends of the pair clear the arm (Confirm's delete
/// lands through [`plan_profile_delete`] in the same interaction).
pub const fn armed_profile_delete_row(press: ProfileDeletePress) -> Option<usize> {
    match press {
        ProfileDeletePress::Arm(index) => Some(index),
        ProfileDeletePress::Confirm(_) | ProfileDeletePress::Keep => None,
    }
}

/// The plan a delete produces: the list without the profile at
/// `index`, plus the paired `default_profile` write when the deleted
/// profile was the one the key named — the owner's auto-clear ruling
/// (a write must never dangle; the picker can never show a stale
/// name). A stale out-of-bounds index plans nothing. This is the
/// armed row's Confirm step — the delete lands immediately from
/// Confirm, never a dialog.
pub fn plan_profile_delete(
    profiles: &[Profile],
    index: usize,
    default: Option<&str>,
) -> Option<(Vec<Profile>, Option<ProfileWrite>)> {
    let removed = profiles.get(index)?;
    let paired = (default == Some(removed.name.as_str()))
        .then(|| ProfileWrite::DefaultProfile(default_after_delete(default, &removed.name)));
    Some((remove_profile(profiles, index), paired))
}

/// The plan a reorder press produces: the list with the profile moved
/// one slot in `direction`. Boundary presses (the disabled
/// direction) plan nothing — no same-value write.
pub fn plan_profile_reorder(
    profiles: &[Profile],
    index: usize,
    direction: ReorderDirection,
) -> Option<Vec<Profile>> {
    let moved = move_profile(profiles, index, direction);
    (moved != profiles).then_some(moved)
}

/// Whether a row's affordance for `direction` does anything: an
/// interior neighbor exists to swap with. Boundary rows render the
/// out-of-bounds direction disabled.
pub const fn can_move(profiles_len: usize, index: usize, direction: ReorderDirection) -> bool {
    match direction {
        ReorderDirection::Up => index > 0,
        ReorderDirection::Down => index + 1 < profiles_len,
    }
}

/// The selection after deleting `index`: the deleted row's selection
/// drops (its draft with it), a later selection shifts down to keep
/// naming the same profile, anything else is untouched.
pub const fn selection_after_delete(selection: Option<usize>, index: usize) -> Option<usize> {
    match selection {
        Some(selected) if selected == index => None,
        Some(selected) if selected > index => Some(selected - 1),
        other => other,
    }
}

/// The edit-draft mode after deleting `index`: an edit of the deleted
/// row drops the whole draft; a later edit shifts; non-edit drafts
/// and no-draft pass through untouched.
pub fn draft_after_delete(draft: Option<ProfileDraft>, index: usize) -> Option<ProfileDraft> {
    let mut draft = draft?;
    if let ProfileDraftMode::Edit {
        index: edited_index,
    } = draft.mode
    {
        draft.mode = match edited_index.cmp(&index) {
            std::cmp::Ordering::Equal => return None,
            std::cmp::Ordering::Greater => ProfileDraftMode::Edit {
                index: edited_index - 1,
            },
            std::cmp::Ordering::Less => ProfileDraftMode::Edit {
                index: edited_index,
            },
        };
    }
    Some(draft)
}

/// The selection after a reorder press on `index`: the swap trades
/// the two involved slots' selections (the selection follows the
/// moved profile); every other selection is untouched.
pub const fn selection_after_move(
    selection: Option<usize>,
    index: usize,
    direction: ReorderDirection,
) -> Option<usize> {
    let neighbor = match direction {
        ReorderDirection::Up => index.saturating_sub(1),
        ReorderDirection::Down => index + 1,
    };
    match selection {
        Some(selected) if selected == index => Some(neighbor),
        Some(selected) if selected == neighbor => Some(index),
        other => other,
    }
}

// --- the profile persist path: the module's write contract ---

/// A planned profile-key write — the list-shaped analog of
/// [`PlannedWrite`], the profiles section's writer. The section
/// holds two keys in one file, so the `profiles` Vec is the unit of
/// a list write (every mutation — add, edit, delete, reorder, clone
/// — lands as one whole-list write) and the default picker writes
/// `default_profile` alone; the rename cascade and the delete
/// auto-clear are the only two-key interactions, each a pair of
/// writes through this one path.
#[derive(Debug, Clone, PartialEq)]
pub enum ProfileWrite {
    /// The whole `profiles` key.
    Profiles(Vec<Profile>),
    /// The `default_profile` key (`None` clears it to plain shell).
    DefaultProfile(Option<String>),
}

impl ProfileWrite {
    /// Persist through the config store — [`PlannedWrite::persist`]'s
    /// discipline verbatim: re-read the profiles section, set this
    /// write's key, save the section atomically; a missing or
    /// unreadable file falls back to `live`'s profiles section, never
    /// the defaults. The failure is the caller's to log.
    ///
    /// # Errors
    ///
    /// Returns the store's [`io::Error`] when the section save
    /// fails; the file on disk is left intact.
    pub fn persist(&self, dir: &Path, live: &DropTermConfig) -> Result<(), io::Error> {
        let path = dir.join(store::PROFILES_FILE);
        let mut section: ProfilesSection =
            store::load(&path).unwrap_or_else(|| live.profiles_section());
        match self {
            ProfileWrite::Profiles(profiles) => section.profiles.clone_from(profiles),
            ProfileWrite::DefaultProfile(default) => section.default_profile.clone_from(default),
        }
        store::save_atomic(&path, &section)
    }
}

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
