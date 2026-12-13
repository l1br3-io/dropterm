use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A per-test scratch store directory under the system temp dir
/// with a process- and test-unique name, removed (best-effort) on
/// drop even when an assertion fails. Std only — no dev-dependency.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = format!(
            "dropterm-config-test-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("create scratch store dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Seeds one section file with `text` — the fixture idiom for a
/// version that wrote only some of the section's keys: a partial
/// RON map, every key the file lacks landing on its default.
fn write_section(dir: &TempDir, file: &str, text: &str) {
    std::fs::write(dir.join(file), text).expect("write section file");
}

/// Saves `config`'s three sections into the store directory — the
/// write side of the round-trip fixtures.
fn save_sections(dir: &TempDir, config: &DropTermConfig) {
    store::save_atomic(&dir.join(store::SETTINGS_FILE), config).expect("save settings section");
    store::save_atomic(&dir.join(store::PROFILES_FILE), &config.profiles_section())
        .expect("save profiles section");
    store::save_atomic(&dir.join(store::KEYBINDS_FILE), &config.keybinds_section())
        .expect("save keybinds section");
}

/// Loads the whole config back out of the store directory — the
/// read side of every store fixture.
fn load_config(dir: &TempDir) -> DropTermConfig {
    DropTermConfig::load_from(&dir.0)
}

#[test]
fn a_config_file_with_a_retired_drawer_line_still_loads() {
    // The settings window's removal of the two drawer keys
    // (settings-window SW6): a config file that still carries either
    // retired line keeps loading, every other value intact —
    // `#[serde(default)]` with no `deny_unknown_fields` ignores the
    // stale lines, so an upgrade never resets a user's settings.
    let dir = TempDir::new("retired-drawer-lines");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        r"(
    height_percent: 55,
    opacity: 80,
    settings_drawer_width: Some(500),
    settings_drawer_click_close: false,
    scrollback_lines: 12_345,
)",
    );
    let config = load_config(&dir);
    assert_eq!(config.height_percent, 55);
    assert_eq!(config.opacity, 80);
    assert_eq!(config.scrollback_lines, 12_345);
    // The retired lines themselves cannot assert: the fields are
    // gone. That the load succeeds at all is the pin — a parser
    // that rejected unknown fields would fail right here, and the
    // research pass's hazard (a strict reader falling back to an
    // empty map) is exactly what this refuses to be.
}

#[test]
fn a_partial_settings_section_loads_missing_keys_as_defaults() {
    // The section file's whole contract: keys the file lists are
    // honored, keys it lacks land on their defaults — the per-key
    // leniency cosmic-config gave one file per key, carried into
    // the one section file per writer.
    let dir = TempDir::new("partial-settings");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");
    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert_eq!(loaded.width_percent, DEFAULT_WIDTH_PERCENT);
}

#[test]
fn a_live_reload_applies_a_section_that_parses() {
    // The watcher's reload: a section that parses right now
    // replaces the last-known values, the other sections riding
    // along from their own files.
    let dir = TempDir::new("live-reload-applies");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 55)");
    let last = DropTermConfig {
        height_percent: 70,
        default_profile: Some("ssh".to_string()),
        ..DropTermConfig::default()
    };

    let next = DropTermConfig::reload_from(&dir.0, &last);
    assert_eq!(next.height_percent, 55);
    // No profiles section on disk: the last-known one stands.
    assert_eq!(next.default_profile, Some("ssh".to_string()));
}

#[test]
fn a_live_reload_replaces_the_section_whole_not_per_key() {
    // A parseable section that omits keys resets every unlisted key
    // to its default in the running app — the same wholesale
    // replacement a restart performs, not a per-key merge with the
    // last-known values. Pinned because it is the semantic to know
    // before trimming a file down: what the file says is the
    // section, whole.
    let dir = TempDir::new("live-reload-whole");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 55)");
    let last = DropTermConfig {
        height_percent: 70,
        opacity: 50,
        ..DropTermConfig::default()
    };

    let next = DropTermConfig::reload_from(&dir.0, &last);
    assert_eq!(next.height_percent, 55);
    assert_eq!(
        next.opacity,
        DropTermConfig::default().opacity,
        "a key the file omits resets to its default, live"
    );
}

#[test]
fn a_live_reload_keeps_the_last_good_section_while_its_file_is_unreadable() {
    // An editor mid-write leaves a section that does not parse for
    // an instant. The live reload keeps the last-known values and
    // leaves the file exactly where it is — quarantine is the
    // startup load's act; moving a half-written file aside would
    // steal it from the editor writing it.
    let dir = TempDir::new("live-reload-unreadable");
    write_section(&dir, store::SETTINGS_FILE, "(height_perc");
    let last = DropTermConfig {
        height_percent: 70,
        ..DropTermConfig::default()
    };

    let next = DropTermConfig::reload_from(&dir.0, &last);
    assert_eq!(next, last);
    assert_eq!(
        std::fs::read_to_string(dir.join(store::SETTINGS_FILE)).expect("file stays"),
        "(height_perc"
    );
    assert!(
        !dir.join("config.ron.bak").exists(),
        "nothing was quarantined"
    );
}

#[test]
fn a_live_reload_keeps_the_last_good_section_while_its_file_is_missing() {
    // A delete-then-recreate save passes through an instant with no
    // file at all: the live reload keeps the last-known values
    // rather than flashing the surface to defaults. (A deleted
    // section resets to defaults at the next start.)
    let dir = TempDir::new("live-reload-missing");
    let last = DropTermConfig {
        height_percent: 70,
        ..DropTermConfig::default()
    };

    assert_eq!(DropTermConfig::reload_from(&dir.0, &last), last);
}

#[test]
fn defaults_are_sane() {
    let config = DropTermConfig::default();
    assert_eq!(config.height_percent, DEFAULT_HEIGHT_PERCENT);
    assert_eq!(config.width_percent, DEFAULT_WIDTH_PERCENT);
    assert_eq!(config.h_align, HAlign::Center);
    assert_eq!(config.edge, Edge::Top);
    assert_eq!(config.layer, Layer::Top);
    assert_eq!(config.keyboard_mode, KeyboardMode::Exclusive);
    assert!(config.output.is_none());
    assert!(config.shell.is_none());
    assert_eq!(config.opacity, 100);
    assert_eq!(config.background_image, None);
    assert_eq!(config.background_image_mode, BackgroundImageMode::Cover);
    assert_eq!(config.background_image_opacity, 100);
    assert!(config.respect_panel);
}

#[test]
fn hide_on_focus_loss_defaults_off() {
    // The owner's ruling (fresh-install-defaults R1, 2026-11-30): a
    // config that never saved keeps the terminal open when it loses
    // keyboard focus, so it lives beside other windows instead of
    // over them.
    assert!(!DropTermConfig::default().hide_on_focus_loss);
}

#[test]
fn height_percent_defaults_to_50() {
    // The owner's ruling (fresh-install-defaults R2, 2026-11-30): half
    // the output's height is what lets Settings fit on a 1080p screen.
    // `defaults_are_sane` compares against the constant; this pin holds
    // the number itself.
    assert_eq!(DropTermConfig::default().height_percent, 50);
}

#[test]
fn a_config_lacking_both_keys_loads_the_new_defaults() {
    // A config that never saved is one whose file lacks the key:
    // `#[serde(default)]` answers with the ruling's value.
    let dir = TempDir::new("lacking-both-defaults");
    write_section(&dir, store::SETTINGS_FILE, "(opacity: 80)");

    let loaded = load_config(&dir);

    assert_eq!(loaded.height_percent, 50);
    assert!(!loaded.hide_on_focus_loss);
}

#[test]
fn a_config_carrying_the_old_values_keeps_them() {
    // The reach rule (fresh-install-defaults R3): the new defaults
    // reach a config that never saved only. Every save writes every
    // key, so a file carrying the old values is a saved config, and it
    // loads what it wrote.
    let dir = TempDir::new("old-values-kept");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(height_percent: 40, hide_on_focus_loss: true)",
    );

    let loaded = load_config(&dir);

    assert_eq!(loaded.height_percent, 40);
    assert!(loaded.hide_on_focus_loss);
}

