use super::*;
// --- the folder goes to --cd, the PTY gets none (windows-wsl, P61) ---

/// One fixture for the WSL request pin: a scratch `wsl.exe` carrying
/// the execute bit on Unix, its path checked directly (never a
/// `PATH` search). Returns the value spelling the pair.
fn wsl_request_value() -> String {
    let dir = std::env::temp_dir().join(format!("dropterm-wsl-request-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the fixture's scratch dir");
    let loader = dir.join("wsl.exe");
    std::fs::write(&loader, b"#!/bin/sh\n").expect("write the fixture loader");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(&loader, std::fs::Permissions::from_mode(0o755))
            .expect("the loader carries the execute bit");
    }
    format!("{} -d Ubuntu", loader.display())
}

#[test]
fn a_wsl_spawn_hands_the_folder_to_cd_and_the_pty_none() {
    // P61: the tab's Linux folder rides the line's `--cd`, and the
    // PTY gets no working directory — a Linux path there is invalid.
    // The kill switch is on: the pin rides the WSL arm's first row,
    // the bare line — no seat work, no read, no fs touch.
    let config = request_config();
    let request = PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell(wsl_request_value()),
        Some(std::path::PathBuf::from("/tmp")),
        &config,
        &[],
    );
    assert_eq!(request.program, "wsl.exe");
    assert_eq!(request.cwd, None, "the folder rides the line, not the PTY");
    let at = request
        .args
        .iter()
        .position(|word| word == "--cd")
        .expect("the folder rides --cd");
    assert_eq!(request.args.get(at + 1).map(String::as_str), Some("/tmp"));
}

#[test]
fn a_bash_spawn_keeps_its_folder() {
    // The plain arm untouched: the folder is the PTY's own, as
    // today.
    let config = request_config();
    let request = PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell("/bin/bash".to_string()),
        Some(std::path::PathBuf::from("/tmp")),
        &config,
        &[],
    );
    assert_eq!(request.cwd, Some(std::path::PathBuf::from("/tmp")));
}

#[test]
fn a_profile_request_carries_the_wrap_the_identity_and_the_overrides() {
    // The one GPUI-side composition pin: core's parts (the
    // command-then-shell wrap, the env merge), the spawn truth
    // (the command's program, never the wrapper), the recorded
    // id, and the appearance seams' `profile.override ?? global`
    // per field. The env map rides the command (spawn applies a
    // profile, never looks one up) — the way every resolver
    // builds the arm.
    let mut config = request_config();
    config.font_size = 14;
    config.scrollback_lines = 10_000;
    config.font_name = "Global Mono".to_string();
    config.opacity = 90;
    let env =
        std::collections::BTreeMap::from([("DROPTERM_PROFILE".to_string(), "top".to_string())]);
    config.profiles = vec![dropterm::core::profile::Profile {
        name: "top".to_string(),
        command: "htop".to_string(),
        cwd: None,
        color_scheme: None,
        env: Some(env.clone()),
        font_size: Some(11),
        scrollback_lines: Some(500),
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
    }];
    let request = PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Profile {
            name: "top".to_string(),
            command: "htop".to_string(),
            cwd: None,
            env: Some(env),
        },
        None,
        &config,
        &[],
    );
    assert_eq!(request.program, "/bin/sh");
    assert_eq!(request.args, vec!["-c", "htop; exec /bin/sh"]);
    assert_eq!(
        request.env.get("DROPTERM_PROFILE").map(String::as_str),
        Some("top")
    );
    assert_eq!(request.spawned_as, "htop");
    assert_eq!(request.profile_id.as_deref(), Some("top"));
    assert_eq!(request.appearance.font_size, 11);
    assert_eq!(request.appearance.scrollback, 500);
    // A profile that fixes neither the family nor the opacity bakes
    // the global pair beside its own overrides.
    assert_eq!(request.appearance.font_name, "Global Mono");
    assert_eq!(request.appearance.opacity, 90);
}

#[test]
fn a_plain_shell_request_resolves_global_appearance_and_no_identity() {
    // The plain arm: no env merge (the pty inherits untouched),
    // no recorded id, and every appearance field global.
    let mut config = request_config();
    config.font_size = 15;
    config.scrollback_lines = 4_000;
    config.font_name = "Global Mono".to_string();
    config.opacity = 90;
    config.profiles = vec![dropterm::core::profile::Profile {
        name: "top".to_string(),
        command: "htop".to_string(),
        cwd: None,
        color_scheme: None,
        env: None,
        font_size: Some(11),
        scrollback_lines: Some(500),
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
    }];
    let request = PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
        None,
        &config,
        &[],
    );
    assert!(request.env.is_empty());
    assert_eq!(request.profile_id, None);
    assert_eq!(request.spawned_as, "/bin/sh");
    assert_eq!(request.appearance.font_size, 15);
    assert_eq!(request.appearance.scrollback, 4_000);
    assert_eq!(request.appearance.font_name, "Global Mono");
    assert_eq!(request.appearance.opacity, 90);
}

