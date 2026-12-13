//! `DropTerm`'s toolkit-neutral core (the collapsed dropterm-core,
//! gpui-cutover cu-4) — the engine, models, and contract the bin's
//! views drive.
//!
//! The config store and model, session persistence, profiles, the
//! surface intent vocabulary, the theme data table, the pure geometry
//! and keybind models, and the served-state D-Bus contract live here
//! (shared-core spec). This module admits no toolkit dependency —
//! libcosmic, iced, or GPUI — pinned by test
//! (`tests/core_is_toolkit_free.rs` walking the module's sources):
//! the frontend-typed halves stay in the bin's own modules.

/// The terminal's desktop identity — the single string behind the
/// single-instance key, the D-Bus bus name and object path, the
/// config store directory, the XDG state directory, the
/// layer-shell namespace, and the wayland app id. One const, owned
/// here, so no consumer can drift from another.
///
/// A cargo feature, not an environment variable: cargo does not
/// fingerprint arbitrary env vars, so an `option_env!` identity would
/// silently reuse stale binaries between identity flips.
#[cfg(not(feature = "dev-identity"))]
pub const APP_ID: &str = "io.github.l1br3_io.dropterm";

/// The dev build's identity (see the release const above): every
/// runtime name carries the `.Dev` suffix, so a dev build owns its own
/// single-instance slot, bus name, config file, and state directory —
/// it never forwards to, or shares files with, an installed release.
/// Enabled by this crate's same-named feature; never by a release
/// build.
#[cfg(feature = "dev-identity")]
pub const APP_ID: &str = "io.github.l1br3_io.dropterm.Dev";

/// Win32 `CREATE_NO_WINDOW` process creation flag.
///
/// Release builds on Windows use `windows_subsystem = "windows"` and have no
/// attached console. Spawning a console-subsystem child (such as `wsl.exe`,
/// `cmd.exe`, `git.exe`, or `taskkill.exe`) without this flag allocates a new
/// foreground console window that steals OS window activation and triggers
/// `hide_on_focus_loss`.
#[cfg(any(windows, test))]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Configures a background child [`std::process::Command`] so it does not open
/// a console window on Windows. No-op on other targets.
pub(crate) fn suppress_console_window(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

pub mod clipboard;
pub mod config;
pub mod context_menu;
pub mod dbus_state;
pub mod desktop;
pub mod font_list;
pub mod geometry;
// The COSMIC custom-shortcuts file and its cosmic-comp keysym names
// are a Linux-session shape neither a mac nor Windows ever has, and
// the crate's keysym path links libxkbcommon — a system library no
// mac has (macos-hotkey's baseline fix). The module is Linux's until
// `windows-hotkey` (P47) gives the summon its road.
#[cfg(target_os = "linux")]
pub mod global_shortcut;
pub mod hotkey;
pub mod intent;
pub mod keybinds;
pub mod links;
pub mod lua_host;
pub mod mem;
pub mod onboarding;
pub mod palette;
pub mod paste_cache;
pub mod plugins_check;
pub mod plugins_install;
pub mod plugins_manifest;
pub mod plugins_vocabulary;
pub mod popup;
pub mod profile;
pub mod session;
pub mod settings;
pub mod shell_extension;
pub mod shell_integration;
pub mod slide;
pub mod slots;
pub mod spawn;
pub mod status;
pub mod style_engine;
pub mod surface_lifecycle;
pub mod system_mode;
pub mod tabs;
pub mod terminal;
pub mod theme_files;
pub mod theme_glue;
pub mod theme_source;
pub mod transport;
pub mod wsl;
