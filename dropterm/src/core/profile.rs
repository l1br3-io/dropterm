// SPDX-License-Identifier: GPL-3.0-only

//! The profile model: a named preset of spawn parameters and the pure
//! resolution seams every profile consumer (the launch paths, the
//! new-tab dropdown, the settings page) reads. Inert by design — no
//! spawn side effects, no UI, no app wiring; behavior changes begin
//! in `profile-launch`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Splits a command line into its program and arguments on
/// whitespace. `None` when nothing non-blank precedes — a command
/// must have a program to be spawnable. The one command-line
/// authority everywhere (profiles, the spawn paths, the settings
/// page): whitespace-split, quoting unsupported. (Moved from the tabs
/// model by the shared-core spec: profiles validate through it and it
/// holds no tab state.)
pub fn command_line_parts(line: &str) -> Option<(String, Vec<String>)> {
    let mut parts = line.split_whitespace();
    let program = parts.next()?.to_string();
    Some((program, parts.map(str::to_string).collect()))
}

/// A named preset of spawn parameters: what a tab runs and where.
///
/// The name is the id (exact, case-sensitive; duplicates in a
/// hand-edited config resolve first-match — see [`find`]). Uniqueness
/// is enforced by the settings UI at write time, not here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Display name; also the lookup id.
    pub name: String,
    /// Command line to run, e.g. `ssh web-prod`. Must survive
    /// [`command_line_parts`] (non-blank, has a program).
    pub command: String,
    /// Working directory for the spawned program. `None` = default
    /// cwd. Not existence-checked: a profile may be written before
    /// its directory exists; spawn-time fallback is `profile-launch`'s.
    pub cwd: Option<PathBuf>,
    /// Color scheme the profile's tabs run: a merged-registry name —
    /// a built-in ([`crate::core::theme_source::scheme_names`]'s
    /// vocabulary) or a loaded user scheme's — the same vocabulary
    /// the global pickers offer, applied per tab at spawn and in the
    /// live config-apply pass. `None` (the default) follows the
    /// global scheme pick. One name, mode-independent — a profile is
    /// a deliberate environment, not a theme follower. An unknown
    /// name degrades to the global look at resolve time; the chain
    /// never errors and the store is never rewritten to strip it.
    #[serde(default)]
    pub color_scheme: Option<String>,
    /// Extra environment variables the profile's tabs carry, merged
    /// over the inherited environment at pty spawn (alacritty's
    /// `PtyOptions::env`). Spawn-time only by nature — a running
    /// process's environment never changes, so an edit affects the
    /// next spawn, never a live tab. Applied only when the spawn
    /// actually runs the preset's command line; the degraded
    /// blank-line spawn is a plain-shell tab and carries none of the
    /// profile's identity (the Profile arm of the spawn path).
    /// `None` (the default) inherits untouched.
    /// `BTreeMap`, so the RON store round-trips in stable key order.
    /// Values are verbatim — no expansion, ever; keys are validated
    /// only at the editor's write time, load tolerates anything
    /// valid UTF-8.
    #[serde(default)]
    pub env: Option<BTreeMap<String, String>>,
    /// Terminal font size in points the profile's tabs render at —
    /// applied per tab at spawn and in the live config-apply pass.
    /// `None` (the default) follows the global font size.
    #[serde(default)]
    pub font_size: Option<u16>,
    /// Font family the profile's tabs render with, stored verbatim.
    /// Load validates nothing: an unknown name is left to the font
    /// system's fallback, as the global `font_name` is, and the store
    /// is never rewritten to strip it. Baked into the pane at spawn and
    /// retuned on the config echo, so an edit lands on the profile's
    /// live tabs. `None` (the default) follows the global
    /// `font_name`, and the key is left out of the store so a profile
    /// that never sets it keeps its pre-field bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_name: Option<String>,
    /// Background opacity the profile's tabs render with. Load
    /// tolerates any `u8`: only the editor rejects a value outside
    /// the global control's band, at Save, so a hand-edited figure is
    /// the user's to keep. Baked at spawn with the same timing as
    /// [`font_name`](Self::font_name). `None` (the default) follows
    /// the global `opacity`, and the key is left out of the store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
    /// Scrollback capacity the profile's terminals start with.
    /// Terminal-creation only (the global key's own timing): a
    /// running terminal's capacity never changes, so an edit affects
    /// the next spawn or respawn, never a live tab. `None` (the
    /// default) follows the global `scrollback_lines`.
    #[serde(default)]
    pub scrollback_lines: Option<u32>,
    /// The suggestion mode the profile's tabs run (rich-input spec):
    /// `Some` pins it — `Rich`, the suggestions over the shell's
    /// line, or `Native`, the bare shell — `None` (the default)
    /// follows the
    /// global `input_mode`. Applied per tab at spawn and in the live
    /// config-apply pass (the `color_scheme` pattern).
    #[serde(default)]
    pub input_mode: Option<crate::core::config::InputMode>,
    // --- the pane-option overrides (per-profile settings,
    // profile-pane-options): thirteen keys, each named like the global
    // it overrides and resolved through [`effective`] into the pane's
    // terminal options at construction and on every live options pass
    // — so an edit lands on the config echo, the global keys' own
    // timing, never at a respawn. A set value is stored verbatim (any
    // `u16` delay, like the global key's) and never rewritten; `None`
    // (the default) follows the global, and the key is left out of
    // the store so a profile that never sets one keeps its pre-field
    // bytes ---
    /// Ghost text over the prompt row; the profile's pick over the
    /// global `input_ghost`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_ghost: Option<bool>,
    /// The completion menu over the prompt row; over the global
    /// `input_menu`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_menu: Option<bool>,
    /// The menu popping up as you type; over the global
    /// `input_auto_popup`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_auto_popup: Option<bool>,
    /// Descriptions on the menu rows; over the global
    /// `input_descriptions`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_descriptions: Option<bool>,
    /// Type badges on the menu rows; over the global `input_badges`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_badges: Option<bool>,
    /// Icons on the menu rows; over the global `input_icons`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_icons: Option<bool>,
    /// The argument hint line above the menu; over the global
    /// `input_argument_hint`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_argument_hint: Option<bool>,
    /// The menu's row density, `true` compact; over the global
    /// `input_compact_rows`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_compact_rows: Option<bool>,
    /// Path completion joining the suggestions; over the global
    /// `autosuggestions_paths_enabled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosuggestions_paths_enabled: Option<bool>,
    /// Command-name completion joining the suggestions; over the
    /// global `autosuggestions_commands_enabled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosuggestions_commands_enabled: Option<bool>,
    /// History keeping its directory context; over the global
    /// `autosuggestions_history_context`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosuggestions_history_context: Option<bool>,
    /// The suggest idle delay in milliseconds, any `u16`; over the
    /// global `autosuggestions_delay_ms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosuggestions_delay_ms: Option<u16>,
    /// Inline images in the terminal output; over the global
    /// `images_enabled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images_enabled: Option<bool>,
    /// The ids of the plugins whose per-tab output (chips and titles,
    /// terminal events, script commands, context-menu rows) reaches
    /// the profile's tabs. Ids are plugin directory names, stored
    /// verbatim: the editor writes the list sorted and deduplicated,
    /// and load tolerates any strings, so an id nothing declares only
    /// costs one quiet log line and never a store rewrite. `None`
    /// (the default) runs every plugin. No global key exists to
    /// follow, so `None` is the whole pre-field behavior, and the key
    /// is skipped on serialize to keep a profile that never sets it
    /// stored as the pre-field bytes. Resolved from the live config
    /// at every dispatch through [`plugin_scope`], never baked at
    /// spawn, so an edit holds from the next dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugins: Option<Vec<String>>,
    // --- the behavior overrides (per-profile settings,
    // profile-behavior): three keys, each named like the global it
    // overrides and resolved through its named seam at the one site
    // that reads the key for the tab at hand. A set value is stored
    // verbatim and never rewritten; `None` (the default) follows the
    // global, and the key is left out of the store so a profile that
    // never sets it keeps its pre-field bytes ---
    /// Whether the profile's shells get the integration injected,
    /// over the global `shell_integration`. Read once per spawn, at
    /// the injection decision, so an edit governs the shells spawned
    /// after it and never a running one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell_integration: Option<bool>,
    /// Whether a bell in the profile's tabs posts a notification
    /// while the terminal is hidden, over the global
    /// `bell_notification_enabled`. Read at the bell, through the
    /// tab's profile, so an edit holds from the next bell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bell_notification_enabled: Option<bool>,
    /// Whether closing one of the profile's tabs asks first, over
    /// the global `close_confirmation_enabled`. Read at each close
    /// request, through the tab's profile, so an edit holds from the
    /// next close.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_confirmation_enabled: Option<bool>,
}

