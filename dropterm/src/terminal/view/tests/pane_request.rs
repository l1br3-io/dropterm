use super::*;
// --- the pane request over core's spawn resolution (py-5) ---

#[test]
fn for_command_routes_every_spawn_through_the_injection_decision() {
    // The seam pin (the chunk's own shape): the kill switch proves
    // the routing inert — with it off, a bash spawn that would
    // integrate keeps today's argv byte-for-byte, the whole decision
    // path consulted and declined. The integrated shapes themselves
    // pin at the decision table (core's SI-6 pins); the walks hold
    // the live argv.
    let config = request_config();
    let request = PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell("/bin/bash".to_string()),
        None,
        &config,
        &[],
    );
    assert_eq!(request.program, "/bin/bash");
    assert_eq!(request.args, Vec::<String>::new());
    assert!(request.env.is_empty());
}

#[test]
fn for_command_under_an_unintegrated_profile_builds_no_emitter_argv() {
    // The switch is the spawn's effective one: a profile that turns
    // the integration off keeps its spawn's argv and env byte-for-byte
    // under a global on. The wrap's tail is bash, a shell the decision
    // would integrate, so only the override keeps it untouched. The
    // skip is the switch's own, before any seat work, so the pin
    // writes no cache.
    let mut config = request_config();
    config.shell = Some("/bin/bash".to_string());
    config.shell_integration = true;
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
        shell_integration: Some(false),
        bell_notification_enabled: None,
        close_confirmation_enabled: None,
    }];
    let request =
        PaneRequest::for_command(&profile_command("ssh", "ssh web-prod"), None, &config, &[]);
    assert_eq!(request.program, "/bin/bash");
    assert_eq!(request.args, vec!["-c", "ssh web-prod; exec /bin/bash"]);
    assert!(request.env.is_empty());
    assert_eq!(request.profile_id.as_deref(), Some("ssh"));
}

#[test]
fn for_command_integrates_a_direct_shell_profile_without_wrapping() {
    let mut config = request_config();
    config.shell = Some("/bin/bash".to_string());
    config.shell_integration = true;
    config.profiles = vec![dropterm::core::profile::Profile {
        name: "Sandbox".to_string(),
        command: "/bin/bash".to_string(),
        cwd: None,
        color_scheme: None,
        env: None,
        font_size: None,
        scrollback_lines: None,
        input_mode: Some(dropterm::core::config::InputMode::Rich),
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
    let request =
        PaneRequest::for_command(&profile_command("Sandbox", "/bin/bash"), None, &config, &[]);
    assert_eq!(request.program, "/bin/bash");
    assert_eq!(request.args.first().map(String::as_str), Some("--rcfile"));
    assert_eq!(request.profile_id.as_deref(), Some("Sandbox"));
    assert_eq!(request.spawned_as, "/bin/bash");
}
