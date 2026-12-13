use super::*;
use std::collections::BTreeMap;

use crate::core::theme_source::scheme_names;

fn section_keys() -> Vec<ConfigKey> {
    // Across the pages, not the sections directly: the pin the
    // settings window carries is every exposed key exactly once
    // across the ten pages.
    SettingsPage::ALL
        .iter()
        .flat_map(|page| page_sections(*page).iter().copied())
        .flat_map(|section| section.keys().iter().copied())
        .collect()
}

/// A per-test scratch store directory under the system temp dir,
/// removed (best-effort) on drop even when an assertion fails. Std
/// only — no dev-dependency. (The session and config test modules'
/// twin.)
struct TempDir(std::path::PathBuf);

pub(super) fn env_row(key: &str, value: &str) -> ProfileEnvRow {
    ProfileEnvRow {
        key: key.to_string(),
        value: value.to_string(),
    }
}

/// One declared offer, as the scan carries it, around `profile` — the
/// declaration's id follows its name, as a manifest's would.
fn offer_of(profile: Profile) -> DeclaredProfile {
    DeclaredProfile {
        id: profile.name.clone(),
        profile,
    }
}

pub(super) fn profile(name: &str, command: &str) -> Profile {
    Profile {
        name: name.to_string(),
        command: command.to_string(),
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
    }
}

fn registry_row(name: &str) -> usize {
    scheme_names()
        .iter()
        .position(|option| *option == name)
        .expect("a registry name")
}

fn sourced_env_profile() -> Profile {
    Profile {
        env: Some(BTreeMap::from([
            ("DROPTERM_PROFILE".to_string(), "ssh-prod".to_string()),
            ("TERM_PROGRAM".to_string(), "dropterm-ssh".to_string()),
        ])),
        ..sourced_profile()
    }
}

pub(super) fn sourced_profile() -> Profile {
    Profile {
        name: "web-prod".to_string(),
        command: "ssh web-prod".to_string(),
        cwd: Some(PathBuf::from("/srv/web")),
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
    }
}

/// One user scheme for the merged-surface tests: fg/bg only, the
/// file minimum (the palette type stays lib-internal and every
/// consumer resolves through the merged tables).
fn user_scheme(name: &str) -> crate::core::theme_files::UserScheme {
    crate::core::theme_files::UserScheme {
        name: name.to_string(),
        scheme: crate::core::theme_source::ColorScheme {
            foreground: Some(alacritty_terminal::vte::ansi::Rgb {
                r: 0xE6,
                g: 0xED,
                b: 0xF3,
            }),
            background: Some(alacritty_terminal::vte::ansi::Rgb {
                r: 0x1A,
                g: 0x1B,
                b: 0x26,
            }),
            cursor: None,
            bright_foreground: None,
            dim_foreground: None,
            normal: crate::core::theme_source::ColorSchemeAnsi::default(),
            bright: crate::core::theme_source::ColorSchemeAnsi::default(),
            dim: crate::core::theme_source::ColorSchemeAnsi::default(),
        },
    }
}

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-settings-test-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("create scratch store dir");
        Self(path)
    }

    fn join(&self, name: &str) -> std::path::PathBuf {
        self.0.join(name)
    }
}

mod appearance_theme_dropdown;
mod captions;
mod config_store;
mod default_spawn;
mod font_picker;
mod parsing_and_buffer;
mod per_profile;
mod profile_appearance;
mod profile_contrib;
mod profile_env;
mod profile_form;
mod profile_form_commit;
mod profile_plugin_scope;
mod profile_settings;
mod registry_fed;
mod settings_popup;
mod settings_search;
mod tabs_card;
mod windows_wsl;