#[test]
fn loading_writes_nothing_back() {
    // Nothing writes at load (fresh-install-defaults R3: no migration,
    // no rewrite of an existing file). The file keeps its exact bytes
    // through a load and the directory gains no sibling: no `.bak`, no
    // `.tmp`, nothing.
    let dir = TempDir::new("load-writes-nothing");
    let text = "(opacity: 80)\n";
    write_section(&dir, store::SETTINGS_FILE, text);
    let section = dir.join(store::SETTINGS_FILE);
    let entries = |dir: &TempDir| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&dir.0)
            .expect("list the store directory")
            .map(|entry| {
                entry
                    .expect("a directory entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    };
    let before = entries(&dir);

    let loaded = load_config(&dir);

    assert_eq!(loaded.opacity, 80, "the load read the file");
    assert_eq!(
        std::fs::read(&section).expect("read the section after the load"),
        text.as_bytes(),
        "the load left the file's bytes as they were"
    );
    assert_eq!(entries(&dir), before, "the load added nothing beside it");
}

#[test]
fn default_schemes_are_the_github_pair_and_preference_follows_system() {
    // First install opens GitHub-themed (theme-defaults spec): the
    // default pair is the GitHub Dark/Light entries — the same name
    // constants the registry's first two rows carry, no second
    // definition — and `theme_preference` stays `System`, now the
    // real OS-following mode.
    let config = DropTermConfig::default();
    assert_eq!(
        config.color_scheme_dark,
        crate::core::theme_source::GITHUB_THEME_DARK
    );
    assert_eq!(
        config.color_scheme_light,
        crate::core::theme_source::GITHUB_THEME_LIGHT
    );
    assert_eq!(config.theme_preference, ThemePreference::System);
}

#[test]
fn session_persists_and_slide_defaults_off() {
    // Session persistence ships `true` (the always-on behavior);
    // the slide animation ships `false` (instant show/hide).
    let config = DropTermConfig::default();
    assert!(config.session_persistence_enabled);
    assert!(!config.slide_animation_enabled);
}

#[test]
fn bell_notifications_default_to_on() {
    // The one DE feature a hidden drop-down uniquely needs ships
    // enabled; the Behavior toggle turns it off.
    assert!(DropTermConfig::default().bell_notification_enabled);
}

#[test]
fn command_finish_notifications_default_on_at_five_seconds() {
    // OQ-1's ruling (command-notify spec): the finished-command
    // notification ships enabled at Ghostty's 5 s threshold — a
    // hidden `ls` never pings, and a finish exactly at 5 s counts
    // (the gate's `>=`, OQ-3).
    let config = DropTermConfig::default();
    assert!(config.command_finish_notification_enabled);
    assert_eq!(config.command_finish_notification_after_secs, 5);
}

#[test]
fn missing_command_notify_keys_load_as_defaults() {
    // A settings section from a version that did not yet write the
    // command-notify keys loads them as the defaults — the key list
    // is additive: an older file simply lacks the newer keys.
    let dir = TempDir::new("missing-command-notify-keys");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.command_finish_notification_enabled);
    assert_eq!(loaded.command_finish_notification_after_secs, 5);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn new_tabs_after_current_default_on() {
    // The shipped behavior — insert after the active tab — is the
    // default, so existing users keep it; turning the toggle off
    // appends at the end instead (deliberately the inverse of
    // Guake `new-tab-after`, whose default is at-end).
    assert!(DropTermConfig::default().new_tab_after_current);
}

#[test]
fn missing_new_tab_after_current_key_loads_as_true() {
    // A settings section from a version that did not yet write
    // `new_tab_after_current` loads as `true` through the same
    // missing-key leniency pinned for `respect_panel` — the
    // key list is additive.
    let dir = TempDir::new("missing-newtabafter-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.new_tab_after_current);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn new_tab_after_current_key_on_disk_is_honored() {
    // Control for `missing_new_tab_after_current_key_loads_as_true`:
    // the same read path honors a key that does exist, so the
    // leniency result above cannot be a vacuous pass.
    let dir = TempDir::new("present-newtabafter-key");
    save_sections(
        &dir,
        &DropTermConfig {
            new_tab_after_current: false,
            ..DropTermConfig::default()
        },
    );

    let loaded = load_config(&dir);
    assert!(!loaded.new_tab_after_current);
}

#[test]
fn close_confirmation_defaults_to_on() {
    // Close-confirm criterion 1: the guardrail ships enabled — a
    // fresh config never lets a close misfire kill a foreground
    // vim/ssh/pipeline unasked. The Behavior toggle turns it off.
    assert!(DropTermConfig::default().close_confirmation_enabled);
}

#[test]
fn missing_close_confirmation_key_loads_as_true() {
    // A settings section from a version that did not yet write
    // `close_confirmation_enabled` loads as `true` through the
    // same missing-key leniency pinned for
    // `new_tab_after_current` — existing users get the guardrail
    // on (criterion 1); the key list is additive.
    let dir = TempDir::new("missing-closeconfirm-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.close_confirmation_enabled);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn close_confirmation_key_on_disk_is_honored() {
    // Control for `missing_close_confirmation_key_loads_as_true`:
    // the same read path honors a key that does exist (the toggle
    // off persists), so the leniency result above cannot be a
    // vacuous pass.
    let dir = TempDir::new("present-closeconfirm-key");
    save_sections(
        &dir,
        &DropTermConfig {
            close_confirmation_enabled: false,
            ..DropTermConfig::default()
        },
    );

    let loaded = load_config(&dir);
    assert!(!loaded.close_confirmation_enabled);
}

#[test]
fn hide_button_enabled_defaults_on() {
    // Close-button R3 (2026-11-30): the hide button ships shown, so a
    // fresh install carries the one door that puts the terminal away
    // without a chord. The Tabs page's switch turns it off.
    assert!(DropTermConfig::default().hide_button_enabled);
}

#[test]
fn missing_hide_button_enabled_key_loads_as_true() {
    // A settings section from a version that did not yet write
    // `hide_button_enabled` loads as `true` through the same
    // missing-key leniency pinned for `close_confirmation_enabled`;
    // the key list is additive.
    let dir = TempDir::new("missing-hidebutton-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.hide_button_enabled);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn scrollbar_visible_defaults_on() {
    // The terminal-scrollbar spec's ask: the strip ships visible, so
    // a fresh install carries the scrollbar. The Terminal page's
    // switch turns it off.
    assert!(DropTermConfig::default().scrollbar_visible);
}

#[test]
fn missing_scrollbar_visible_key_loads_as_true() {
    // A settings section from a version that did not yet write
    // `scrollbar_visible` loads as `true` through the same
    // missing-key leniency pinned for `hide_button_enabled`; the key
    // list is additive.
    let dir = TempDir::new("missing-scrollbar-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.scrollbar_visible);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn missing_profile_keys_load_as_empty_and_unset() {
    // A store from a version that did not yet write `profiles` or
    // `default_profile` — a settings section on disk, no profiles
    // section beside it — loads as "no profiles, no default": a
    // missing section file is that section's first run, the
    // missing-key leniency pinned for the other additive keys, one
    // level up.
    let dir = TempDir::new("missing-profile-keys");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(
        loaded.profiles.is_empty(),
        "not empty: {:?}",
        loaded.profiles
    );
    assert_eq!(loaded.default_profile, None);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn profile_keys_round_trip_through_the_config_store() {
    // Two distinct profiles — one with a cwd, one without — plus
    // a set default survive a write→load cycle with equality.
    let dir = TempDir::new("profile-roundtrip");
    let stored = DropTermConfig {
        profiles: vec![
            Profile {
                name: "web-prod".to_string(),
                command: "ssh web-prod".to_string(),
                cwd: Some(std::path::PathBuf::from("/srv/web")),
                color_scheme: None,
                env: None,
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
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
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
            Profile {
                name: "top".to_string(),
                command: "htop".to_string(),
                cwd: None,
                color_scheme: None,
                env: None,
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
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
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
        ],
        default_profile: Some("web-prod".to_string()),
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

#[test]
fn profile_color_scheme_round_trips_through_the_config_store() {
    // A set scheme and an unset one — the two shapes a mixed
    // profile list writes — survive a write→load cycle with
    // equality, riding the existing `profiles` key unchanged.
    let dir = TempDir::new("profile-scheme-roundtrip");
    let stored = DropTermConfig {
        profiles: vec![
            Profile {
                name: "web-prod".to_string(),
                command: "ssh web-prod".to_string(),
                cwd: None,
                color_scheme: Some("Dracula".to_string()),
                env: None,
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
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
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
            Profile {
                name: "top".to_string(),
                command: "htop".to_string(),
                cwd: None,
                color_scheme: None,
                env: None,
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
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
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
        ],
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

#[test]
fn profile_env_round_trips_through_the_config_store() {
    // A set env map and an unset one — the two shapes a mixed
    // profile list writes — survive a write→load cycle with
    // equality, riding the existing `profiles` key unchanged.
    let dir = TempDir::new("profile-env-roundtrip");
    let stored = DropTermConfig {
        profiles: vec![
            Profile {
                name: "ssh-prod".to_string(),
                command: "ssh web-prod".to_string(),
                cwd: None,
                color_scheme: None,
                env: Some(BTreeMap::from([
                    ("DROPTERM_PROFILE".to_string(), "prod".to_string()),
                    ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
                ])),
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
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
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
            Profile {
                name: "top".to_string(),
                command: "htop".to_string(),
                cwd: None,
                color_scheme: None,
                env: None,
                font_size: None,
                scrollback_lines: None,
                input_mode: None,
                plugins: None,
                font_name: None,
                opacity: None,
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
                shell_integration: None,
                bell_notification_enabled: None,
                close_confirmation_enabled: None,
            },
        ],
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);

    // The map serializes in BTree order — the deterministic-
    // round-trip property that made the field a BTreeMap (the
    // `custom_key_binds` precedent): the same profile always
    // writes the same bytes, so the store never churns.
    let text = std::fs::read_to_string(dir.join(store::PROFILES_FILE))
        .expect("profiles section still on disk");
    let first = text.find("DROPTERM_PROFILE").expect("first key present");
    let second = text.find("TERM_PROGRAM").expect("second key present");
    assert!(first < second, "env keys serialize in BTree order: {text}");
}

#[test]
fn new_tab_cwd_defaults_to_inherit_with_no_default_directory() {
    // Default-spawn ruling 2: `Inherit` is today's chain
    // byte-identical, and no default directory is configured — a
    // fresh config never moves a new tab's cwd.
    assert_eq!(DropTermConfig::default().new_tab_cwd, NewTabCwd::Inherit);
    assert_eq!(DropTermConfig::default().default_cwd, None);
}

#[test]
fn new_tab_cwd_serde_round_trips_all_variants() {
    // The enum must survive the serde path cosmic-config uses for
    // key values; every variant, not just the default.
    for variant in [NewTabCwd::Inherit, NewTabCwd::Default] {
        let serialized = ron::to_string(&variant).expect("serialize NewTabCwd");
        let deserialized: NewTabCwd = ron::from_str(&serialized).expect("deserialize NewTabCwd");
        assert_eq!(deserialized, variant);
    }
}

#[test]
fn missing_default_spawn_keys_load_as_inherit_and_unset() {
    // A settings section from a version that did not yet write
    // `new_tab_cwd` or `default_cwd` loads as "inherit, unset" —
    // byte-identical to today's plain-spawn chain — through the
    // same missing-key leniency pinned for the profile keys;
    // the key list is additive.
    let dir = TempDir::new("missing-default-spawn-keys");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert_eq!(loaded.new_tab_cwd, NewTabCwd::Inherit);
    assert_eq!(loaded.default_cwd, None);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn default_spawn_keys_round_trip_through_the_config_store() {
    // Default mode plus a set directory survive a write→load cycle
    // with equality — the `default_profile` precedent.
    let dir = TempDir::new("default-spawn-roundtrip");
    let stored = DropTermConfig {
        new_tab_cwd: NewTabCwd::Default,
        default_cwd: Some(std::path::PathBuf::from("/srv/work")),
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

#[test]
fn a_config_from_before_the_background_image_keys_loads_the_flat_defaults() {
    // A settings section from a version that did not yet write the
    // three `background_image*` keys loads `None`, `Cover`, `100` —
    // exactly today's paint — through the same missing-key leniency
    // pinned for the default-spawn keys; the key list is additive.
    let dir = TempDir::new("missing-background-keys");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert_eq!(loaded.background_image, None);
    assert_eq!(loaded.background_image_mode, BackgroundImageMode::Cover);
    assert_eq!(loaded.background_image_opacity, 100);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn the_background_image_keys_round_trip_through_the_config_store() {
    // A set path, a non-default mode, and a lowered opacity survive a
    // write→load cycle with equality — the `default_cwd` precedent.
    let dir = TempDir::new("background-roundtrip");
    let stored = DropTermConfig {
        background_image: Some(PathBuf::from("/tmp/w.jpg")),
        background_image_mode: BackgroundImageMode::Contain,
        background_image_opacity: 40,
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

#[test]
fn a_background_image_path_survives_the_store_verbatim() {
    // The file keeps what the user typed: no expansion, no
    // canonicalization at load (`~` expands at resolve). A path with
    // spaces and a tilde comes back byte-identical.
    let dir = TempDir::new("background-path-verbatim");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        r#"(background_image: Some("~/My Pictures/wall ~1.jpg"))"#,
    );

    let loaded = load_config(&dir);
    assert_eq!(
        loaded.background_image,
        Some(PathBuf::from("~/My Pictures/wall ~1.jpg"))
    );
}

#[test]
fn a_background_image_opacity_over_100_loads_verbatim() {
    // The band clamps at use (the `opacity` rule); the store is never
    // rewritten to fix a value, so an out-of-band hand edit loads as
    // written and degrades at the paint.
    let dir = TempDir::new("background-opacity-over-band");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(background_image_opacity: 250)",
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.background_image_opacity, 250);
}

#[test]
fn background_image_mode_deserializes_exactly_its_three_names() {
    // The mode's RON spelling is the bare variant (the `h_align`
    // rule): its three names parse and serialize back to themselves,
    // and anything else fails the parse — the file-ignored-while-
    // unparsable rule owns the rest. No second spelling: not the
    // lowercase form, not a future name.
    for name in ["Cover", "Contain", "Stretch"] {
        let mode: BackgroundImageMode = ron::from_str(name).expect("a documented name parses");
        let serialized = ron::to_string(&mode).expect("the variant serializes");
        assert_eq!(serialized, name);
    }
    assert!(ron::from_str::<BackgroundImageMode>("Tile").is_err());
    assert!(ron::from_str::<BackgroundImageMode>("cover").is_err());
}

#[test]
fn a_pre_initiative_profiles_file_loads_with_the_scheme_unset() {
    // The version that shipped before `color_scheme` existed
    // wrote profile entries without the field. Seeding exactly
    // that shape and loading must succeed with the scheme unset
    // — and must leave the file byte-identical: the store is
    // never rewritten to "fix" an older format.
    let dir = TempDir::new("pre-initiative-profiles");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");
    let profiles_section = dir.join(store::PROFILES_FILE);
    // The pre-initiative shape: a profiles section listing one
    // profile with no `color_scheme` field anywhere (cwd spelled
    // out so nothing rides serde defaults but the new field
    // itself), and no `default_profile` beside it.
    let pre_initiative = "(profiles: [\n    (\n        name: \"ssh\",\n        command: \"ssh web\",\n        cwd: None,\n    ),\n])";
    std::fs::write(&profiles_section, pre_initiative)
        .expect("seed pre-initiative profiles section");

    let loaded = load_config(&dir);
    assert_eq!(loaded.profiles.len(), 1);
    assert_eq!(loaded.profiles[0].name, "ssh");
    assert_eq!(loaded.profiles[0].color_scheme, None);
    // The same leniency covers every later additive field: `env`
    // loads unset when the key never existed, and the section's
    // missing `default_profile` key loads unset.
    assert_eq!(loaded.profiles[0].env, None);
    assert_eq!(loaded.default_profile, None);

    // Byte-stable: the load rewrote nothing.
    assert_eq!(
        std::fs::read_to_string(&profiles_section).expect("profiles section still on disk"),
        pre_initiative
    );
}

#[test]
fn custom_key_binds_round_trip_through_the_config_store() {
    // Two entries — an ordinary rebind with modifiers and a
    // numbered activate row without — survive a write→load cycle
    // with equality. The section file's name is the field's
    // on-disk home; the Binding shape is the rest of the
    // contract.
    let dir = TempDir::new("keybinds-roundtrip");
    let stored = DropTermConfig {
        custom_key_binds: BTreeMap::from([
            (
                "copy".to_string(),
                crate::core::keybinds::Binding {
                    modifiers: vec![
                        crate::core::keybinds::ModifierName::Ctrl,
                        crate::core::keybinds::ModifierName::Shift,
                    ],
                    key: "C".to_string(),
                },
            ),
            (
                "activate_tab_3".to_string(),
                crate::core::keybinds::Binding {
                    modifiers: Vec::new(),
                    key: "F2".to_string(),
                },
            ),
        ]),
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);
    assert!(
        dir.join(store::KEYBINDS_FILE).is_file(),
        "the section file's name is the field's on-disk home"
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

/// A cleared entry is part of the file-format contract (keybind-clear
/// KC2): it survives a write→load cycle with equality, and the saved
/// text is the empty-key entry in the printer's own layout.
#[test]
fn a_cleared_binding_round_trips_through_the_config_store() {
    let dir = TempDir::new("keybinds-cleared-roundtrip");
    let stored = DropTermConfig {
        custom_key_binds: BTreeMap::from([(
            "copy".to_string(),
            crate::core::keybinds::Binding::cleared(),
        )]),
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    assert_eq!(load_config(&dir), stored);
    let text = std::fs::read_to_string(dir.join(store::KEYBINDS_FILE))
        .expect("the keybinds section on disk");
    let entry = text
        .find(r#""copy": ("#)
        .expect("the entry stands under its id");
    let saved = &text[entry..];
    let modifiers = saved.find("modifiers: [],").expect("no modifiers");
    let key = saved.find("key: \"\",").expect("the empty key");
    assert!(modifiers < key, "the cleared entry's saved shape: {text}");

    // The hand-written form the docs show is the same entry.
    let hand: KeybindsSection =
        ron::from_str(r#"(custom_key_binds: {"hide": (modifiers: [], key: "")})"#)
            .expect("the hand-written cleared entry parses");
    assert_eq!(
        hand.custom_key_binds,
        BTreeMap::from([(
            "hide".to_string(),
            crate::core::keybinds::Binding::cleared()
        )])
    );
}

#[test]
fn missing_custom_key_binds_loads_as_the_empty_map() {
    // A store from a version that did not yet write
    // `custom_key_binds` — a settings section on disk, no keybinds
    // section beside it — loads as "all defaults": the same
    // missing-section leniency as every additive key before it.
    let dir = TempDir::new("missing-keybinds");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.custom_key_binds.is_empty());
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn an_alias_map_round_trips_through_the_config_store() {
    // The record's own example survives a write→load cycle with
    // equality: `gc = "git checkout"` declared once, re-targeting
    // the specs table on every load. One serialized map field (OQ-1,
    // decided against the config machinery's grain — the
    // `custom_key_binds` precedent), riding the settings section.
    let dir = TempDir::new("aliases-roundtrip");
    let stored = DropTermConfig {
        autosuggestions_aliases: HashMap::from([
            ("gc".to_string(), "git checkout".to_string()),
            ("a".to_string(), "gc".to_string()),
        ]),
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

#[test]
fn missing_autosuggestions_aliases_key_loads_as_the_empty_map() {
    // A settings section from a version that did not yet write
    // `autosuggestions_aliases` loads as the empty map — the same
    // missing-key leniency as every additive key before it, and
    // the empty map is today byte-for-bit (no alias re-targets).
    let dir = TempDir::new("missing-aliases");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.autosuggestions_aliases.is_empty());
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn height_percent_is_clamped_into_range() {
    let mut config = DropTermConfig {
        height_percent: 0,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.height_percent, MIN_HEIGHT_PERCENT);

    let mut config = DropTermConfig {
        height_percent: 255,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.height_percent, MAX_HEIGHT_PERCENT);

    let mut config = DropTermConfig {
        height_percent: 60,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.height_percent, 60);
}

#[test]
fn width_percent_is_clamped_into_range() {
    let mut config = DropTermConfig {
        width_percent: 0,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.width_percent, MIN_WIDTH_PERCENT);

    let mut config = DropTermConfig {
        width_percent: 255,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.width_percent, MAX_WIDTH_PERCENT);

    let mut config = DropTermConfig {
        width_percent: 60,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.width_percent, 60);
}

#[test]
fn opacity_is_clamped_to_100() {
    let config = DropTermConfig {
        opacity: 255,
        ..DropTermConfig::default()
    }
    .clamped();
    assert_eq!(config.opacity, 100);
}

#[test]
fn rail_widths_are_clamped_into_the_floor() {
    // The rails' width keys (rail-resize spec): a hand-edited or
    // stale file value may not sit a rail under the model's floor.
    // Floor only — no config-level ceiling exists, because the
    // ceiling is the window's room, a render-time fact the drag's
    // target math owns; a huge stored width rides the file whole.
    let mut config = DropTermConfig {
        panel_rail_width_px: 0,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.panel_rail_width_px, MIN_RAIL_WIDTH);

    let mut config = DropTermConfig {
        left_rail_width_px: 1,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.left_rail_width_px, MIN_RAIL_WIDTH);

    let mut config = DropTermConfig {
        panel_rail_width_px: 9999,
        left_rail_width_px: u32::MAX,
        ..DropTermConfig::default()
    };
    config = config.clamped();
    assert_eq!(config.panel_rail_width_px, 9999);
    assert_eq!(config.left_rail_width_px, u32::MAX);
}

// The Unix chain's pin (windows-boot, P46): `$SHELL` and `/bin/sh`
// are Unix answers; Windows's chain has its own table below.
#[cfg(not(target_os = "windows"))]
#[test]
fn shell_falls_back_to_env_then_bin_sh() {
    // The chain keeps only values whose program can exec today — a
    // dead configured or env shell skips to the next leg instead of
    // arming every spawn to fail. Every SHELL mutation lives in this
    // one test so the asserts stay sequenced (tests run in parallel
    // threads).
    let configured = DropTermConfig {
        shell: Some("/bin/sh".to_string()),
        ..DropTermConfig::default()
    };
    assert_eq!(configured.resolved_shell(), "/bin/sh");

    let dead_configured = DropTermConfig {
        shell: Some("/dropterm-not-a-real-shell".to_string()),
        ..DropTermConfig::default()
    };

    // SAFETY: single-threaded test, no other test reads/writes SHELL.
    unsafe {
        std::env::set_var("SHELL", "/bin/sh");
    }
    assert_eq!(DropTermConfig::default().resolved_shell(), "/bin/sh");
    assert_eq!(dead_configured.resolved_shell(), "/bin/sh");

    // SAFETY: single-threaded test, no other test reads/writes SHELL.
    unsafe {
        std::env::set_var("SHELL", "/dropterm-not-a-real-shell");
    }
    assert_eq!(dead_configured.resolved_shell(), "/bin/sh");

    // SAFETY: single-threaded test, no other test reads/writes SHELL.
    unsafe {
        std::env::remove_var("SHELL");
    }
    let no_env = DropTermConfig::default();
    assert_eq!(no_env.resolved_shell(), "/bin/sh");
}

#[test]
fn the_windows_shell_chain_prefers_the_configured_then_pwsh_then_powershell() {
    // P46's table, over the pure core: the configured shell when it
    // runs, else the first of `pwsh.exe` and `powershell.exe` on
    // PATH, else the literal `powershell.exe` — the chain always
    // names a shell. Each row names what PATH holds; the fixture's
    // `runnable` answers exactly that.
    fn holds<'a>(held: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |program: &str| held.contains(&program)
    }
    // Configured and found: the configured value answers as it is —
    // a path with either separator or a bare name.
    assert_eq!(
        windows_shell_chain(
            "/custom/shell.exe",
            &["pwsh.exe", "powershell.exe"],
            holds(&["/custom/shell.exe"]),
        ),
        "/custom/shell.exe"
    );
    // Configured and missing, pwsh.exe found: the first candidate.
    assert_eq!(
        windows_shell_chain(
            "stale.exe",
            &["pwsh.exe", "powershell.exe"],
            holds(&["pwsh.exe"]),
        ),
        "pwsh.exe"
    );
    // Nothing configured with pwsh.exe found.
    assert_eq!(
        windows_shell_chain("", &["pwsh.exe", "powershell.exe"], holds(&["pwsh.exe"])),
        "pwsh.exe"
    );
    // Only powershell.exe on PATH: the second candidate answers.
    assert_eq!(
        windows_shell_chain(
            "",
            &["pwsh.exe", "powershell.exe"],
            holds(&["powershell.exe"]),
        ),
        "powershell.exe"
    );
    // Neither: the literal, so the chain never comes up empty.
    assert_eq!(
        windows_shell_chain("", &["pwsh.exe", "powershell.exe"], holds(&[])),
        "powershell.exe"
    );
}

#[test]
fn a_configured_wsl_value_stays_whole_when_its_loader_runs() {
    // The keep-whole guard's table (windows-wsl): the value kept as
    // it is when the fixture's runnable holds the loader word, and
    // the chain's business again when it does not.
    fn holds<'a>(held: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |program: &str| held.contains(&program)
    }
    assert_eq!(
        windows_shell_chain(
            "wsl.exe -d Ubuntu",
            &["pwsh.exe", "powershell.exe"],
            holds(&["wsl.exe"]),
        ),
        "wsl.exe -d Ubuntu"
    );
    // No loader on the fixture path: the value falls to the chain.
    assert_eq!(
        windows_shell_chain(
            "wsl.exe -d Ubuntu",
            &["pwsh.exe", "powershell.exe"],
            holds(&["pwsh.exe"]),
        ),
        "pwsh.exe"
    );
}

#[test]
fn a_wsl_value_whose_grammar_refuses_falls_to_the_chain() {
    // `wsl.exe --user root` is not kept, whatever runs: the value
    // grammar's refusal is the chain's signal — the fixture holds no
    // candidate, so the fall lands on the literal.
    fn holds<'a>(held: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |program: &str| held.contains(&program)
    }
    assert_eq!(
        windows_shell_chain(
            "wsl.exe --user root",
            &["pwsh.exe", "powershell.exe"],
            holds(&["wsl.exe"]),
        ),
        "powershell.exe"
    );
}

/// One fixture for the keep-whole guard's real-`runnable` pin: a
/// scratch `wsl.exe` carrying the execute bit on Unix, its path
/// checked directly (never a `PATH` search).
fn wsl_loader_fixture() -> (TempDir, PathBuf) {
    let dir = TempDir::new("wsl-loader");
    let loader = dir.join("wsl.exe");
    std::fs::write(&loader, b"#!/bin/sh\n").expect("write the fixture loader");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(&loader, std::fs::Permissions::from_mode(0o755))
            .expect("the loader carries the execute bit");
    }
    (dir, loader)
}

#[test]
fn the_keep_whole_guard_holds_a_runnable_loader_and_falls_without_one() {
    // The Linux arm's own expression, over the real
    // `program_is_runnable`: the loader checked as the direct path
    // it is.
    let (dir, loader) = wsl_loader_fixture();
    let value = format!("{} -d Ubuntu", loader.display());
    assert_eq!(
        wsl_value_kept(&value, program_is_runnable),
        Some(value.clone())
    );
    // A loader this machine does not carry: the value falls to the
    // chain.
    let missing = format!(
        "{} -d Ubuntu",
        dir.join("missing").join("wsl.exe").display()
    );
    assert_eq!(wsl_value_kept(&missing, program_is_runnable), None);
    // The grammar's refusal stands even beside a runnable loader.
    let refused = format!("{} --user root", loader.display());
    assert_eq!(wsl_value_kept(&refused, program_is_runnable), None);
}

#[test]
fn program_is_runnable_checks_a_path_directly() {
    // `/bin/sh` is POSIX-guaranteed present and executable.
    assert!(program_is_runnable("/bin/sh"));
    assert!(!program_is_runnable("/dropterm-not-a-real-program"));
    // No program at all is never runnable — an exec of "" dies.
    assert!(!program_is_runnable(""));
}

// The execute bit, a file mode, is a Unix notion (windows-build, W8).
#[cfg(unix)]
#[test]
fn program_is_runnable_requires_an_execute_bit() {
    use std::os::unix::fs::PermissionsExt;

    let path = std::env::temp_dir().join(format!(
        "dropterm-runnable-execute-bit-{}",
        std::process::id()
    ));
    std::fs::write(&path, b"#!/bin/sh\n").expect("write the test program");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
        .expect("drop the exec bit");
    assert!(!program_is_runnable(
        path.to_str().expect("utf-8 temp path")
    ));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("set the exec bit");
    assert!(program_is_runnable(path.to_str().expect("utf-8 temp path")));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn program_is_runnable_scans_path_for_bare_names() {
    assert!(program_is_runnable("sh"));
    assert!(!program_is_runnable("dropterm-not-a-real-program"));
}

/// One fixture for the `program_is_runnable_with` pins: a search path
/// holding a missing directory and then a `bin` with `tool.exe` at
/// 0755 and `tool.txt` at 0644. Returns the scratch directory (held
/// for its cleanup), `bin`, and the path.
fn runnable_fixture() -> (TempDir, PathBuf, std::ffi::OsString) {
    let dir = TempDir::new("runnable");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("create the fixture's bin");
    std::fs::write(bin.join("tool.exe"), b"#!/bin/sh\n").expect("write the fixture program");
    std::fs::write(bin.join("tool.txt"), b"notes\n").expect("write the fixture data file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(bin.join("tool.exe"), std::fs::Permissions::from_mode(0o755))
            .expect("the program carries the execute bit");
        std::fs::set_permissions(bin.join("tool.txt"), std::fs::Permissions::from_mode(0o644))
            .expect("the data file carries none");
    }
    let path = std::env::join_paths([dir.join("missing"), bin.clone()])
        .expect("the fixture's search path joins");
    (dir, bin, path)
}

#[test]
fn a_bare_name_resolves_through_the_search_path() {
    let (_dir, _bin, path) = runnable_fixture();
    let path = Some(path.as_os_str());
    // Found under the second directory, as itself.
    assert!(program_is_runnable_with("tool.exe", path, &[".exe"]));
    // The stem alone is found through the listed extension.
    assert!(program_is_runnable_with("tool", path, &[".exe"]));
    // The missing directory contributes nothing, and no directory
    // holds this name.
    assert!(!program_is_runnable_with(
        "dropterm-not-a-real-program",
        path,
        &[".exe"]
    ));
    // No search path at all finds nothing.
    assert!(!program_is_runnable_with("tool.exe", None, &[".exe"]));
}

#[test]
fn a_listed_extension_is_found_and_a_data_file_is_not() {
    let (_dir, _bin, path) = runnable_fixture();
    let path = Some(path.as_os_str());
    assert!(program_is_runnable_with("tool", path, &[".exe"]));
    // The data file is no program: neither as itself nor with the
    // extension appended to it.
    assert!(!program_is_runnable_with("tool.txt", path, &[".exe"]));
    // An extension nobody listed is not reached.
    assert!(!program_is_runnable_with("tool", path, &[".cmd"]));
}

#[test]
fn a_slash_spelled_path_is_checked_directly() {
    let (_dir, bin, path) = runnable_fixture();
    let exe = bin.join("tool.exe");
    let exe = exe.to_str().expect("utf-8 fixture path");
    // As the path it is, with no search path behind it.
    assert!(program_is_runnable_with(exe, None, &[".exe"]));
    // Never walked: a path-spelled name is not looked up under the
    // directories, though one of them holds `tool.exe`.
    assert!(!program_is_runnable_with(
        "/nowhere/tool.exe",
        Some(path.as_os_str()),
        &[".exe"]
    ));
}

#[cfg(unix)]
#[test]
fn a_backslash_is_an_ordinary_letter_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, bin, path) = runnable_fixture();
    // A file so named: on Unix the backslash is a letter in its name.
    let named = bin.join(r"bin\tool.exe");
    std::fs::write(&named, b"#!/bin/sh\n").expect("write the backslash-named program");
    std::fs::set_permissions(&named, std::fs::Permissions::from_mode(0o755))
        .expect("the program carries the execute bit");
    // `bin\tool.exe` is a bare name here: looked for under each
    // directory, and found.
    assert!(program_is_runnable_with(
        r"bin\tool.exe",
        Some(path.as_os_str()),
        &[]
    ));
    // No directory holding one contributes nothing.
    assert!(!program_is_runnable_with(
        r"missing\tool.exe",
        Some(path.as_os_str()),
        &[]
    ));
}

#[cfg(target_os = "windows")]
#[test]
fn a_backslash_spells_a_path_on_windows() {
    let (_dir, bin, path) = runnable_fixture();
    // Checked as the path it is, with no search path behind it; the
    // listed extension spells its case, the file spells the other.
    assert!(program_is_runnable_with(
        &format!("{}\\tool.exe", bin.display()),
        None,
        &[".EXE"]
    ));
    // Never walked, though a directory on the path holds `tool.exe`.
    assert!(!program_is_runnable_with(
        r"C:\nowhere\tool.exe",
        Some(path.as_os_str()),
        &[".EXE"]
    ));
}

#[test]
fn missing_respect_panel_key_loads_as_true() {
    // A settings section from a version that did not yet write
    // `respect_panel`: keys the file lists load, keys it lacks
    // stay at their default (`#[serde(default)]` backfills) — the
    // first missing-key pin, every later one its twin.
    let dir = TempDir::new("missing-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.respect_panel);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn respect_panel_key_on_disk_is_honored() {
    // Control for `missing_respect_panel_key_loads_as_true`: the same
    // read path honors a key that does exist, so the leniency result
    // above cannot be a vacuous pass — the default is `true`, so
    // `false` on disk is what must come back.
    let dir = TempDir::new("present-key");
    save_sections(
        &dir,
        &DropTermConfig {
            respect_panel: false,
            ..DropTermConfig::default()
        },
    );

    let loaded = load_config(&dir);
    assert!(!loaded.respect_panel);
}

#[test]
fn input_defaults_to_native_all_on_comfortable() {
    // The rich-input rulings (intake 2026-11-25): a fresh config
    // keeps the bare shell (`native` — no v1, no regression), every
    // overlay surface ships on, and the menu rows render comfortable
    // — `compact_rows` is the density switch, off by default.
    let config = DropTermConfig::default();
    assert_eq!(config.input_mode, InputMode::Native);
    assert!(config.input_ghost);
    assert!(config.input_menu);
    assert!(config.input_auto_popup);
    assert!(config.input_descriptions);
    assert!(config.input_badges);
    assert!(config.input_icons);
    assert!(config.input_argument_hint);
    assert!(!config.input_compact_rows);
}

#[test]
fn the_culled_autosuggestions_keys_never_serialize() {
    // The cull (rich-input OQ-1, no migration — owner ruling: no v1,
    // no regression): the three superseded keys are gone from the
    // settings section's shape outright, their roles living under the
    // decoupled `input_*` names.
    let text = ron::to_string(&DropTermConfig::default()).expect("serialize");
    assert!(!text.contains("autosuggestions_enabled"));
    assert!(!text.contains("autosuggestions_menu_enabled"));
    assert!(!text.contains("autosuggestions_menu_auto"));
}

#[test]
fn a_stale_autosuggestions_line_keeps_loading_and_is_ignored() {
    // The cull's read side: a file from the old world still carrying
    // the retired lines loads — serde's unknown-field leniency, the
    // SW6 drawer-key precedent — and the retired values steer
    // nothing: the new keys answer their own defaults.
    let dir = TempDir::new("stale-autosuggest-lines");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(height_percent: 70, autosuggestions_enabled: false, autosuggestions_menu_enabled: false, autosuggestions_menu_auto: false)",
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert!(loaded.input_ghost);
    assert!(loaded.input_menu);
    assert!(loaded.input_auto_popup);
}

#[test]
fn the_retired_input_keys_never_serialize() {
    // The strip's dock and the highlight left with the editor
    // (suggest-overlay SO-9): neither key is in the settings
    // section's shape, the cull's own precedent above.
    let text = ron::to_string(&DropTermConfig::default()).expect("serialize");
    assert!(
        !text.contains("input_position"),
        "the strip's dock serializes nowhere: {text}"
    );
    assert!(
        !text.contains("input_highlight"),
        "the highlight serializes nowhere: {text}"
    );
    assert!(
        text.contains("input_mode"),
        "the control: the mode's own key stands"
    );
}

#[test]
fn a_stale_input_dock_or_highlight_line_keeps_loading_and_other_keys_apply() {
    // The removal's migration story (the dock-presence precedent): a
    // config written by a version that had the two keys still carries
    // them. The section has no `deny_unknown_fields`, so serde ignores
    // the unknown keys, the file loads clean (no quarantine — only
    // unparseable sections move aside), and every surviving key
    // applies.
    let dir = TempDir::new("stale-input-keys");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(height_percent: 70, input_position: Top, input_highlight: false, input_mode: Rich, opacity: 55)",
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert_eq!(loaded.opacity, 55);
    assert_eq!(loaded.input_mode, InputMode::Rich);
    assert!(
        loaded.input_ghost,
        "the surviving keys answer their own values"
    );
    assert!(
        dir.join(store::SETTINGS_FILE).exists(),
        "the stale-key file loads, it is not quarantined"
    );
    assert!(!dir.join("config.ron.bak").exists());
}

#[test]
fn an_all_off_input_config_round_trips_through_the_store() {
    // The decoupled keys persist: the mode, every surface's kill
    // switch, and the density flip survive a
    // write→load cycle (the control for the default-on pin: a
    // present off value is honored, not defaulted over).
    let dir = TempDir::new("input-all-off");
    let stored = DropTermConfig {
        input_mode: InputMode::Rich,
        input_ghost: false,
        input_menu: false,
        input_auto_popup: false,
        input_descriptions: false,
        input_badges: false,
        input_icons: false,
        input_argument_hint: false,
        input_compact_rows: true,
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
}

#[test]
fn missing_gnome_extension_asked_key_loads_as_false() {
    // A settings section from a version before the GNOME Shell
    // extension ask (gnome-extension F9): no `gnome_extension_asked`
    // key. The section's `#[serde(default)]` backfills `false`, so an
    // older config is asked, once, exactly as a fresh one is.
    let dir = TempDir::new("missing-gnome-extension-asked");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(!loaded.gnome_extension_asked);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn onboarding_autocomplete_settled_defaults_to_false() {
    // The suggestions page ships unasked (onboarding-autocomplete R6,
    // 2026-11-29): the flag starts `false`, so every existing user is
    // offered the page once, exactly as a fresh identity is.
    assert!(!DropTermConfig::default().onboarding_autocomplete_settled);
}

#[test]
fn missing_onboarding_autocomplete_settled_key_loads_as_false() {
    // A settings section from a version before the suggestions page
    // (onboarding-autocomplete R6): no `onboarding_autocomplete_settled`
    // key. The section's `#[serde(default)]` backfills `false`, so an
    // older config is offered the page once, exactly as a fresh one is.
    let dir = TempDir::new("missing-onboarding-autocomplete-settled");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(!loaded.onboarding_autocomplete_settled);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn a_file_carrying_onboarding_autocomplete_settled_true_loads_true() {
    // The answer persists (onboarding-autocomplete R6): a config whose
    // flag reads `true` loads `true`, so a settled page never opens
    // again at a cold boot.
    let dir = TempDir::new("carrying-onboarding-autocomplete-settled");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(onboarding_autocomplete_settled: true)",
    );

    let loaded = load_config(&dir);
    assert!(loaded.onboarding_autocomplete_settled);
}

#[test]
fn start_at_login_defaults_to_false_and_a_missing_key_loads_false() {
    // The login entry ships off (windows-hotkey P58): the flag
    // starts `false`, so nothing runs at sign-in until the wizard's
    // **Start with Windows** page or the General page's Dropdown switch
    // writes it, and a settings section from a version before the
    // key backfills `false` through the same missing-key leniency
    // the other flags pin.
    assert!(!DropTermConfig::default().start_at_login);
    let dir = TempDir::new("missing-start-at-login");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(!loaded.start_at_login);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn start_at_login_round_trips_through_the_config_store() {
    // The key is the user's own bool, so the store carries it
    // verbatim: a config whose flag reads `true` loads `true` (the
    // wizard's on answer), and the shipped default survives a
    // serialize-and-load round trip untouched.
    let dir = TempDir::new("start-at-login-store-round-trip");
    write_section(&dir, store::SETTINGS_FILE, "(start_at_login: true)");

    let loaded = load_config(&dir);
    assert!(loaded.start_at_login);

    // The whole default config survives the store's serde
    // untouched: serialized whole, loaded back whole, the flag
    // still reading its default (the review's strengthening - a
    // bare bool's round trip proves nothing about the store).
    let default = DropTermConfig::default();
    let serialized = ron::to_string(&default).expect("serialize the default config");
    let deserialized: DropTermConfig =
        ron::from_str(&serialized).expect("deserialize the default config");
    assert!(!deserialized.start_at_login);
}

#[test]
fn onboarding_plugins_settled_defaults_to_false() {
    // The plugins page ships unanswered (onboarding-plugins R2 and
    // R5, 2026-12-01): the flag starts `false`, so every existing
    // user is offered the page once, exactly as a fresh identity is.
    assert!(!DropTermConfig::default().onboarding_plugins_settled);
}

#[test]
fn missing_onboarding_plugins_settled_key_loads_as_false() {
    // A settings section from a version before the plugins page
    // (onboarding-plugins R5): no `onboarding_plugins_settled` key.
    // The struct's `#[serde(default)]` backfills `false`, so an
    // older config is offered the page once, exactly as a fresh one
    // is.
    let dir = TempDir::new("missing-onboarding-plugins-settled");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(!loaded.onboarding_plugins_settled);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn a_file_carrying_onboarding_plugins_settled_true_loads_true() {
    // The answer persists (onboarding-plugins R5): a config whose
    // flag reads `true` loads `true`, so a settled page never opens
    // again at a cold boot.
    let dir = TempDir::new("carrying-onboarding-plugins-settled");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(onboarding_plugins_settled: true)",
    );

    let loaded = load_config(&dir);
    assert!(loaded.onboarding_plugins_settled);
}

#[test]
fn shell_integration_defaults_on() {
    // The integration ships injected (shell-integration spec, the
    // map row's ruling): every spawned bash/zsh/fish reports the
    // prompt marks, exit codes, and cwd with no user configuration.
    assert!(DropTermConfig::default().shell_integration);
}

#[test]
fn a_disabled_shell_integration_config_round_trips_through_the_store() {
    // The kill-switch persists (the control for the default-on pin:
    // a present `false` is honored, not defaulted over) — off means
    // no materialization, no argv/env change, byte-identical spawns.
    let dir = TempDir::new("shell-integration-off");
    let stored = DropTermConfig {
        shell_integration: false,
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
    assert!(!loaded.shell_integration);
}

#[test]
fn missing_shell_integration_key_loads_as_true() {
    // A settings section from before the integration (every config
    // today): the whole-struct `#[serde(default)]` backfills `true`,
    // so existing installs gain the integration, never a silently
    // off key (the additive-load contract).
    let dir = TempDir::new("missing-shell-integration");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.shell_integration);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn theme_preference_defaults_to_system() {
    // The default is Follow system — a fresh config never issues
    // a theme override.
    assert_eq!(
        DropTermConfig::default().theme_preference,
        ThemePreference::System
    );
}

#[test]
fn theme_preference_serde_round_trips_all_variants() {
    // The enum must survive the serde path cosmic-config uses for
    // key values; every variant, not just the default.
    for variant in [
        ThemePreference::System,
        ThemePreference::Dark,
        ThemePreference::Light,
    ] {
        let serialized = ron::to_string(&variant).expect("serialize ThemePreference");
        let deserialized: ThemePreference =
            ron::from_str(&serialized).expect("deserialize ThemePreference");
        assert_eq!(deserialized, variant);
    }
}

#[test]
fn missing_theme_preference_key_loads_as_system() {
    // A settings section from a version that did not yet write
    // `theme_preference` loads as `System` through the same
    // missing-key leniency pinned for `respect_panel` — the
    // key list is additive.
    let dir = TempDir::new("missing-theme-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert_eq!(loaded.theme_preference, ThemePreference::System);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn theme_preference_key_on_disk_is_honored() {
    // Control for `missing_theme_preference_key_loads_as_system`:
    // the same read path honors a key that does exist, so the
    // leniency result above cannot be a vacuous pass.
    let dir = TempDir::new("present-theme-key");
    save_sections(
        &dir,
        &DropTermConfig {
            theme_preference: ThemePreference::Dark,
            ..DropTermConfig::default()
        },
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.theme_preference, ThemePreference::Dark);
}

/// Every serialized config key across the store's three section
/// files — settings, profiles, keybinds — must appear in
/// `docs/docs/configuration.md`: the docs-as-code drift gate, an
/// undocumented key failing `just check`. The key set is
/// enumerated through serde itself (no hand-kept list to drift),
/// and the backticked form is required so a bare word elsewhere in
/// the prose cannot satisfy the check.
fn serialized_section_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for value in [
        serde_json::to_value(DropTermConfig::default()).expect("settings section serializes"),
        serde_json::to_value(ProfilesSection::default()).expect("profiles section serializes"),
        serde_json::to_value(KeybindsSection::default()).expect("keybinds section serializes"),
    ] {
        keys.extend(value.as_object().expect("a section map").keys().cloned());
    }
    keys
}

/// The three sections' serialized defaults, the second gate's
/// enumeration.
fn serialized_default_sections() -> Vec<serde_json::Map<String, serde_json::Value>> {
    [
        serde_json::to_value(DropTermConfig::default()).expect("settings section serializes"),
        serde_json::to_value(ProfilesSection::default()).expect("profiles section serializes"),
        serde_json::to_value(KeybindsSection::default()).expect("keybinds section serializes"),
    ]
    .into_iter()
    .map(|value| value.as_object().expect("a section map").clone())
    .collect()
}

#[test]
fn every_config_key_is_documented() {
    let keys = serialized_section_keys();
    assert!(!keys.is_empty(), "key enumeration came back empty");

    let docs = include_str!("../../../../docs/docs/configuration.md");
    for key in keys {
        assert!(
            docs.contains(&format!("`{key}`")),
            "config key `{key}` is not documented in docs/docs/configuration.md"
        );
    }
}

#[test]
fn the_default_font_is_per_os() {
    // SPEC macos-parity decision 2's pin, both sides: the default
    // config carries the platform's stock terminal font — Menlo on
    // macOS (present on every stock install), Noto Sans Mono on
    // Linux — while a user-set `font_name` is honored identically
    // everywhere (the load tests' own territory) and an unheld name
    // still falls back through the renderer either way.
    #[cfg(target_os = "macos")]
    let expected = "Menlo";
    #[cfg(target_os = "windows")]
    let expected = "Consolas";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let expected = "Noto Sans Mono";
    assert_eq!(DropTermConfig::default().font_name, expected);
}

#[test]
fn hotkey_defaults_to_the_documented_chord() {
    // macos-hotkey decision 2's pin, P60's per-system arms: Ctrl+`
    // on Windows, Alt+Space on the Mac and elsewhere (inertness is
    // the registration shell's property, not the value's), and the
    // default is always a spec the parser accepts — a broken
    // default would leave the summon keyless.
    #[cfg(target_os = "windows")]
    let expected = "Ctrl+`";
    #[cfg(target_os = "macos")]
    let expected = "Alt+Space";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let expected = "Alt+Space";
    assert_eq!(DropTermConfig::default().hotkey, expected);
    assert_eq!(DEFAULT_HOTKEY, expected);
    crate::core::hotkey::parse_hotkey(DEFAULT_HOTKEY).expect("the shipped default must parse");
}

#[test]
fn the_windows_default_hotkey_round_trips_through_the_config() {
    // P60's pin: the Windows arm's chord round-trips. The parser
    // half reads the literal everywhere (green since the Backquote
    // key, task 1); the config half is Windows-only and its first
    // run is the Windows job (Checkpoint A) — before P60 the
    // shipped default was Alt+Space on every OS, so that half fails
    // against the pre-P60 tree and no Linux run can reach it.
    let parsed = crate::core::hotkey::parse_hotkey("Ctrl+`").expect("the Windows default parses");
    assert_eq!(parsed.to_string(), "Ctrl+`");
    #[cfg(target_os = "windows")]
    {
        let default = DropTermConfig::default().hotkey;
        assert_eq!(default, "Ctrl+`");
        let through = crate::core::hotkey::parse_hotkey(&default)
            .expect("the shipped Windows default parses");
        assert_eq!(through.to_string(), default);
    }
}

#[test]
fn hotkey_round_trips_through_the_store_serde() {
    // The key's value is the user's raw string (the parser runs at
    // use, not at load), so the serde path must carry it verbatim.
    for spec in ["Alt+Space", "Ctrl+Shift+T", "Super+F3"] {
        let serialized = ron::to_string(&spec).expect("serialize the string");
        let deserialized: String = ron::from_str(&serialized).expect("deserialize the string");
        assert_eq!(deserialized, spec);
    }
}

#[test]
fn missing_hotkey_key_loads_as_the_default() {
    // A settings section from a version that did not yet write
    // `hotkey` loads as the default through the same missing-key
    // leniency pinned for `tab_position` — the key list is additive.
    let dir = TempDir::new("missing-hotkey-key");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert_eq!(loaded.hotkey, DEFAULT_HOTKEY);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

/// The pristine-config sample in docs/docs/configuration.md is drift-gated
/// the same way: every serialized key across the three sections must
/// appear in the "The default config directory" section, and every
/// scalar default must ride its key's row as the exact file content
/// the docs claim (enums bare, genuine strings quoted, numbers and
/// bools literal). Keys whose default is unset (`None`) or an empty
/// container belong to the section's no-file list instead — presence
/// there satisfies the row lookup. A default changed in code fails
/// here until the sample follows; the sample can never drift from
/// the structs.
#[test]
fn every_config_keys_default_is_sampled() {
    let sections = serialized_default_sections();
    assert!(!sections.is_empty(), "default enumeration came back empty");

    let docs = include_str!("../../../../docs/docs/configuration.md");
    let (_, rest) = docs
        .split_once("## The default config directory")
        .expect("docs/docs/configuration.md carries the default-config sample section");
    let section = rest
        .split_once("\n## ")
        .map_or(rest, |(section, _)| section);

    for defaults in &sections {
        for (key, default) in defaults {
            let row = section
            .lines()
            .find(|line| line.contains(&format!("`{key}`")))
            .unwrap_or_else(|| {
                panic!(
                    "config key `{key}` is missing from the default-config sample in docs/docs/configuration.md"
                )
            });
            let literal = match default {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Bool(_) | serde_json::Value::Number(_) => default.to_string(),
                serde_json::Value::Null => continue,
                serde_json::Value::Array(items) if items.is_empty() => continue,
                serde_json::Value::Object(map) if map.is_empty() => continue,
                other => panic!("config key `{key}` has an unsupported sample default: {other}"),
            };
            assert!(
                row.contains(&literal),
                "the sample row for `{key}` must carry its default `{literal}`"
            );
        }
    }
}

#[test]
fn missing_autosuggestions_paths_key_loads_as_true() {
    // A config from a version before path completion: no
    // `autosuggestions_paths_enabled` key. The section's
    // `#[serde(default)]` backfills from the struct Default —
    // `true` — so pre-existing configs see path completion, not a
    // silently-off key.
    let dir = TempDir::new("missing-paths");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.autosuggestions_paths_enabled);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn panel_rail_sections_loads_absent_as_all_and_present_as_the_list() {
    // Absent (the default): `None` — every standing section shows, the
    // views in registration order, then the channels in creation order.
    let dir = TempDir::new("rail-sections-absent");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");
    let absent = load_config(&dir);
    assert_eq!(absent.panel_rail_sections, None);
    // Present: exactly the listed addresses, order preserved — a view
    // by its id, a channel by `plugin-id/name`, the two kinds
    // interleaved as listed.
    let dir = TempDir::new("rail-sections-present");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        r#"(panel_rail_sections: Some(["ops-helpers/build", "tasks", "ops-helpers/test"]))"#,
    );
    let present = load_config(&dir);
    assert_eq!(
        present.panel_rail_sections,
        Some(vec![
            "ops-helpers/build".to_owned(),
            "tasks".to_owned(),
            "ops-helpers/test".to_owned(),
        ])
    );
    // An explicitly empty list is a valid state: the rail stands and
    // shows no section.
    let dir = TempDir::new("rail-sections-empty");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        "(panel_rail_sections: Some([]))",
    );
    assert_eq!(load_config(&dir).panel_rail_sections, Some(Vec::new()));
}

#[test]
fn context_menu_rows_loads_absent_as_none_and_present_as_the_list() {
    // Absent (the default): `None` - every plugin menu row whose
    // `when` holds shows, in the plugins' own order.
    let dir = TempDir::new("menu-rows-absent");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");
    assert_eq!(load_config(&dir).context_menu_rows, None);
    // Present: exactly the listed addresses, order preserved.
    let dir = TempDir::new("menu-rows-present");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        r#"(context_menu_rows: Some(["case-helpers/upper", "ops/search"]))"#,
    );
    assert_eq!(
        load_config(&dir).context_menu_rows,
        Some(vec![
            "case-helpers/upper".to_owned(),
            "ops/search".to_owned()
        ])
    );
    // An explicitly empty list is a valid state: no plugin row shows
    // and the menu is DropTerm's own.
    let dir = TempDir::new("menu-rows-empty");
    write_section(&dir, store::SETTINGS_FILE, "(context_menu_rows: Some([]))");
    assert_eq!(load_config(&dir).context_menu_rows, Some(Vec::new()));
}

#[test]
fn left_rail_keys_load_absent_as_their_defaults_and_present_as_written() {
    // Absent (the default): the left rail's gate is off and its list
    // is unset - the right rail pair's semantics, one rail over.
    let dir = TempDir::new("left-rail-absent");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");
    let absent = load_config(&dir);
    assert!(!absent.left_rail_enabled);
    assert_eq!(absent.left_rail_sections, None);
    // Present: the gate as written, and exactly the listed view ids,
    // order preserved. No channel stands on the left, so every entry
    // is a view id.
    let dir = TempDir::new("left-rail-present");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        r#"(left_rail_enabled: true, left_rail_sections: Some(["notes", "ghost"]))"#,
    );
    let present = load_config(&dir);
    assert!(present.left_rail_enabled);
    assert_eq!(
        present.left_rail_sections,
        Some(vec!["notes".to_owned(), "ghost".to_owned()])
    );
    // An explicitly empty list is a valid state: the rail stands and
    // shows no section.
    let dir = TempDir::new("left-rail-empty");
    write_section(&dir, store::SETTINGS_FILE, "(left_rail_sections: Some([]))");
    assert_eq!(load_config(&dir).left_rail_sections, Some(Vec::new()));
}

#[test]
fn a_disabled_paths_toggle_round_trips_through_the_config_store() {
    // The off state persists — history-only behavior stays across a
    // write→load cycle (a present `false` key is honored, not
    // defaulted over).
    let dir = TempDir::new("paths-off");
    let stored = DropTermConfig {
        autosuggestions_paths_enabled: false,
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
    assert!(!loaded.autosuggestions_paths_enabled);
}

#[test]
fn missing_autosuggestions_commands_key_loads_as_true() {
    // A config from a version before command-name completion: no
    // `autosuggestions_commands_enabled` key. The section's
    // `#[serde(default)]` backfills from the struct Default —
    // `true` — so pre-existing configs see command completion, not
    // a silently-off key.
    let dir = TempDir::new("missing-commands");
    write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

    let loaded = load_config(&dir);
    assert!(loaded.autosuggestions_commands_enabled);
    // The file is live, not ignored: the written key comes back.
    assert_eq!(loaded.height_percent, 70);
}

#[test]
fn a_disabled_commands_toggle_round_trips_through_the_config_store() {
    // The off state persists — history-only behavior stays across a
    // write→load cycle (a present `false` key is honored, not
    // defaulted over).
    let dir = TempDir::new("commands-off");
    let stored = DropTermConfig {
        autosuggestions_commands_enabled: false,
        ..DropTermConfig::default()
    };
    save_sections(&dir, &stored);

    let loaded = load_config(&dir);
    assert_eq!(loaded, stored);
    assert!(!loaded.autosuggestions_commands_enabled);
}

// The band keys' retirement (panel-bands PB18 and PB19): the chips
// band and the strip answer to no key. These hold the twenty-two gone:
// old files keep loading, the keys are no config field, and the docs
// page no longer names them.

/// One retired key's config-file spelling, from its two halves so
/// this file never spells a name contiguously.
fn split_key(prefix: &str, suffix: &str) -> String {
    [prefix, suffix].concat()
}

/// The twenty-two keys the bands retired, assembled the split way:
/// the status band's eighteen (its gate, its fourteen `show` rows,
/// the script segments' list, the border, and the activity mark) and
/// the strip's four (the position, the title mode, the row floor, and
/// the border).
fn retired_band_keys() -> Vec<String> {
    let mut keys = vec![split_key("status_bar_", "enabled")];
    for segment in [
        "process",
        "path",
        "branch",
        "profile",
        "grid",
        "tab",
        "zoom",
        "clock",
        "duration",
        "exit_status",
        "progress",
        "program_status",
        "scrollback",
    ] {
        keys.push(split_key("status_bar_show_", segment));
    }
    keys.push(split_key("status_bar_show_", "script_progress"));
    keys.push(split_key("status_script", "_segments"));
    keys.push(split_key("status_bar_", "border"));
    keys.push(split_key("status_bar_", "activity_mark"));
    keys.push(split_key("tab_", "position"));
    keys.push(split_key("tab_title_", "mode"));
    keys.push(split_key("tab_bar_min_", "tabs"));
    keys.push(split_key("tab_bar_", "border"));
    keys
}

/// A config written by a version that had a band key still loads: the
/// section has no `deny_unknown_fields`, so the retired key is
/// ignored, the file loads clean (no quarantine), and every surviving
/// key applies. Ignored means ignored: the key is no field of the
/// config, so it can never come back off. One pin per family, the
/// status band's gate here and the strip's position in its twin.
#[test]
fn a_config_ron_carrying_a_retired_status_key_still_loads_and_ignores_it() {
    let dir = TempDir::new("stale-status-key");
    let stale = split_key("status_bar_", "enabled");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        &format!("(height_percent: 70, {stale}: false, opacity: 55)"),
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert_eq!(loaded.opacity, 55);
    assert!(
        dir.join(store::SETTINGS_FILE).exists(),
        "the stale-key file loads, it is not quarantined"
    );
    assert!(!dir.join("config.ron.bak").exists());
    let keys = serialized_section_keys();
    assert!(
        !keys.contains(&stale),
        "the retired key is no config field: {keys:?}"
    );
}

/// The strip's family: a file carrying the strip's old position still
/// loads, and the key is no field of the config.
#[test]
fn a_config_ron_carrying_a_retired_tab_key_still_loads_and_ignores_it() {
    let dir = TempDir::new("stale-tab-key");
    let stale = split_key("tab_", "position");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        &format!("(height_percent: 70, {stale}: Top, opacity: 55)"),
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert_eq!(loaded.opacity, 55);
    assert!(
        dir.join(store::SETTINGS_FILE).exists(),
        "the stale-key file loads, it is not quarantined"
    );
    assert!(!dir.join("config.ron.bak").exists());
    let keys = serialized_section_keys();
    assert!(
        !keys.contains(&stale),
        "the retired key is no config field: {keys:?}"
    );
}

/// The twenty-two band keys are absent: no field of any serialized
/// section, and no row of the configuration page.
#[test]
fn the_retired_band_keys_are_absent_from_the_config_and_its_page() {
    let keys = serialized_section_keys();
    let docs = include_str!("../../../../docs/docs/configuration.md");
    assert_eq!(retired_band_keys().len(), 22, "eighteen and four");
    for retired in retired_band_keys() {
        assert!(
            !keys.contains(&retired),
            "{retired} is still a config field: {keys:?}"
        );
        assert!(
            !docs.contains(&retired),
            "{retired} is still named in docs/docs/configuration.md"
        );
    }
}

// The dock-presence removal's two pins (dock-presence-removal
// spec): the mechanism — config key, settings row, the 1×1 anchor
// toplevel, the tick's sync — is gone whole, and these hold it
// gone: old files keep loading, and the identifiers never creep
// back into the source.

/// The config-file spelling of the removed presence key, split so
/// this file never spells it contiguously — the drift gate below
/// walks this file like any other source.
fn stale_dock_key() -> String {
    ["show_in", "_dock"].concat()
}

/// Every identifier of the removed mechanism, both spellings,
/// assembled the same split way.
fn removed_presence_identifiers() -> [String; 6] {
    [
        stale_dock_key(),
        ["Show", "InDock"].concat(),
        ["Dock", "Anchor"].concat(),
        ["anchor", "_action"].concat(),
        ["sync_dock", "_anchor"].concat(),
        ["dock", "_anchor"].concat(),
    ]
}

#[test]
fn a_stale_dock_presence_key_still_loads_and_other_keys_apply() {
    // The removal's migration story: a config written by a version
    // that had the presence key still carries it. The section has
    // no `deny_unknown_fields`, so serde ignores the unknown key,
    // the file loads clean (no quarantine — only unparseable
    // sections move aside), and every surviving key applies.
    let dir = TempDir::new("stale-presence-key");
    let stale = stale_dock_key();
    write_section(
        &dir,
        store::SETTINGS_FILE,
        &format!("(height_percent: 70, {stale}: true, opacity: 55)"),
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert_eq!(loaded.opacity, 55);
    assert!(
        dir.join(store::SETTINGS_FILE).exists(),
        "the stale-key file loads, it is not quarantined"
    );
    assert!(!dir.join("config.ron.bak").exists());
}

/// README and every top-level page under `docs/`, read at run time
/// so a page is covered the day it lands. `releases.md` is left out:
/// release notes are history, not a description of the build.
fn user_doc_pages() -> Vec<(String, String)> {
    let docs = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs"));
    let mut pages = vec![(
        "README.md".to_string(),
        include_str!("../../../../README.md").to_string(),
    )];
    for entry in std::fs::read_dir(docs).expect("the docs directory") {
        let path = entry.expect("a docs entry").path();
        let is_page = path.extension().is_some_and(|ext| ext == "md")
            && path.file_name().is_some_and(|name| name != "releases.md");
        if is_page {
            let name = path.file_name().expect("a page has a name");
            pages.push((
                format!("docs/{}", name.to_string_lossy()),
                std::fs::read_to_string(&path).expect("a docs page reads"),
            ));
        }
    }
    pages.sort();
    pages
}

#[test]
fn no_user_doc_names_the_retired_input() {
    // DropTerm's own input editor left (suggest-overlay): its two
    // keys, its strip, and the editor itself. No page that describes
    // the build may still name them, in any of the vocabularies the
    // docs used for it.
    const RETIRED: [&str; 6] = [
        "input_position",
        "input_highlight",
        "input strip",
        "dropterm's editor",
        "rich editor",
        "owned line",
    ];
    let mut offenders = Vec::new();
    for (page, text) in user_doc_pages() {
        let lower = text.to_lowercase();
        for retired in RETIRED {
            if lower.contains(retired) {
                offenders.push(format!("{page}: {retired:?}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a user doc still names the retired input: {offenders:#?}"
    );
}

/// The key count one documentation index advertises on its
/// Configuration line: "all N config keys".
fn advertised_key_count(text: &str, page: &str) -> usize {
    let line = text
        .lines()
        .find(|line| line.contains("config keys"))
        .unwrap_or_else(|| panic!("{page} advertises the config key count"));
    line.split("all ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{page}: no number before \"config keys\" in {line:?}"))
}

#[test]
fn the_documented_key_counts_match_the_serialized_keys() {
    // README and the docs index each advertise how many keys the
    // settings section carries. Both read the count serde enumerates
    // (suggest-overlay SO-12): the two had drifted apart by hand.
    let settings_keys = serialized_default_sections()[0].len();
    assert_eq!(
        advertised_key_count(include_str!("../../../../README.md"), "README.md"),
        settings_keys,
        "README.md's Configuration entry"
    );
    assert_eq!(
        advertised_key_count(
            include_str!("../../../../docs/docs/index.mdx"),
            "docs/docs/index.mdx"
        ),
        settings_keys,
        "docs/docs/index.mdx's Configuration entry"
    );
}

/// Every `.rs` file under this crate's `src/` as (`src/…` path,
/// text), sorted for deterministic failures — the drift gate's
/// enumeration.
fn crate_sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir)
            .expect("read the source dir")
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    walk(&crate_dir.join("src"), &mut found);
    found.sort();
    found
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("read the source file");
            let relative = path
                .strip_prefix(crate_dir)
                .expect("the walk stays under the crate dir");
            (relative.display().to_string(), text)
        })
        .collect()
}

#[test]
fn the_dock_presence_mechanism_stays_out_of_the_source() {
    // None of the removed mechanism's identifiers may reappear
    // anywhere under this crate's source — a partial
    // reintroduction (the key without its toplevel, say) fails
    // here rather than half-working.
    let sources = crate_sources();
    // Non-vacuous: the walk must cover the files that carried the
    // mechanism, or an emptied enumeration would pass for clean.
    for carrier in [
        "src/app_shell.rs",
        "src/core/settings.rs",
        "src/core/config.rs",
        "src/settings.rs",
    ] {
        assert!(
            sources.iter().any(|(path, _)| path == carrier),
            "{carrier} missing from the source walk"
        );
    }
    for (path, text) in &sources {
        for identifier in removed_presence_identifiers() {
            assert!(
                !text.contains(&identifier),
                "{path} spells `{identifier}` — the dock-presence mechanism is removed whole"
            );
        }
    }
}

// --- the Settings pairing's retirement (settings-popup spec, R5) ---

/// A file from a version that paired the Settings window with the
/// drop-down still carries the coexist key. The section has no
/// `deny_unknown_fields`, so serde ignores the unknown key, the file
/// loads clean (no quarantine), and every surviving key applies. (The
/// pin's own name stays clear of the key's spelling, since the source
/// gate below reads this file too.)
#[test]
fn a_stale_coexist_line_still_loads_and_other_keys_apply() {
    let dir = TempDir::new("stale-pairing-key");
    let stale = split_key("settings_", "coexist");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        &format!("(height_percent: 70, {stale}: true, opacity: 55)"),
    );

    let loaded = load_config(&dir);
    assert_eq!(loaded.height_percent, 70);
    assert_eq!(loaded.opacity, 55);
    assert!(
        dir.join(store::SETTINGS_FILE).exists(),
        "the stale-key file loads, it is not quarantined"
    );
    assert!(!dir.join("config.ron.bak").exists());
}

/// The pairing's key is gone from the settings section's shape
/// outright: the key existed only to let the window and the drop-down
/// stand together, and a popup needs none. The next write of any
/// setting saves the whole section, so a stale line leaves with it.
#[test]
fn the_retired_pairing_keys_never_serialize() {
    let text = ron::to_string(&DropTermConfig::default()).expect("serialize");
    assert!(
        !text.contains(&split_key("settings_", "coexist")),
        "the pairing's key serializes no more:\n{text}"
    );
}

/// No page that describes the build may name the pairing's key
/// (settings-popup spec, R5): it is gone from the config, and a user
/// doc naming it would offer a switch that is not there. `releases.md`
/// and the research records are history and records, not descriptions,
/// and stay out, as the input's gate keeps them out.
#[test]
fn no_user_doc_names_the_pairing_key() {
    let key = split_key("settings_", "coexist");
    let mut offenders = Vec::new();
    for (page, text) in user_doc_pages() {
        if text.to_lowercase().contains(&key) {
            offenders.push(page);
        }
    }
    assert!(
        offenders.is_empty(),
        "a user doc still names the pairing's key: {offenders:#?}"
    );
}

/// None of the removed pairing's identifiers may reappear anywhere
/// under this crate's source: a partial reintroduction (the key
/// without its switch, say) fails here rather than half-working. The
/// key context and the element id keep their hyphen, and are not on
/// the list.
#[test]
fn the_settings_pairing_stays_out_of_the_source() {
    let sources = crate_sources();
    for carrier in [
        "src/app_shell.rs",
        "src/core/settings.rs",
        "src/core/config.rs",
        "src/settings.rs",
        "src/executor.rs",
    ] {
        assert!(
            sources.iter().any(|(path, _)| path == carrier),
            "{carrier} missing from the source walk"
        );
    }
    let removed = [
        split_key("settings_", "coexist"),
        split_key("Settings", "Coexist"),
        split_key("Close", "SettingsWindow"),
        split_key("open_settings_", "window"),
        split_key("settings_", "window_closed"),
        // The handle's own name (criterion 1: no Settings window
        // exists): nothing legitimate spells it with an underscore;
        // the key context and the element id take a hyphen. Every
        // entry here spells its own underscore split, this file being
        // one of the sources the gate reads.
        split_key("settings_", "window"),
        split_key("hid_", "terminal"),
        split_key("terminal_", "effect"),
        split_key("Terminal", "Effect"),
        split_key("Close", "Cause"),
    ];
    for (path, text) in &sources {
        for identifier in &removed {
            assert!(
                !text.contains(identifier),
                "{path} spells `{identifier}` — the Settings pairing is removed whole"
            );
        }
    }
}

/// Criterion 1's other half (settings-popup spec, R1): the view opens
/// no window of its own. The shell's door is pinned where it stands;
/// the view's source names no window opening at all.
#[test]
fn the_settings_view_opens_no_window() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut files = vec![std::path::Path::new(&format!("{root}/settings.rs")).to_path_buf()];
    let entries = std::fs::read_dir(format!("{root}/settings")).expect("the settings directory");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "rs")
            && path.file_name().is_some_and(|n| n != "tests.rs")
        {
            files.push(path);
        }
    }
    let mut source = String::new();
    for file in &files {
        source.push_str(&std::fs::read_to_string(file).expect("the settings source"));
    }
    assert!(
        !source.contains("open_window("),
        "the Settings view must open no window:\n{} window openings named",
        source.matches("open_window(").count()
    );
}

/// The stale line leaves with the next write (settings-popup spec,
/// R5; criterion 8): a write saves the whole section, so a file that
/// loaded with the pairing's key no longer carries it once any
/// setting is saved, and every surviving value is as the file had it.
#[test]
fn the_next_write_drops_a_stale_pairing_line() {
    let dir = TempDir::new("stale-pairing-line-leaves");
    let stale = split_key("settings_", "coexist");
    write_section(
        &dir,
        store::SETTINGS_FILE,
        &format!("(height_percent: 70, {stale}: true, opacity: 55)"),
    );
    let mut loaded = load_config(&dir);
    assert!(
        std::fs::read_to_string(dir.join(store::SETTINGS_FILE))
            .expect("the stale file stands")
            .contains(&stale),
        "arranged: the file still carries the stale line before any write"
    );
    // The next write of any setting.
    loaded.opacity = 60;
    save_sections(&dir, &loaded);
    let saved =
        std::fs::read_to_string(dir.join(store::SETTINGS_FILE)).expect("the saved section stands");
    assert!(
        !saved.contains(&stale),
        "the stale line left with the write:\n{saved}"
    );
    let again = load_config(&dir);
    assert_eq!(again.height_percent, 70, "the untouched value stayed");
    assert_eq!(again.opacity, 60, "and the written one landed");
}

/// The `link_rules` key (link-rules Task 1), alone in a module so the
/// chunk's `just test link_rules` reaches exactly these.
mod link_rules {
    use super::*;

    /// A config from a version before the key: the section's
    /// `#[serde(default)]` backfills the empty list, so no rule
    /// stands until the user writes one.
    #[test]
    fn missing_link_rules_key_loads_as_an_empty_list() {
        let dir = TempDir::new("missing-link-rules");
        write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

        let loaded = load_config(&dir);
        assert!(loaded.link_rules.is_empty());
        // The file is live, not ignored: the written key comes back.
        assert_eq!(loaded.height_percent, 70);
    }

    /// The list survives a write→load cycle with equality: the spec's
    /// own two rules, a web address and a `dropterm://` one.
    #[test]
    fn link_rules_round_trips_through_the_store() {
        let dir = TempDir::new("link-rules-roundtrip");
        let stored = DropTermConfig {
            link_rules: vec![
                LinkRule {
                    name: "issue".to_owned(),
                    pattern: "#(\\d+)".to_owned(),
                    template: "https://github.com/l1br3-io/dropterm/issues/$1".to_owned(),
                },
                LinkRule {
                    name: "deploy-ticket".to_owned(),
                    pattern: "DEP-([0-9]+)".to_owned(),
                    template: "dropterm://agent.ticket?id=$1".to_owned(),
                },
            ],
            ..DropTermConfig::default()
        };
        save_sections(&dir, &stored);

        let loaded = load_config(&dir);
        assert_eq!(loaded, stored);
    }

    /// A pattern the regex engine will reject is data like any other:
    /// the config loads and the rule is kept whole, the good rule
    /// beside it too. Compiling is the engine's step, and a bad rule
    /// costs one warn line there, never the config.
    #[test]
    fn a_config_carrying_a_bad_rule_still_parses_and_keeps_it() {
        let dir = TempDir::new("link-rules-bad-pattern");
        write_section(
            &dir,
            store::SETTINGS_FILE,
            r##"(link_rules: [
                (
                    name: "broken",
                    pattern: "#(",
                    template: "https://example.org/$1",
                ),
                (
                    name: "issue",
                    pattern: "#(\\d+)",
                    template: "https://github.com/l1br3-io/dropterm/issues/$1",
                ),
            ])"##,
        );

        let loaded = load_config(&dir);
        assert_eq!(
            loaded.link_rules,
            vec![
                LinkRule {
                    name: "broken".to_owned(),
                    pattern: "#(".to_owned(),
                    template: "https://example.org/$1".to_owned(),
                },
                LinkRule {
                    name: "issue".to_owned(),
                    pattern: "#(\\d+)".to_owned(),
                    template: "https://github.com/l1br3-io/dropterm/issues/$1".to_owned(),
                },
            ],
            "a bad pattern is kept as data, and the good rule beside it"
        );
    }
}

/// The `outside_link_namespaces` key (scheme-registration Task 1),
/// alone in a module so the chunk's `just test outside_link_namespaces`
/// reaches exactly these.
mod outside_link_namespaces {
    use super::*;

    /// The gate at the outside door ships shut: nothing is listed, so
    /// no link another program sends runs until the user lists a name.
    #[test]
    fn outside_link_namespaces_defaults_to_empty() {
        assert!(DropTermConfig::default().outside_link_namespaces.is_empty());
    }

    /// A config from a version before the key: the section's
    /// `#[serde(default)]` backfills the empty list, and the file
    /// stays live.
    #[test]
    fn missing_outside_link_namespaces_key_loads_as_an_empty_list() {
        let dir = TempDir::new("missing-outside-namespaces");
        write_section(&dir, store::SETTINGS_FILE, "(height_percent: 70)");

        let loaded = load_config(&dir);
        assert!(loaded.outside_link_namespaces.is_empty());
        assert_eq!(loaded.height_percent, 70);
    }

    /// The list holds slugs or nothing: an entry with an uppercase
    /// letter, a dot, a space or no character at all is dropped at
    /// load, each at one `dropterm:` line, and the slugs beside them
    /// stand in their order. The rule is the grammar's own, the one
    /// `parse_action` holds a link to.
    #[test]
    fn an_outside_namespace_that_is_not_a_slug_is_dropped_at_load() {
        let dir = TempDir::new("outside-namespaces-slugs");
        write_section(
            &dir,
            store::SETTINGS_FILE,
            r#"(
    outside_link_namespaces: ["agent", "Agent", "my.agent", "two words", "", "tool-2"],
    height_percent: 70,
)"#,
        );

        let loaded = load_config(&dir);
        assert_eq!(
            loaded.outside_link_namespaces,
            ["agent", "tool-2"],
            "only the slugs stand, in their order"
        );
        assert_eq!(loaded.height_percent, 70, "the rest of the file loads");
    }

    /// A list with no slug in it loads as the empty list, every entry
    /// dropped: the gate shuts rather than passing anything on.
    #[test]
    fn a_list_of_only_non_slugs_loads_as_empty() {
        let dir = TempDir::new("outside-namespaces-none");
        write_section(
            &dir,
            store::SETTINGS_FILE,
            r#"(
    outside_link_namespaces: ["Agent", "my.agent", "two words"],
)"#,
        );

        let loaded = load_config(&dir);
        assert!(loaded.outside_link_namespaces.is_empty());
    }

    /// A reload filters as a load does: the list the config echo
    /// brings in is slugs or nothing, the same rule on both roads.
    #[test]
    fn a_reload_filters_the_list_as_a_load_does() {
        let dir = TempDir::new("outside-namespaces-reload");
        let last = DropTermConfig::default();
        write_section(
            &dir,
            store::SETTINGS_FILE,
            r#"(
    outside_link_namespaces: ["agent", "Agent"],
)"#,
        );

        let reloaded = DropTermConfig::reload_from(&dir.0, &last);
        assert_eq!(reloaded.outside_link_namespaces, ["agent"]);
    }

    /// The slugs survive a write and load cycle with equality.
    #[test]
    fn outside_link_namespaces_round_trips_through_the_store() {
        let dir = TempDir::new("outside-namespaces-roundtrip");
        let stored = DropTermConfig {
            outside_link_namespaces: vec!["agent".to_owned(), "tool-2".to_owned()],
            ..DropTermConfig::default()
        };
        save_sections(&dir, &stored);

        assert_eq!(load_config(&dir), stored);
    }
}