impl Profile {
    /// Whether the preset is well-formed enough to offer: a non-blank
    /// name and a command line that splits into a program plus
    /// arguments — [`command_line_parts`] is the only command-line
    /// authority (whitespace-split, quoting unsupported). A missing
    /// cwd is fine; cwd existence is a spawn-time concern, not a
    /// define-time one.
    // No dead-code expect here, unlike the free-fn seams below: once
    // `DropTermConfig` carried a `Vec<Profile>` (this module's T2),
    // rustc's dead-code analysis stopped firing on this inherent
    // method in every target — a kept `#[expect]` went unfulfilled
    // and broke `-D warnings` — so the attribute was deleted per the
    // unfulfilled-expect rule. Still unconsumed until `profile-launch`.
    pub fn validate(&self) -> bool {
        !self.name.trim().is_empty() && command_line_parts(&self.command).is_some()
    }
}

/// Resolves a profile by name: exact, case-sensitive match (`"ssh"`
/// is not `"SSH"`); duplicate names in a hand-edited config resolve
/// first-match — uniqueness is a write-time concern of the settings
/// UI, tolerated here. `None` when no profile carries the name.
pub fn find<'a>(profiles: &'a [Profile], name: &str) -> Option<&'a Profile> {
    profiles.iter().find(|profile| profile.name == name)
}

/// Resolves the configured default profile, if one is set and still
/// exists. A dangling `default_profile` (profile deleted, config
/// hand-edited) is `None` — plain shell — never a config rewrite.
pub fn effective_default<'a>(
    profiles: &'a [Profile],
    default_profile: Option<&str>,
) -> Option<&'a Profile> {
    find(profiles, default_profile?)
}

// --- the appearance resolution seams: `profile.override ?? global`,
// per field — the one rule every appearance consumer (spawn, the live
// config-apply pass) resolves through, so it can never fork ---

/// The scheme a profile pins as its own: its `color_scheme` when it
/// names a scheme the merged registry knows, else `None`. `None` also
/// for no profile at all (a plain tab, a dangling id). This is the one
/// place that decides whether a tab wears a scheme of its profile's
/// own or follows the global pair, so the color lookup and the
/// chrome's mode can never disagree about it.
pub fn pinned_scheme_name<'a>(
    profile: Option<&'a Profile>,
    user_schemes: &[crate::core::theme_files::UserScheme],
) -> Option<&'a str> {
    profile
        .and_then(|profile| profile.color_scheme.as_deref())
        .filter(|name| crate::core::theme_source::merged_by_name(name, user_schemes).is_some())
}

/// The scheme name a tab under `profile` renders with: the profile's
/// explicit choice in **both** system modes (a profile is a
/// deliberate environment, not a theme follower), else the global
/// pair resolved for `is_dark`. An unknown profile scheme name is
/// ignored — global resolution, exactly as the color lookup falls
/// back for unknown global names; never an error surface, never a
/// store rewrite. The known-name vocabulary is the merged registry
/// (theme-files F2): the built-ins plus the loaded user schemes,
/// injected by the caller.
pub fn effective_scheme_name<'a>(
    profile: Option<&'a Profile>,
    global_dark: &'a str,
    global_light: &'a str,
    is_dark: bool,
    user_schemes: &[crate::core::theme_files::UserScheme],
) -> &'a str {
    let global = if is_dark { global_dark } else { global_light };
    pinned_scheme_name(profile, user_schemes).unwrap_or(global)
}

