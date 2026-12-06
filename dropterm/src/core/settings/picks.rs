// SPDX-License-Identifier: GPL-3.0-only

//! The pickers: the dropdown rows a profile field and a global control choose from.

use super::{
    ConfigKey, DropTermConfig, InputMode, Path, PathBuf, PlannedWrite, Profile, ProfileField,
    ProfileWrite, SchemePreview, UserScheme, merged_scheme_names, merged_scheme_previews,
    scheme_index,
};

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
/// invented value (the [`super::writes::dropdown_write`] rule).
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
/// invented value (the [`super::writes::dropdown_write`] rule).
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
pub(super) fn with_wsl_rows(options: Vec<String>, names: &[String]) -> Vec<String> {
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
pub(super) fn windows_shell_options_from(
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
/// rejects — the [`super::writes::dropdown_write`] rule, [`shell_pick_write`]'s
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
