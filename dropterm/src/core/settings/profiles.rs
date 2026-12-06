// SPDX-License-Identifier: GPL-3.0-only

//! The profile list and the profile form's draft, save, offer, delete and reorder plans.

use super::{
    BTreeMap, DeclaredProfile, DropTermConfig, FONT_SIZE_MAX, FONT_SIZE_MIN, InputMode, Path,
    PathBuf, Profile, ProfilesSection, UserScheme, clamp_opacity, command_line_parts, io,
    parse_scrollback, scheme_index, store,
};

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
/// state of the last rejected commit. Not a [`super::writes::SettingsBuffer`]
/// extension — the page owns its lifecycle (see
/// [`ProfileDraftTransition`]), and [`super::writes::TextField`]'s arms stay pinned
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
/// [`super::writes::PlannedWrite`], the profiles section's writer. The section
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
    /// Persist through the config store — [`super::writes::PlannedWrite::persist`]'s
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