/// The font size a tab under `profile` renders at: the profile's
/// override, else the global pick. Applied at spawn and in the live
/// config-apply pass, like [`effective_scheme_name`].
pub fn effective_font_size(profile: Option<&Profile>, global: u16) -> u16 {
    profile
        .and_then(|profile| profile.font_size)
        .unwrap_or(global)
}

/// The font family a tab under `profile` renders with: the profile's
/// override, else the global pick. Applied at spawn and in the live
/// config-apply pass, like [`effective_scheme_name`].
pub fn effective_font_name<'a>(profile: Option<&'a Profile>, global: &'a str) -> &'a str {
    profile
        .and_then(|profile| profile.font_name.as_deref())
        .unwrap_or(global)
}

/// The background opacity a tab under `profile` renders with: the
/// profile's override, else the global pick. Same spawn timing as
/// [`effective_font_name`].
pub fn effective_opacity(profile: Option<&Profile>, global: u8) -> u8 {
    profile
        .and_then(|profile| profile.opacity)
        .unwrap_or(global)
}

/// The scrollback capacity a terminal under `profile` starts with:
/// the profile's override, else the global pick. Terminal-creation
/// only — the same timing the global key itself carries.
pub fn effective_scrollback(profile: Option<&Profile>, global: u32) -> u32 {
    profile
        .and_then(|profile| profile.scrollback_lines)
        .unwrap_or(global)
}

/// The prompt-line mode a tab under `profile` runs (rich-input
/// spec): the profile's override, else the global pick. Applied at
/// spawn and in the live config-apply pass, like
/// [`effective_scheme_name`].
pub fn effective_input_mode(
    profile: Option<&Profile>,
    global: crate::core::config::InputMode,
) -> crate::core::config::InputMode {
    profile
        .and_then(|profile| profile.input_mode)
        .unwrap_or(global)
}

// --- the behavior resolution seams (per-profile settings,
// profile-behavior): the same `profile.override ?? global` rule for
// the keys each read at one site that knows the tab ---

/// Whether the shell spawned for a tab under `profile` gets the
/// integration injected: the profile's override, else the global
/// pick. Read once per spawn, at the injection decision, so an edit
/// governs the shells spawned after it.
pub fn effective_shell_integration(profile: Option<&Profile>, global: bool) -> bool {
    profile
        .and_then(|profile| profile.shell_integration)
        .unwrap_or(global)
}

/// Whether a bell in a tab under `profile` posts a notification while
/// the terminal is hidden: the profile's override, else the global
/// pick. Read at the bell, so an edit holds from the next bell.
pub fn effective_bell_notification(profile: Option<&Profile>, global: bool) -> bool {
    profile
        .and_then(|profile| profile.bell_notification_enabled)
        .unwrap_or(global)
}

/// Whether closing a tab under `profile` asks first: the profile's
/// override, else the global pick. Read at each close request, so an
/// edit holds from the next close.
pub fn effective_close_confirmation(profile: Option<&Profile>, global: bool) -> bool {
    profile
        .and_then(|profile| profile.close_confirmation_enabled)
        .unwrap_or(global)
}

/// The value of one profile-overridable field for a tab under
/// `profile`: the profile's pick, else `global` — the one rule
/// (`profile.override ?? global`) the named seams above each spell
/// out, for the thirteen pane-option keys that share it without a
/// rule of their own (the rich-input presentation, the autosuggestion
/// providers and delay, inline images). `profile` is `None` for a
/// plain tab and for a dangling id alike, so both are all-global.
/// The keys reach a pane's terminal options only through this, at
/// pane construction and on every live options pass, so an edit lands
/// on the config echo, never at a respawn.
pub fn effective<T>(
    profile: Option<&Profile>,
    pick: impl FnOnce(&Profile) -> Option<T>,
    global: T,
) -> T {
    profile.and_then(pick).unwrap_or(global)
}

/// Which plugins' per-tab output a tab runs with: the one rule every
/// shell-side filter (the scope map pushed to the host, the palette
/// and the context-menu row filters) resolves through, so it can
/// never fork.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PluginScope {
    /// Every plugin: the tab's profile is unset, absent, or dangling.
    #[default]
    Every,
    /// Only the listed plugin ids.
    Only(BTreeSet<String>),
}

impl PluginScope {
    /// Whether `plugin` reaches the tab under this scope. `Every`
    /// allows all; `Only` allows a listed id and refuses an
    /// ownerless row (`None`), because nothing vouches for it.
    pub fn allows(&self, plugin: Option<&str>) -> bool {
        match self {
            Self::Every => true,
            Self::Only(ids) => plugin.is_some_and(|id| ids.contains(id)),
        }
    }
}