#[test]
fn for_command_bakes_a_profiles_font_and_opacity() {
    // The spawn bake's source: a profile that fixes the family and
    // the opacity hands `boot_pane` the effective pair beside the
    // font size, each resolved through its own seam, so the pane
    // renders with them from its first frame.
    let mut config = request_config();
    config.font_name = "Global Mono".to_string();
    config.opacity = 90;
    config.profiles = vec![dropterm::core::profile::Profile {
        name: "ssh".to_string(),
        command: "ssh web-prod".to_string(),
        cwd: None,
        color_scheme: None,
        env: None,
        font_size: None,
        scrollback_lines: None,
        input_mode: None,
        plugins: None,
        font_name: Some("Mono".to_string()),
        opacity: Some(60),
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
    }];
    let request =
        PaneRequest::for_command(&profile_command("ssh", "ssh web-prod"), None, &config, &[]);
    assert_eq!(request.appearance.font_name, "Mono");
    assert_eq!(request.appearance.opacity, 60);
}

#[test]
fn for_command_without_a_profile_bakes_the_global_pair() {
    // The plain arm bakes the global pair, exactly as a tab outside
    // any profile renders.
    let mut config = request_config();
    config.font_name = "Global Mono".to_string();
    config.opacity = 90;
    let request = PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
        None,
        &config,
        &[],
    );
    assert_eq!(request.appearance.font_name, "Global Mono");
    assert_eq!(request.appearance.opacity, 90);

    // A recorded id the list no longer carries (deleted, or
    // hand-edited away) resolves to no profile: the global pair
    // again, the seam's `None` arm.
    let request = PaneRequest::for_command(&profile_command("ghost", "htop"), None, &config, &[]);
    assert_eq!(request.appearance.font_name, "Global Mono");
    assert_eq!(request.appearance.opacity, 90);
}

#[test]
fn boot_colors_and_command_requests_follow_the_system_mode_cell() {
    // theme-defaults td-2: both pane-side resolution sites read
    // the OS-mode cell the portal watch feeds — no literal dark
    // remains — so a tab opened under a light OS carries light
    // colors.
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
    let config = request_config();
    let boot = dropterm::core::system_mode::with_system_mode(false, || boot_colors(&config, &[]));
    assert_eq!(
        boot[NamedColor::Background],
        Some(Rgb {
            r: 0xFF,
            g: 0xFF,
            b: 0xFF
        })
    );
    let request = dropterm::core::system_mode::with_system_mode(false, || {
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        )
    });
    assert_eq!(
        request.appearance.colors[NamedColor::Background],
        Some(Rgb {
            r: 0xFF,
            g: 0xFF,
            b: 0xFF
        })
    );
}

#[test]
fn the_blank_line_profile_degrades_with_no_identity() {
    // The one degradation left (a hand-edited blank command line):
    // the plain shell, no id, no env — never half a profile's
    // identity — and the global appearance.
    let mut config = request_config();
    config.profiles = vec![dropterm::core::profile::Profile {
        name: "broken".to_string(),
        command: "   ".to_string(),
        cwd: None,
        color_scheme: None,
        env: None,
        font_size: Some(9),
        scrollback_lines: Some(100),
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
    }];
    let request = PaneRequest::for_command(&profile_command("broken", "   "), None, &config, &[]);
    assert_eq!(request.program, "/bin/sh");
    assert!(request.env.is_empty());
    assert_eq!(request.profile_id, None);
    assert_eq!(request.appearance.font_size, config.font_size);
}

#[test]
fn attention_flags_latch_signals_and_clear_on_take() {
    // The pane's polled attention seam: signals latch between
    // polls (a bell storm stays one row, an output batch one
    // marker), the bell outranks output, and a take hands the
    // pair over and resets — the next poll starts clean.
    let mut flags = AttentionFlags::default();
    assert_eq!(
        flags.take(),
        (false, false),
        "a fresh pane has signaled nothing"
    );

    flags.note_output();
    assert_eq!(flags.take(), (false, true));

    flags.note_bell();
    flags.note_output();
    assert_eq!(flags.take(), (true, true));
    assert_eq!(flags.take(), (false, false), "the take cleared both");

    flags.note_bell();
    assert_eq!(flags.take(), (true, false));
}