/// The plugin scope of the tab under the profile named `profile_id`:
/// no profile, a dangling id (deleted, or hand-edited away), or a
/// profile without the field is [`PluginScope::Every`]; a list is
/// [`PluginScope::Only`] its ids.
pub fn plugin_scope(profiles: &[Profile], profile_id: Option<&str>) -> PluginScope {
    profile_id
        .and_then(|name| find(profiles, name))
        .and_then(|profile| profile.plugins.as_deref())
        .map_or(PluginScope::Every, |ids| {
            PluginScope::Only(ids.iter().cloned().collect())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, command: &str) -> Profile {
        Profile {
            name: name.to_string(),
            command: command.to_string(),
            cwd: None,
            color_scheme: None,
            env: None,
            font_size: None,
            font_name: None,
            opacity: None,
            scrollback_lines: None,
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
            autosuggestions_delay_ms: None,
            images_enabled: None,
            plugins: None,
            shell_integration: None,
            bell_notification_enabled: None,
            close_confirmation_enabled: None,
        }
    }

    #[test]
    fn validate_rejects_a_blank_name() {
        assert!(!profile("", "htop").validate());
    }

    #[test]
    fn validate_rejects_a_whitespace_only_name() {
        assert!(!profile("   ", "htop").validate());
    }

    #[test]
    fn validate_rejects_a_command_line_without_a_program() {
        assert!(!profile("top", "").validate());
        assert!(!profile("top", "   ").validate());
    }

    #[test]
    fn validate_accepts_a_full_profile() {
        let full = Profile {
            cwd: Some(PathBuf::from("/srv/web")),
            ..profile("web-prod", "ssh web-prod")
        };
        assert!(full.validate());
    }

    #[test]
    fn validate_accepts_a_missing_cwd() {
        assert!(profile("web-prod", "ssh web-prod").validate());
    }

    #[test]
    fn validate_never_checks_cwd_existence() {
        // The directory need not exist at define time: a profile may
        // be written before its cwd is created. Spawn-time fallback
        // is `profile-launch`'s.
        let unborn = Profile {
            cwd: Some(PathBuf::from("/dropterm/profile-model/not/yet/created")),
            ..profile("web-prod", "ssh web-prod")
        };
        assert!(unborn.validate());
    }

    #[test]
    fn find_resolves_an_exact_name() {
        let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
        assert_eq!(find(&profiles, "ssh"), Some(&profiles[0]));
    }

    #[test]
    fn find_rejects_a_case_mismatched_name() {
        // Name matching is exact and case-sensitive: `"ssh"` ≠ `"SSH"`.
        let profiles = [profile("ssh", "ssh web-prod")];
        assert_eq!(find(&profiles, "SSH"), None);
    }

    #[test]
    fn find_returns_none_for_an_unknown_name() {
        let profiles = [profile("ssh", "ssh web-prod")];
        assert_eq!(find(&profiles, "ghost"), None);
    }

    #[test]
    fn find_resolves_duplicate_names_to_the_first_match() {
        // Hand-edited configs may repeat a name; read time tolerates
        // it instead of rewriting the file — the first entry wins.
        let profiles = [profile("dupe", "ssh first"), profile("dupe", "ssh second")];
        let found = find(&profiles, "dupe");
        assert_eq!(found.map(|p| p.command.as_str()), Some("ssh first"));
    }

    #[test]
    fn effective_default_is_none_without_a_configured_default() {
        let profiles = [profile("ssh", "ssh web-prod")];
        assert_eq!(effective_default(&profiles, None), None);
    }

    #[test]
    fn effective_default_resolves_a_set_and_existing_default() {
        let profiles = [profile("ssh", "ssh web-prod"), profile("top", "htop")];
        assert_eq!(
            effective_default(&profiles, Some("top")),
            Some(&profiles[1])
        );
    }

    #[test]
    fn effective_default_is_none_on_a_dangling_default() {
        // The default names a profile the list no longer carries
        // (deleted, or hand-edited away): plain shell — and the load
        // path never rewrites the config to "fix" it.
        let profiles = [profile("ssh", "ssh web-prod")];
        assert_eq!(effective_default(&profiles, Some("ghost")), None);
    }

    // --- the color-scheme field's serde shape ---

    #[test]
    fn a_pre_initiative_profile_loads_with_the_scheme_unset() {
        // The pre-initiative on-disk shape — no `color_scheme` key at
        // all — loads as "follow the global pick", never an error:
        // reading tolerates the older format the same way it tolerates
        // every other additive field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.color_scheme, None);
    }

    #[test]
    fn a_profile_with_a_scheme_round_trips_through_ron() {
        // The field's serde shape is the store's: a set name survives
        // a serialize→deserialize cycle unchanged (config.rs's store
        // round-trip exercises the same path through the real store).
        let stored = Profile {
            color_scheme: Some("Dracula".to_string()),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    // --- the env field's serde shape ---

    #[test]
    fn a_pre_initiative_profile_loads_with_env_unset() {
        // The pre-initiative on-disk shape — no `env` key at all —
        // loads as "carries no extra environment", never an error:
        // the same additive-field leniency as every other Profile
        // field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.env, None);
    }

    #[test]
    fn a_profile_with_an_env_map_round_trips_through_ron() {
        // The field's serde shape is the store's, and BTreeMap keeps
        // it deterministic: the same map serializes to the same bytes
        // every time (the `custom_key_binds` precedent), so the store
        // never churns on a write→load→write cycle.
        let stored = Profile {
            env: Some(BTreeMap::from([
                ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
                ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
            ])),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    // --- the font/scrollback fields' serde shape (profile-appearance T1) ---

    #[test]
    fn a_pre_initiative_profile_loads_with_font_and_scrollback_unset() {
        // The pre-initiative on-disk shape — neither key present —
        // loads as "follow the global picks", never an error: the
        // same additive-field leniency as every other Profile field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.font_size, None);
        assert_eq!(loaded.scrollback_lines, None);
    }

    #[test]
    fn a_profile_with_font_and_scrollback_overrides_round_trips_through_ron() {
        let stored = Profile {
            font_size: Some(11),
            scrollback_lines: Some(50_000),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    // --- the input-mode field's serde shape and seam (rich-input RI-1) ---

    #[test]
    fn a_pre_initiative_profile_loads_with_input_mode_unset() {
        // The pre-initiative on-disk shape — no `input_mode` key at
        // all — loads as "follow the global pick", never an error:
        // the same additive-field leniency as every other Profile
        // field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.input_mode, None);
    }

    #[test]
    fn a_profile_with_an_input_mode_round_trips_through_ron() {
        let stored = Profile {
            input_mode: Some(crate::core::config::InputMode::Rich),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    #[test]
    fn a_profile_input_mode_beats_the_global_pick() {
        // The override half of the rule: a pinned mode applies
        // whatever the global says.
        let rich = Profile {
            input_mode: Some(crate::core::config::InputMode::Rich),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(
            effective_input_mode(Some(&rich), crate::core::config::InputMode::Native),
            crate::core::config::InputMode::Rich
        );
    }

    #[test]
    fn an_unset_input_mode_follows_the_global_pick() {
        // The None half: an unset override on the resolved profile is
        // exactly the global value, and no profile (a plain tab, or a
        // dangling id) likewise.
        let inheritor = profile("ssh", "ssh web-prod");
        assert_eq!(
            effective_input_mode(Some(&inheritor), crate::core::config::InputMode::Rich),
            crate::core::config::InputMode::Rich
        );
        assert_eq!(
            effective_input_mode(None, crate::core::config::InputMode::Native),
            crate::core::config::InputMode::Native
        );
    }

    // --- the appearance resolution seams ---

    #[test]
    fn no_profile_resolves_every_field_global() {
        // The None arm of every seam: a plain tab, or a recorded id
        // the list no longer carries — the caller resolves those to
        // `None` alike, so a dangling profile id is all-global.
        assert_eq!(
            effective_scheme_name(None, "Global Dark", "Global Light", true, &[]),
            "Global Dark"
        );
        assert_eq!(
            effective_scheme_name(None, "Global Dark", "Global Light", false, &[]),
            "Global Light"
        );
        assert_eq!(effective_font_size(None, 14), 14);
        assert_eq!(effective_scrollback(None, 10_000), 10_000);
    }

    #[test]
    fn none_overrides_inherit_the_global_values() {
        // The rule's `None` half, per field: an unset override on the
        // resolved profile is exactly the global value.
        let inheritor = profile("ssh", "ssh web-prod");
        assert_eq!(
            effective_scheme_name(Some(&inheritor), "Global Dark", "Global Light", true, &[]),
            "Global Dark"
        );
        assert_eq!(
            effective_scheme_name(Some(&inheritor), "Global Dark", "Global Light", false, &[]),
            "Global Light"
        );
        assert_eq!(effective_font_size(Some(&inheritor), 14), 14);
        assert_eq!(effective_scrollback(Some(&inheritor), 10_000), 10_000);
    }

    #[test]
    fn a_profile_scheme_wins_in_both_system_modes() {
        // The scheme rule's other half: one explicit name, applied
        // whatever the system mode — a profile is a deliberate
        // environment, not a theme follower.
        let schemed = Profile {
            color_scheme: Some("Dracula".to_string()),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(
            effective_scheme_name(Some(&schemed), "Global Dark", "Global Light", true, &[]),
            "Dracula"
        );
        assert_eq!(
            effective_scheme_name(Some(&schemed), "Global Dark", "Global Light", false, &[]),
            "Dracula"
        );
    }

    #[test]
    fn a_user_scheme_profile_pick_wins_through_the_injected_list() {
        // theme-files F2: the known-name vocabulary is the merged
        // registry — a profile pick naming a loaded user scheme
        // applies in both modes, and the same pick without the list
        // costs only the global fallback (the unknown-name rule).
        let evening = crate::core::theme_files::UserScheme {
            name: "Evening".to_string(),
            scheme: crate::core::theme_source::ColorScheme {
                foreground: None,
                background: None,
                cursor: None,
                bright_foreground: None,
                dim_foreground: None,
                normal: crate::core::theme_source::ColorSchemeAnsi::default(),
                bright: crate::core::theme_source::ColorSchemeAnsi::default(),
                dim: crate::core::theme_source::ColorSchemeAnsi::default(),
            },
        };
        let schemed = Profile {
            color_scheme: Some("Evening".to_string()),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(
            effective_scheme_name(
                Some(&schemed),
                "Global Dark",
                "Global Light",
                true,
                &[evening]
            ),
            "Evening"
        );
        assert_eq!(
            effective_scheme_name(Some(&schemed), "Global Dark", "Global Light", false, &[]),
            "Global Light"
        );
    }

    #[test]
    fn an_unknown_scheme_name_falls_through_to_global_resolution() {
        // Read-time leniency mirroring the global pick's own: an
        // unknown name is ignored — the global pair resolves for the
        // mode — never an error surface, never a store rewrite.
        let mistyped = Profile {
            color_scheme: Some("Dracul".to_string()),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(
            effective_scheme_name(Some(&mistyped), "Global Dark", "Global Light", true, &[]),
            "Global Dark"
        );
        assert_eq!(
            effective_scheme_name(Some(&mistyped), "Global Dark", "Global Light", false, &[]),
            "Global Light"
        );
    }

    #[test]
    fn a_pinned_scheme_name_answers_only_a_known_pick_of_the_profile_s_own() {
        // The one decision the color lookup and the chrome's mode
        // share: a set, known name is the profile's own; an unset
        // field, an unknown name, and no profile at all are not.
        let inheritor = profile("ssh", "ssh web-prod");
        let schemed = Profile {
            color_scheme: Some("Dracula".to_string()),
            ..inheritor.clone()
        };
        let mistyped = Profile {
            color_scheme: Some("Dracul".to_string()),
            ..inheritor.clone()
        };
        assert_eq!(pinned_scheme_name(Some(&schemed), &[]), Some("Dracula"));
        assert_eq!(pinned_scheme_name(Some(&inheritor), &[]), None);
        assert_eq!(pinned_scheme_name(Some(&mistyped), &[]), None);
        assert_eq!(pinned_scheme_name(None, &[]), None);
    }

    #[test]
    fn each_field_resolves_independently() {
        // The rule is per field, not per profile: an override on one
        // field never drags the others off their global values.
        let only_font = Profile {
            font_size: Some(9),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(
            effective_scheme_name(Some(&only_font), "Global Dark", "Global Light", true, &[]),
            "Global Dark"
        );
        assert_eq!(effective_font_size(Some(&only_font), 14), 9);
        assert_eq!(effective_scrollback(Some(&only_font), 10_000), 10_000);

        let only_scrollback = Profile {
            scrollback_lines: Some(2_000),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(effective_font_size(Some(&only_scrollback), 14), 14);
        assert_eq!(effective_scrollback(Some(&only_scrollback), 10_000), 2_000);
    }

    // --- the plugin-scope field and seam (profile-plugin-scope P1) ---

    fn scoped(name: &str, ids: &[&str]) -> Profile {
        Profile {
            plugins: Some(ids.iter().map(|id| (*id).to_string()).collect()),
            ..profile(name, "ssh web-prod")
        }
    }

    fn only(ids: &[&str]) -> PluginScope {
        PluginScope::Only(ids.iter().map(|id| (*id).to_string()).collect())
    }

    fn listed(profile: &Profile) -> Option<&[String]> {
        profile.plugins.as_deref()
    }

    #[test]
    fn a_pre_initiative_profile_loads_with_plugins_unset() {
        // The pre-initiative on-disk shape, no `plugins` key at all,
        // loads as "run every plugin", never an error: the same
        // additive-field leniency as every other Profile field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.plugins, None);
    }

    #[test]
    fn a_profile_with_a_plugin_list_round_trips_through_ron() {
        let stored = scoped("ssh-prod", &["git", "core-chips"]);
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    #[test]
    fn an_unknown_plugin_id_survives_verbatim() {
        // An id nothing declares is the user's to keep: the store
        // hands it back as written, so uninstalling and reinstalling
        // a plugin never costs the profile its list.
        let stored = scoped("ssh-prod", &["git", "not-installed"]);
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(
            listed(&back),
            Some(&["git".to_string(), "not-installed".to_string()][..])
        );
    }

    #[test]
    fn an_unset_plugin_list_is_skipped_on_serialize() {
        // A profile that never set the field stores the pre-field
        // bytes: the unset key is left out, not written as `None`.
        let text = ron::to_string(&profile("ssh", "ssh web-prod")).expect("serialize");
        assert!(!text.contains("plugins"), "serialized as {text}");
    }

    #[test]
    fn no_profile_is_every_plugin() {
        let profiles = [scoped("ssh", &["git"])];
        assert_eq!(plugin_scope(&profiles, None), PluginScope::Every);
    }

    #[test]
    fn a_dangling_profile_id_is_every_plugin() {
        // The tab records a profile the list no longer carries
        // (deleted, or hand-edited away): every plugin, the same as a
        // plain tab.
        let profiles = [scoped("ssh", &["git"])];
        assert_eq!(plugin_scope(&profiles, Some("ghost")), PluginScope::Every);
    }

    #[test]
    fn an_unset_plugin_list_is_every_plugin() {
        let profiles = [profile("ssh", "ssh web-prod")];
        assert_eq!(plugin_scope(&profiles, Some("ssh")), PluginScope::Every);
    }

    #[test]
    fn a_plugin_list_is_only_its_ids() {
        let profiles = [scoped("ssh", &["git", "core-chips"])];
        assert_eq!(
            plugin_scope(&profiles, Some("ssh")),
            only(&["git", "core-chips"])
        );
    }

    #[test]
    fn every_plugin_allows_every_plugin_and_an_ownerless_row() {
        assert!(PluginScope::Every.allows(Some("git")));
        assert!(PluginScope::Every.allows(None));
    }

    #[test]
    fn only_allows_a_listed_plugin() {
        assert!(only(&["git", "core-chips"]).allows(Some("git")));
    }

    #[test]
    fn only_refuses_an_unlisted_plugin() {
        assert!(!only(&["git"]).allows(Some("core-chips")));
    }

    #[test]
    fn only_refuses_an_ownerless_row() {
        // Under a list nothing vouches for a row with no plugin, so
        // it is refused like an unlisted one.
        assert!(!only(&["git"]).allows(None));
    }

    // --- the font-name and opacity fields and seams (per-profile
    // settings, profile-appearance F1) ---

    #[test]
    fn a_pre_initiative_profile_loads_with_font_name_and_opacity_unset() {
        // The pre-field on-disk shape — neither key present — loads
        // as "follow the global picks", never an error: the same
        // additive-field leniency as every other Profile field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.font_name, None);
        assert_eq!(loaded.opacity, None);
    }

    #[test]
    fn a_profile_with_a_font_name_and_an_opacity_round_trips_through_ron() {
        let stored = Profile {
            font_name: Some("Mono".to_string()),
            opacity: Some(90),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    #[test]
    fn an_unknown_font_family_survives_verbatim() {
        // Load validates nothing: a family no font system holds is
        // handed back as written, the leniency the global `font_name`
        // gets — the fallback is the renderer's, never a store
        // rewrite.
        let stored = Profile {
            font_name: Some("No Such Family".to_string()),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back.font_name.as_deref(), Some("No Such Family"));
    }

    #[test]
    fn an_out_of_band_opacity_survives_verbatim() {
        // Any `u8` loads: the editor alone rejects a value off the
        // global control's band, at Save — so a hand-edited figure is
        // the user's to keep, never a load error, never a rewrite.
        let stored = Profile {
            opacity: Some(200),
            ..profile("ssh-prod", "ssh web-prod")
        };
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back.opacity, Some(200));
    }

    #[test]
    fn an_unset_font_name_and_opacity_are_skipped_on_serialize() {
        // A profile that never set either stores its pre-field bytes:
        // the unset keys are left out, not written as `None`.
        let text = ron::to_string(&profile("ssh", "ssh web-prod")).expect("serialize");
        assert!(!text.contains("font_name"), "serialized as {text}");
        assert!(!text.contains("opacity"), "serialized as {text}");
    }

    #[test]
    fn no_profile_renders_with_the_global_font_and_opacity() {
        // The None arm of both seams: a plain tab, or a recorded id
        // the list no longer carries — a dangling profile id is
        // all-global, like every other seam.
        assert_eq!(effective_font_name(None, "Global Mono"), "Global Mono");
        assert_eq!(effective_opacity(None, 100), 100);
    }

    #[test]
    fn an_unset_font_name_and_opacity_follow_the_global_picks() {
        // The rule's `None` half: an unset override on the resolved
        // profile is exactly the global value.
        let inheritor = profile("ssh", "ssh web-prod");
        assert_eq!(
            effective_font_name(Some(&inheritor), "Global Mono"),
            "Global Mono"
        );
        assert_eq!(effective_opacity(Some(&inheritor), 100), 100);
    }

    #[test]
    fn a_profile_font_name_and_opacity_win_over_the_global_picks() {
        // The override half of the rule: a set family and opacity
        // apply whatever the global says.
        let fixed = Profile {
            font_name: Some("Mono".to_string()),
            opacity: Some(80),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(effective_font_name(Some(&fixed), "Global Mono"), "Mono");
        assert_eq!(effective_opacity(Some(&fixed), 100), 80);
    }

    #[test]
    fn a_font_name_override_leaves_the_opacity_global_and_vice_versa() {
        // The rule is per field, not per profile: fixing the family
        // never drags the opacity off the global pick, nor the other
        // way round.
        let only_font = Profile {
            font_name: Some("Mono".to_string()),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(effective_font_name(Some(&only_font), "Global Mono"), "Mono");
        assert_eq!(effective_opacity(Some(&only_font), 100), 100);

        let only_opacity = Profile {
            opacity: Some(80),
            ..profile("ssh", "ssh web-prod")
        };
        assert_eq!(
            effective_font_name(Some(&only_opacity), "Global Mono"),
            "Global Mono"
        );
        assert_eq!(effective_opacity(Some(&only_opacity), 100), 80);
    }

    // --- the pane-option fields (per-profile settings,
    // profile-pane-options O1) ---

    /// Every pane-option key set at once, against its global default
    /// where there is one: `false` for the keys that default on,
    /// `true` for `input_compact_rows`, and the widest delay a `u16`
    /// holds — so a round trip proves `Some(false)` stays an override
    /// and never collapses into unset, and any delay is the user's.
    fn every_pane_option_set(name: &str) -> Profile {
        Profile {
            input_ghost: Some(false),
            input_menu: Some(false),
            input_auto_popup: Some(false),
            input_descriptions: Some(false),
            input_badges: Some(false),
            input_icons: Some(false),
            input_argument_hint: Some(false),
            input_compact_rows: Some(true),
            autosuggestions_paths_enabled: Some(false),
            autosuggestions_commands_enabled: Some(false),
            autosuggestions_history_context: Some(false),
            autosuggestions_delay_ms: Some(u16::MAX),
            images_enabled: Some(false),
            ..profile(name, "ssh web-prod")
        }
    }

    /// The thirteen pane-option keys, by their on-disk names.
    const PANE_OPTION_FIELDS: [&str; 13] = [
        "input_ghost",
        "input_menu",
        "input_auto_popup",
        "input_descriptions",
        "input_badges",
        "input_icons",
        "input_argument_hint",
        "input_compact_rows",
        "autosuggestions_paths_enabled",
        "autosuggestions_commands_enabled",
        "autosuggestions_history_context",
        "autosuggestions_delay_ms",
        "images_enabled",
    ];

    #[test]
    fn a_pre_field_profile_loads_with_every_pane_option_unset() {
        // The pre-field on-disk shape — none of the keys present —
        // loads as "follow the global picks", never an error: the
        // same additive-field leniency as every other Profile field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.input_ghost, None);
        assert_eq!(loaded.input_menu, None);
        assert_eq!(loaded.input_auto_popup, None);
        assert_eq!(loaded.input_descriptions, None);
        assert_eq!(loaded.input_badges, None);
        assert_eq!(loaded.input_icons, None);
        assert_eq!(loaded.input_argument_hint, None);
        assert_eq!(loaded.input_compact_rows, None);
        assert_eq!(loaded.autosuggestions_paths_enabled, None);
        assert_eq!(loaded.autosuggestions_commands_enabled, None);
        assert_eq!(loaded.autosuggestions_history_context, None);
        assert_eq!(loaded.autosuggestions_delay_ms, None);
        assert_eq!(loaded.images_enabled, None);
    }

    #[test]
    fn a_profile_with_every_pane_option_set_round_trips_through_ron() {
        let stored = every_pane_option_set("ssh-prod");
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    #[test]
    fn a_hand_written_override_loads_exactly_as_written() {
        // The on-disk shape as a hand writes it: an explicit
        // `Some(false)` is an override off, never an unset key, and
        // the delay is any `u16`, the global key's own leniency —
        // neither clamped nor rewritten at load.
        let loaded: Profile = ron::from_str(
            r#"(name: "ssh", command: "ssh web", input_ghost: Some(false), images_enabled: Some(false), autosuggestions_delay_ms: Some(65535))"#,
        )
        .expect("hand-written shape loads");
        assert_eq!(loaded.input_ghost, Some(false));
        assert_eq!(loaded.images_enabled, Some(false));
        assert_eq!(loaded.autosuggestions_delay_ms, Some(u16::MAX));
    }

    #[test]
    fn unset_pane_options_are_skipped_on_serialize() {
        // A profile that never set the keys stores its pre-field
        // bytes: each unset key is left out, not written as `None`.
        let text = ron::to_string(&profile("ssh", "ssh web-prod")).expect("serialize");
        for key in PANE_OPTION_FIELDS {
            assert!(!text.contains(key), "`{key}` serialized as {text}");
        }
    }

    // --- the generic seam ---

    #[test]
    fn effective_without_a_profile_answers_the_global_value() {
        // The None arm: a plain tab, or a recorded id the list no
        // longer carries — a dangling profile id is all-global, like
        // every named seam.
        assert!(!effective(None, |profile| profile.input_ghost, false));
        assert_eq!(
            effective(None, |profile| profile.autosuggestions_delay_ms, 250),
            250
        );
    }

    #[test]
    fn effective_follows_the_global_value_while_the_field_is_unset() {
        // The rule's unset half: an unset override on the resolved
        // profile is exactly the global value.
        let inheritor = profile("ssh", "ssh web-prod");
        assert!(!effective(
            Some(&inheritor),
            |profile| profile.input_ghost,
            false
        ));
        assert_eq!(
            effective(
                Some(&inheritor),
                |profile| profile.autosuggestions_delay_ms,
                250
            ),
            250
        );
    }

    #[test]
    fn effective_answers_the_override_once_the_field_is_set() {
        // The override half of the rule: a set pick wins, whatever
        // the global says.
        let fixed = every_pane_option_set("ssh-prod");
        assert!(!effective(
            Some(&fixed),
            |profile| profile.input_ghost,
            true
        ));
        assert!(effective(
            Some(&fixed),
            |profile| profile.input_compact_rows,
            false
        ));
        assert_eq!(
            effective(Some(&fixed), |profile| profile.autosuggestions_delay_ms, 0),
            u16::MAX
        );
    }

    // --- the behavior overrides and their seams (per-profile
    // settings, profile-behavior B1) ---

    /// Every behavior override set off at once: `Some(false)` is the
    /// value a round trip must keep as an override, never collapse
    /// into an unset key.
    fn every_behavior_override_off(name: &str) -> Profile {
        Profile {
            shell_integration: Some(false),
            bell_notification_enabled: Some(false),
            close_confirmation_enabled: Some(false),
            ..profile(name, "ssh web-prod")
        }
    }

    #[test]
    fn a_pre_field_profile_loads_with_every_behavior_override_unset() {
        // The pre-field on-disk shape — none of the keys present —
        // loads as "follow the global picks", never an error: the
        // same additive-field leniency as every other Profile field.
        let loaded: Profile =
            ron::from_str(r#"(name: "ssh", command: "ssh web")"#).expect("old shape loads");
        assert_eq!(loaded.shell_integration, None);
        assert_eq!(loaded.bell_notification_enabled, None);
        assert_eq!(loaded.close_confirmation_enabled, None);
    }

    #[test]
    fn a_profile_with_every_behavior_override_set_round_trips_through_ron() {
        let stored = every_behavior_override_off("ssh-prod");
        let text = ron::to_string(&stored).expect("serialize");
        let back: Profile = ron::from_str(&text).expect("deserialize");
        assert_eq!(back, stored);
    }

    #[test]
    fn unset_behavior_overrides_are_skipped_on_serialize() {
        // A profile that never set the keys stores its pre-field
        // bytes: each unset key is left out, not written as `None`.
        let text = ron::to_string(&profile("ssh", "ssh web-prod")).expect("serialize");
        assert!(!text.contains("shell_integration"), "serialized as {text}");
        assert!(
            !text.contains("bell_notification_enabled"),
            "serialized as {text}"
        );
        assert!(
            !text.contains("close_confirmation_enabled"),
            "serialized as {text}"
        );
    }

    #[test]
    fn no_profile_resolves_every_behavior_key_to_the_global() {
        // The None arm of the three seams: a plain tab, or a recorded
        // id the list no longer carries — a dangling profile id is
        // all-global, like every other seam.
        assert!(!effective_shell_integration(None, false));
        assert!(!effective_bell_notification(None, false));
        assert!(!effective_close_confirmation(None, false));
        assert!(effective_shell_integration(None, true));
        assert!(effective_bell_notification(None, true));
        assert!(effective_close_confirmation(None, true));
    }

    #[test]
    fn unset_behavior_overrides_follow_the_global_picks() {
        // The rule's unset half: an unset override on the resolved
        // profile is exactly the global value.
        let inheritor = profile("ssh", "ssh web-prod");
        assert!(!effective_shell_integration(Some(&inheritor), false));
        assert!(!effective_bell_notification(Some(&inheritor), false));
        assert!(!effective_close_confirmation(Some(&inheritor), false));
        assert!(effective_shell_integration(Some(&inheritor), true));
        assert!(effective_bell_notification(Some(&inheritor), true));
        assert!(effective_close_confirmation(Some(&inheritor), true));
    }

    #[test]
    fn a_profile_behavior_override_wins_over_the_global_pick() {
        // The override half of the rule, in both directions: an
        // override off beats a global on, and an override on beats a
        // global off.
        let off = every_behavior_override_off("ssh-prod");
        assert!(!effective_shell_integration(Some(&off), true));
        assert!(!effective_bell_notification(Some(&off), true));
        assert!(!effective_close_confirmation(Some(&off), true));

        let on = Profile {
            shell_integration: Some(true),
            bell_notification_enabled: Some(true),
            close_confirmation_enabled: Some(true),
            ..profile("ssh-prod", "ssh web-prod")
        };
        assert!(effective_shell_integration(Some(&on), false));
        assert!(effective_bell_notification(Some(&on), false));
        assert!(effective_close_confirmation(Some(&on), false));
    }

    #[test]
    fn each_behavior_override_resolves_on_its_own() {
        // The rule is per key, not per profile: an override on one
        // key never drags the other two off their global values.
        let only_integration = Profile {
            shell_integration: Some(false),
            ..profile("ssh", "ssh web-prod")
        };
        assert!(!effective_shell_integration(Some(&only_integration), true));
        assert!(effective_bell_notification(Some(&only_integration), true));
        assert!(effective_close_confirmation(Some(&only_integration), true));

        let only_bell = Profile {
            bell_notification_enabled: Some(false),
            ..profile("ssh", "ssh web-prod")
        };
        assert!(effective_shell_integration(Some(&only_bell), true));
        assert!(!effective_bell_notification(Some(&only_bell), true));
        assert!(effective_close_confirmation(Some(&only_bell), true));

        let only_close = Profile {
            close_confirmation_enabled: Some(false),
            ..profile("ssh", "ssh web-prod")
        };
        assert!(effective_shell_integration(Some(&only_close), true));
        assert!(effective_bell_notification(Some(&only_close), true));
        assert!(!effective_close_confirmation(Some(&only_close), true));
    }

    /// Every `Profile` field. Hand-kept because the config docs gate
    /// enumerates section defaults and `ProfilesSection::default()`
    /// carries an empty list, so it cannot see a `Profile` field; a
    /// later module appends its field here.
    const PROFILE_FIELDS: [&str; 27] = [
        "name",
        "command",
        "cwd",
        "color_scheme",
        "font_size",
        "font_name",
        "opacity",
        "scrollback_lines",
        "input_mode",
        "env",
        "plugins",
        "input_ghost",
        "input_menu",
        "input_auto_popup",
        "input_descriptions",
        "input_badges",
        "input_icons",
        "input_argument_hint",
        "input_compact_rows",
        "autosuggestions_paths_enabled",
        "autosuggestions_commands_enabled",
        "autosuggestions_history_context",
        "autosuggestions_delay_ms",
        "images_enabled",
        "shell_integration",
        "bell_notification_enabled",
        "close_confirmation_enabled",
    ];

    #[test]
    fn profile_fields_are_documented() {
        let docs = include_str!("../../../docs/docs/configuration.md");
        for field in PROFILE_FIELDS {
            assert!(
                docs.contains(&format!("| `{field}` |")),
                "profile field `{field}` has no row in the profile field table of \
                 docs/docs/configuration.md"
            );
        }
    }
}
