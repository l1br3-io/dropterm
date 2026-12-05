use super::*;

// --- the background alpha (the live-opacity fix) ---

#[test]
fn opacity_alpha_maps_the_band_and_clamps() {
    // The one math the spawn's bake and the tick's retune share:
    // 100 saturates at full alpha, 0 goes fully transparent, and
    // an over-band value clamps — never overshoots — so a
    // mid-session flip renders exactly what a fresh tab would.
    assert_eq!(opacity_alpha(100), 1.0);
    assert_eq!(opacity_alpha(0), 0.0);
    assert_eq!(opacity_alpha(50), 0.5);
    assert_eq!(opacity_alpha(255), 1.0);
}

// --- the pane request over core's spawn resolution (py-5) ---

fn request_config() -> dropterm::core::config::DropTermConfig {
    dropterm::core::config::DropTermConfig {
        shell: Some("/bin/sh".to_string()),
        // The fixture's spawns stay unintegrated (shell-integration
        // SI-6): these pins own the boot shape's argv exactly, and a
        // seat materializing into the real cache from the test suite
        // is nobody's fixture. `/bin/sh` itself would skip anyway —
        // this makes it the switch's skip, no fs touch at all; the
        // routing pin below holds the seam.
        shell_integration: false,
        ..dropterm::core::config::DropTermConfig::default()
    }
}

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

fn profile_command(name: &str, command: &str) -> dropterm::core::spawn::SpawnCommand {
    dropterm::core::spawn::SpawnCommand::Profile {
        name: name.to_string(),
        command: command.to_string(),
        cwd: None,
        env: None,
    }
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

// --- the toggle corruption's guard: the zero-width frame ---

fn px_bounds(width: f32, height: f32) -> gpui::Bounds<Pixels> {
    gpui::Bounds {
        origin: gpui::Point::new(px(0.), px(0.)),
        size: gpui::Size::new(px(width), px(height)),
    }
}

#[test]
fn the_unconfigured_zero_width_frame_makes_no_resize_request() {
    // Every freshly opened window (the surface, the keyboard-hold
    // swap) maps its first frame before the compositor's
    // configure lands: a zero-width grant with the height carried
    // over. Resizing the engine there drives the shell through a
    // one-column grid (SIGWINCH) — bash repaints its prompt
    // wrapped, the fragments survive the configure frame's
    // resize-back, and every hide/show toggle piles another
    // layer onto the grid (the prompt smeared across rows). The
    // guard: a zero-width grant makes no request, so the
    // configure frame resizes once. The sub-cell floor and the
    // real request keep their old answers.
    assert_eq!(resize_px(px_bounds(0., 749.), 8.4, 20., 0.), None);
    assert_eq!(
        resize_px(px_bounds(9., 679.), 8.4, 20., 0.),
        Some((9, 679)),
        "the sub-cell width still floors to one cell (the first walk's oscillation)"
    );
    assert_eq!(
        resize_px(px_bounds(2558., 679.), 8.4, 20., 0.),
        Some((2558, 679))
    );
}

#[test]
fn the_scrollbar_strip_is_the_grids_reservation() {
    // The strip's width (terminal-scrollbar spec): while the setting
    // stands the grid's request is the pane minus the strip, so text
    // never hides under the thumb; while it does not, the request is
    // byte-identical to the unreserved one. The reservation never
    // invents a request of its own: a pane that is nothing but strip
    // (and the sub-cell floor under it) asks for nothing, the
    // zero-width rule.
    assert_eq!(
        resize_px(px_bounds(2558., 679.), 8.4, 20., SCROLLBAR_WIDTH),
        Some((2550, 679))
    );
    assert_eq!(
        resize_px(px_bounds(9., 679.), 8.4, 20., SCROLLBAR_WIDTH),
        Some((9, 679)),
        "the one-cell floor lifts a strip-eaten width back to one cell"
    );
    assert_eq!(
        resize_px(px_bounds(6., 679.), 8.4, 20., SCROLLBAR_WIDTH),
        None,
        "a pane narrower than its own strip makes no request"
    );
}

// --- the live-font fix: the boot resolution and the tick's
// per-pane apply ---

#[gpui::test]
fn a_pane_boots_in_the_configured_family_and_a_live_edit_lands(cx: &mut gpui::TestAppContext) {
    // The font-name contract, end to end at the pane: an unheld
    // configured name falls back to the candidate walk (the
    // resolution rule host.rs pins — an unheld family silently
    // fails to rasterize), the fallback name itself lands
    // verbatim (a held name wins), and `set_font_family` — the
    // tick's fleet pass — swaps the skin's paint font to the
    // resolved family (the engine's own re-measure rides the
    // same call).
    cx.update(gpui_component::init);
    let unheld = "Dropterm Unheld Test Face";
    let fallback =
        cx.update(|cx| crate::terminal::host::resolve_family(cx.text_system(), Some(unheld)));
    assert_eq!(
        fallback,
        cx.update(|cx| crate::terminal::host::resolve_family(cx.text_system(), None)),
        "an unheld name falls back to the candidate walk"
    );
    assert_eq!(
        cx.update(|cx| crate::terminal::host::resolve_family(cx.text_system(), Some(&fallback))),
        fallback,
        "a held name lands verbatim"
    );

    // Boot with the unheld name: the pane lands in the fallback
    // face, not the configured string.
    let config = dropterm::core::config::DropTermConfig {
        font_name: unheld.to_string(),
        ..request_config()
    };
    let _handoff = PanePumpHandoff::arm();
    let (_terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest::for_command(
                &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                None,
                &config,
                &[],
            );
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let _events = take_boot_events();
    let booted = cx.update(|cx| pane.read(cx).skin.font.family.to_string());
    assert_eq!(
        booted, fallback,
        "an unheld configured name boots the fallback walk's pick"
    );

    // The live edit to the (held) fallback family lands on the
    // skin verbatim.
    cx.update(|cx| pane.update(cx, |pane, cx| pane.set_font_family(&fallback, cx)));
    let edited = cx.update(|cx| pane.read(cx).skin.font.family.to_string());
    assert_eq!(edited, fallback, "the live edit lands the resolved family");
}

// --- key-delivery Task 10: the pane answers a dispatched tab
// under the drawer's mount shape ---

#[gpui::test]
fn a_dispatched_tab_reaches_the_pane_under_the_kit_root(cx: &mut gpui::TestAppContext) {
    // A1's headless twin (key-delivery): the drawer mounts the pane
    // through the Kit Root (app_shell.rs:1818), and the Root's own
    // tab-traversal binding (gpui-base root.rs:44) swallows a bare
    // tab before any key listener runs — the archived capture shows
    // ten delivered tab pairs against a silent `on_key` trace. This
    // pin reproduces that shape end to end: a real pane in a real
    // window mounted the drawer's way, keystrokes through gpui's
    // real dispatch, and the PTY's own child as the witness (a `cat`
    // persisting exactly what reached the shell). Letters and enter
    // must land (the clauses that already work); the tab bytes must
    // land with them (the fix's claim: the boot's registration, the
    // pane's key context, and the forwarding action).
    //
    // The pin is live I/O — a real PTY, a real child, the engine's own
    // threads — and the test scheduler's thread-affinity gate fails
    // the test on any task a thread other than the test's own
    // schedules. The gate was dodged piecemeal below (echo off, the
    // leaked engine, the two flags) and one source slipped through:
    // every boot pre-warms the git generators (`Terminal::new`'s
    // eligibility onset, gated by neither autosuggestions flag), and
    // a landed worker wakes the pane's pump from its own thread. Under
    // suite load that landing beat this test's teardown and the
    // harness failed the pin at `end_test` — its assertions already
    // passed. `allow_parking` is gpui's own switch for a test that
    // does real I/O: the gate stands down for the rest of this test,
    // so a wake from the reader thread or a generator worker is an
    // ordinary queued task.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = request_config();
    // The ghost and the menu stay off, as the pin was written. Neither
    // flag reaches the generators' boot-time pre-warm — every pane
    // boots with it, whatever these say — so these lines never kept a
    // worker's wake out; `allow_parking` above does.
    config.input_ghost = false;
    config.input_menu = false;
    let sink = std::env::temp_dir().join(format!("dropterm-tab-pin-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/sh".to_string(),
                // Echo off: the witness is cat's stdin (fed either
                // way), and a silent pty keeps the engine's reader
                // thread parked — echoed bytes would wake the pane's
                // pump from a foreign thread and trip the gpui test
                // scheduler's determinism gate (the pasted_paths
                // ignore note's own failure shape).
                args: vec![
                    "-c".to_string(),
                    format!("stty -echo 2>/dev/null; cat > '{}'", sink.display()),
                ],
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let handle = cx
        .update(|cx| {
            // The drawer's own mount (app_shell.rs:1818): the pane
            // rides inside the Kit Root, whose Root context puts the
            // traversal binding on every dispatch path in the window.
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(600.), px(400.)),
                    })),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| gpui_component::Root::new(pane.clone(), window, cx)),
            )
        })
        .expect("open the pane's window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane.read(cx).focus_handle(), cx);
    });

    // The A1 sequence in miniature: tab, shift-tab, a letter, then
    // enter to flush the PTY's canonical line to the witness file.
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("shift-tab");
    cx.simulate_keystrokes("c");
    cx.simulate_keystrokes("enter");

    let mut landed = String::new();
    for _ in 0..500 {
        if let Ok(read) = std::fs::read_to_string(&sink) {
            landed = read;
            if !landed.is_empty() {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        landed, "\t\x1b[Zc\n",
        "the pane must answer dispatched tab and shift-tab exactly as it answers letters \
             (the Root's traversal binding eats them today: A1's ten silent presses)"
    );
    // The engine outlives the pin on purpose: dropping it here
    // closes the PTY, whose reader-thread exit then drops the event
    // sender — tokio's disconnect wake fires the pump task (polled,
    // so its waker is registered) from that foreign thread, and the
    // gpui test scheduler reports the nondeterminism at teardown
    // (pasted_paths' ignore note is this race). Leaking the Arc
    // parks the reader for good — no exit, no wake — and the
    // binary's own exit reaps the child.
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- suggest-overlay: the overlay lane's seats ---
//
// A real pane under the Kit Root (the key-delivery pin's mount shape),
// focused, driven by its own paint clock: the engine's update runs in
// the paint, so a prompt's adoption and an echo's suggestion land
// between frames. The seats are live I/O (a real PTY, the engine's own
// threads): every caller owes `allow_parking` before the boot.

/// Boot `request` under the Kit Root, focus the pane, and hand back
/// the engine, the pane, and the visual context that drives it.
fn pane_under_kit_root(
    cx: &mut gpui::TestAppContext,
    config: &dropterm::core::config::DropTermConfig,
    request: PaneRequest,
) -> (
    Arc<Mutex<Terminal>>,
    gpui::Entity<TerminalPane>,
    gpui::VisualTestContext,
) {
    let (terminal, pane) = cx
        .update(|cx| boot_pane(cx, config, request, None, TabId(0), None))
        .expect("boot the pane");
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(600.), px(400.)),
                    })),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| gpui_component::Root::new(pane.clone(), window, cx)),
            )
        })
        .expect("open the pane's window");
    let mut visual = gpui::VisualTestContext::from_window(handle.into(), cx);
    let cx = &mut visual;
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane.read(cx).focus_handle(), cx);
    });
    (terminal, pane, visual)
}

/// One paint-clock frame: the pane's queued events land, then the
/// refresh-then-draw the engine's update rides.
fn paint_frame(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// Paint frames until `ready` holds over the engine, ten seconds at
/// most; the pane's visible rows name a timeout.
fn paint_until(
    cx: &mut gpui::VisualTestContext,
    terminal: &Arc<Mutex<Terminal>>,
    ready: impl Fn(&Terminal) -> bool,
    what: &str,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !ready(&terminal.lock().expect("engine lock")) {
        paint_frame(cx);
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: {:?}",
            terminal.lock().expect("engine lock").visible_rows()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The armed boot's one trayed receiver (pty-gate-harness): one boot,
/// one entry, in boot order.
fn take_boot_events() -> mpsc::UnboundedReceiver<(TabId, TermEvent)> {
    let mut tray = take_deferred_pane_events();
    assert_eq!(
        tray.len(),
        1,
        "one armed boot trays exactly one receiver: {} entries",
        tray.len()
    );
    tray.pop().expect("the tray held the boot's receiver")
}

/// One frame with the pane's pump stand-in ahead of it: the queued
/// engine events apply through the pane on this thread (the pump's
/// `Wakeup` → `needs_update` ride included), then the paint clock's
/// refresh-then-draw. The old `frame` closures parked so the pump
/// landed between frames; the drained frame is that landing, owned.
fn frame_drained(
    cx: &mut gpui::VisualTestContext,
    pane: &Entity<TerminalPane>,
    events: &mut mpsc::UnboundedReceiver<(TabId, TermEvent)>,
) {
    cx.update(|_, cx| {
        pane.update(cx, |pane, cx| pane.drain_deferred_events(events, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// [`paint_until`] over the drained frame: the drained events set the
/// engine's `needs_update`, so the frame's update pass runs the same
/// capture-and-commit cycle the pump's wakeups used to drive.
fn paint_until_drained(
    cx: &mut gpui::VisualTestContext,
    terminal: &Arc<Mutex<Terminal>>,
    pane: &Entity<TerminalPane>,
    events: &mut mpsc::UnboundedReceiver<(TabId, TermEvent)>,
    ready: impl Fn(&Terminal) -> bool,
    what: &str,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !ready(&terminal.lock().expect("engine lock")) {
        frame_drained(cx, pane, events);
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: {:?}",
            terminal.lock().expect("engine lock").visible_rows()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The witness file's content once it has stopped growing (a third
/// of a second quiet, five seconds at most): for a reader that
/// writes as the bytes arrive, not a line at a time.
fn poll_witness_quiet(sink: &std::path::Path) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut settled = String::new();
    let mut quiet_for = 0;
    while std::time::Instant::now() < deadline {
        let read = std::fs::read_to_string(sink).unwrap_or_default();
        if read == settled && !read.is_empty() {
            quiet_for += 1;
            if quiet_for >= 30 {
                return read;
            }
        } else {
            quiet_for = 0;
            settled = read;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    settled
}

/// The witness file's first non-empty read (five seconds at most).
fn poll_witness(sink: &std::path::Path) -> String {
    for _ in 0..500 {
        if let Ok(read) = std::fs::read_to_string(sink)
            && !read.is_empty()
        {
            return read;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    String::new()
}

/// A `/bin/sh` spawn whose session leader is the reader: the shell
/// prints `P$ `, then execs `cat` with the witness as its stdout. No
/// child ever holds the foreground, and echo stays on, so the typed
/// text reaches the grid.
fn prompt_then_cat(
    sink: &std::path::Path,
    config: &dropterm::core::config::DropTermConfig,
) -> PaneRequest {
    PaneRequest {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            format!("printf 'P$ '; exec cat > '{}'", sink.display()),
        ],
        cwd: None,
        env: std::collections::HashMap::default(),
        spawned_as: "sh".to_string(),
        spawn_wsl: None,
        profile_id: None,
        appearance: PaneAppearance {
            colors: boot_colors(config, &[]),
            font_size: config.font_size,
            scrollback: config.scrollback_lines,
            font_name: config.font_name.clone(),
            opacity: config.opacity,
        },
    }
}

/// The ghost's seat: a focused pane under the Kit Root over
/// [`prompt_then_cat`], `gi` typed, the engine showing a suggestion.
/// The caller owes `allow_parking`, the Kit's init, and the key bind.
fn ghost_showing(
    cx: &mut gpui::TestAppContext,
    name: &str,
    config: &dropterm::core::config::DropTermConfig,
) -> (
    Arc<Mutex<Terminal>>,
    std::path::PathBuf,
    Option<String>,
    gpui::VisualTestContext,
) {
    let sink = std::env::temp_dir().join(format!("dropterm-{name}-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (terminal, _pane, mut visual) =
        pane_under_kit_root(cx, config, prompt_then_cat(&sink, config));
    let cx = &mut visual;
    // A fresh prompt sits at the top of an empty screen (the rows
    // below it stay blank), so the painted check is any row's.
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    // One frame past the paint: the prompt's update adopted it.
    paint_frame(cx);
    cx.simulate_keystrokes("g");
    cx.simulate_keystrokes("i");
    // The update computes the suggestion and the buffer together, so
    // a suggestion alone is not the typed prefix: the tty echoes the
    // two presses as separate reads, and the update that lands the
    // "g" already shows a suggestion for "g". Waiting for the row to
    // hold "gi" catches the update that adopted the whole prefix, and
    // the suffix read below is then the one for "gi".
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.suggestion().is_some()
                && engine.with_buffer(|buffer| {
                    buffer
                        .lines
                        .iter()
                        .any(|line| line.text().contains("P$ gi"))
                })
        },
        "the typed prefix never showed a suggestion",
    );
    let showing = terminal
        .lock()
        .expect("engine lock")
        .suggestion()
        .map(str::to_owned);
    (terminal, sink, showing, visual)
}

// --- suggest-overlay SO-2: the ghost's accept is never the default
// mode's ---

#[gpui::test]
fn a_native_right_press_reaches_the_shell_with_a_suggestion_showing(cx: &mut gpui::TestAppContext) {
    // The ghost's accept arm in `on_key` had no mode gate, and the
    // engine's screen-read step computes suggestions in every mode:
    // in `native`, the default, a bare Right completed an invisible
    // ghost into the shell and swallowed the key. The witness must
    // hold the key's own bytes and nothing of the suffix.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = request_config();
    // The menu is not this pin's; the ghost stays on, because the
    // engine has to show a suggestion for the press to mean anything.
    config.input_menu = false;
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "native-right", &config);
    let cx = &mut visual;

    cx.simulate_keystrokes("right");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b[C\n",
        "in native a Right press is the shell's own key while the engine shows {showing:?}: \
         the line gains the key's bytes and nothing of the suffix"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- suggest-overlay, success criterion 1: at a live prompt in rich
// --- mode, with no menu showing, every shell key is the shell's bytes ---

/// The bytes the translation writes for the keys criterion 1 names,
/// in the order the pin dispatches them.
const THE_SHELL_KEYS_BYTES: &str = concat!(
    "a", "\x1b[A", "\x1b[B", "\x01", "\x17", "\x15", "\x1a", "\x04", "\x12",
);

#[gpui::test]
fn every_shell_key_reaches_the_shell_in_rich_mode(cx: &mut gpui::TestAppContext) {
    // The point of the module: in rich mode, with the overlays live
    // and no menu showing, printables, Up, Down, Ctrl+A, Ctrl+W,
    // Ctrl+U, Ctrl+Z, Ctrl+D, Ctrl+R, Enter and a multi-line paste
    // all reach the PTY as their bytes. The witness's tty goes raw
    // with echo off once the prompt has printed: the prompt still
    // anchors the overlays (the stage asserts they are live), and
    // what `cat` records is exactly what the pane wrote, with no
    // line discipline in between.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let sink = std::env::temp_dir().join(format!(
        "dropterm-rich-shell-keys-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sink);
    let request = PaneRequest {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            format!(
                "printf 'P$ '; stty raw -echo 2>/dev/null; exec cat > '{}'",
                sink.display()
            ),
        ],
        cwd: None,
        env: std::collections::HashMap::default(),
        spawned_as: "sh".to_string(),
        profile_id: None,
        spawn_wsl: None,
        appearance: PaneAppearance {
            colors: boot_colors(&config, &[]),
            font_size: config.font_size,
            scrollback: config.scrollback_lines,
            font_name: config.font_name.clone(),
            opacity: config.opacity,
        },
    };
    let (terminal, _pane, mut visual) = pane_under_kit_root(cx, &config, request);
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    paint_frame(cx);
    assert!(
        terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays are live at the prompt"
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: no menu shows"
    );

    for key in [
        "a", "up", "down", "ctrl-a", "ctrl-w", "ctrl-u", "ctrl-z", "ctrl-d", "ctrl-r",
    ] {
        cx.simulate_keystrokes(key);
    }
    terminal
        .lock()
        .expect("engine lock")
        .paste("echo one\necho two");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness_quiet(&sink),
        // The paste carries no trailing newline of its own: its one
        // line break is the carriage return between the lines, and
        // the one after them is Enter's.
        format!("{THE_SHELL_KEYS_BYTES}echo one\recho two\r"),
        "every key reached the shell as its own bytes, the paste as its lines, Enter last"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- suggest-overlay SO-5's key table, the Right row: with the menu
// --- showing, Right closes it and still accepts the ghost ---

#[gpui::test]
fn a_right_press_closes_the_showing_menu_and_still_accepts_the_ghost(
    cx: &mut gpui::TestAppContext,
) {
    // The key table's Right row: with the menu showing, the press
    // closes the menu first, "then the same": the ghost's accept. The
    // ghost shows while the menu does, so the row is real.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-right-menu", &config);
    let cx = &mut visual;
    let suffix = showing.expect("the pin's own stage: a suggestion shows");

    // A showing menu over the line, staged through the engine's seam
    // (a Tab no longer opens one: it types, or steps aside); the
    // ghost stands behind it.
    terminal
        .lock()
        .expect("engine lock")
        .stage_menu(staged_rows(2));
    assert!(
        terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the menu shows"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        Some(suffix.as_str()),
        "the pin's own stage: the ghost shows behind the menu"
    );

    cx.simulate_keystrokes("right");
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "Right closed the menu first"
    );
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        format!("gi{suffix}\n"),
        "then the same as with the menu closed: the ghost's accept writes the suffix, \
         and Right's own bytes never reach the shell"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- Tab on the dispatched key: types at once, or steps aside (the
// --- owner's 2026-11-29 ruling) ---

/// A focused rich pane over [`prompt_then_cat`] at its bare prompt:
/// the prompt adopted, the overlays live, nothing typed.
fn bare_rich_pane(
    cx: &mut gpui::TestAppContext,
    name: &str,
    config: &dropterm::core::config::DropTermConfig,
) -> (
    Arc<Mutex<Terminal>>,
    std::path::PathBuf,
    gpui::VisualTestContext,
) {
    let sink = std::env::temp_dir().join(format!("dropterm-{name}-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (terminal, _pane, mut visual) =
        pane_under_kit_root(cx, config, prompt_then_cat(&sink, config));
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    // One frame past the paint: the prompt's update adopted it.
    paint_frame(cx);
    assert!(
        terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays are live at the prompt"
    );
    (terminal, sink, visual)
}

/// The tests' temp base. The typed-line tests scrape the cursor's
/// one grid row (the engine's own read), so a typed `cd <path>` must
/// fit that row: macOS's per-user temp seat is a ~50-character path
/// that wraps the line a 71-column grid cannot hold, and the scrape
/// then reads a fragment. A short base keeps the line single-row on
/// every OS; Linux's `temp_dir()` is `/tmp` already.
fn test_temp_base() -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        std::path::PathBuf::from("/tmp")
    } else {
        std::env::temp_dir()
    }
}

/// A private directory for the Tab pins: a path under it was in no
/// history when the test began, and the view harness seeds its panes
/// from the real history store, so nothing but the path provider can
/// extend a token inside it.
fn tab_fixture(name: &str, entries: &[&str]) -> std::path::PathBuf {
    let dir = test_temp_base().join(format!("dropterm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for entry in entries {
        std::fs::create_dir_all(dir.join(entry)).expect("fixture entry");
    }
    dir
}

/// Dispatch `line` at the prompt: `cd` and the space as keystrokes,
/// the path as typed characters.
fn type_a_cd_line(cx: &mut gpui::VisualTestContext, path: &str) {
    cx.simulate_keystrokes("c");
    cx.simulate_keystrokes("d");
    cx.simulate_keystrokes("space");
    cx.simulate_input(path);
}

#[gpui::test]
fn a_tab_with_nothing_to_type_reaches_the_shell_in_rich_mode(cx: &mut gpui::TestAppContext) {
    // The ruling's yield half, on the dispatched key: a token no row
    // extends leaves the menu closed, and the shell gets its own Tab
    // byte. The opener used to swallow the press into a list it could
    // only cycle.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-tab-yield", &[]);
    let path = format!("{}/Docx", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-tab-yield-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("tab");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "nothing to type: no list opened"
    );
    // Enter flushes the witness's canonical line.
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\t\n"),
        "a Tab with nothing to type is the shell's own byte"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_tab_types_a_lone_rows_letters_in_rich_mode(cx: &mut gpui::TestAppContext) {
    // The ruling's typing half: the directory holds one entry,
    // `Documents/`, and one Tab completes `Doc` to it. No list is
    // left to show, no space follows a path separator, and the shell
    // never sees the Tab byte.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-tab-fill", &["Documents"]);
    let path = format!("{}/Doc", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-tab-fill-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("tab");
    let filled = format!("cd {path}uments/");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == filled,
        "the Tab never typed the row's letters",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "one row standing: no list left to show"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{filled}\n"),
        "the Tab typed the row's letters; the Tab byte never reached the shell"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

// --- Ctrl+Space on the dispatched key: shows the list or hides it (the
// --- owner's 2026-11-29 ruling) ---

#[gpui::test]
fn ctrl_space_opens_and_closes_the_list_and_types_nothing_in_rich_mode(
    cx: &mut gpui::TestAppContext,
) {
    // The chord with the popup off, so no press but its own opens the
    // list: one Ctrl+Space shows it over the typed line, the second
    // hides it, and neither lands a byte on the shell's line. The
    // witness is the proof: Enter runs the line exactly as typed, with
    // no NUL in it.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-ctrl-space", &["Documents", "Docs"]);
    let path = format!("{}/Doc", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-ctrl-space-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        terminal.lock().expect("engine lock").menu_is_open(),
        "the first Ctrl+Space opens the list"
    );
    // The pane harness boots its pane with no specs table and nothing
    // loads one, so the menu leads with its wait row; past it the rows
    // are the directory's two entries.
    let mut rows: Vec<String> = terminal
        .lock()
        .expect("engine lock")
        .menu_rows()
        .iter()
        .filter(|row| row.label != "Loading completions…")
        .map(|row| row.label.clone())
        .collect();
    rows.sort();
    assert_eq!(
        rows,
        vec!["Docs/".to_string(), "Documents/".to_string()],
        "the rows are the directory's two entries"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the second Ctrl+Space closes the list"
    );

    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\n"),
        "neither press reached the shell: the witness holds the typed line and its newline alone"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn ctrl_space_with_nothing_to_show_is_the_shells_nul_byte_in_rich_mode(
    cx: &mut gpui::TestAppContext,
) {
    // The decline on the dispatched key (the owner's 2026-11-29
    // ruling): DropTerm takes the key only when it has something to
    // show. A token no row extends leaves the list closed, and the
    // press is the shell's own NUL byte, between the typed line and
    // the newline Enter sends.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let dir = tab_fixture("rich-ctrl-space-nul", &[]);
    let path = format!("{}/Docx", dir.display());
    let (terminal, sink, mut visual) = bare_rich_pane(cx, "rich-ctrl-space-nul-pane", &config);
    let cx = &mut visual;

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| engine.typed_text() == typed,
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "nothing to show: no list opened"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\x00\n"),
        "a Ctrl+Space with nothing to show is the shell's own NUL byte"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn ctrl_space_is_the_shells_nul_byte_in_native_mode(cx: &mut gpui::TestAppContext) {
    // `native` never had a list, so the chord is unchanged there. The
    // witness's tty goes raw with echo off once the prompt has
    // printed, so `cat` records exactly what the pane wrote, with no
    // line discipline in between: the press is seen alone, with no
    // Enter.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Native,
        ..request_config()
    };
    let sink = std::env::temp_dir().join(format!(
        "dropterm-native-ctrl-space-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sink);
    let request = PaneRequest {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            format!(
                "printf 'P$ '; stty raw -echo 2>/dev/null; exec cat > '{}'",
                sink.display()
            ),
        ],
        cwd: None,
        env: std::collections::HashMap::default(),
        spawned_as: "sh".to_string(),
        profile_id: None,
        spawn_wsl: None,
        appearance: PaneAppearance {
            colors: boot_colors(&config, &[]),
            font_size: config.font_size,
            scrollback: config.scrollback_lines,
            font_name: config.font_name.clone(),
            opacity: config.opacity,
        },
    };
    let (terminal, _pane, mut visual) = pane_under_kit_root(cx, &config, request);
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: a native pane's overlays are never live"
    );

    cx.simulate_keystrokes("ctrl-space");

    assert_eq!(
        poll_witness_quiet(&sink),
        "\x00",
        "in native mode Ctrl+Space is the shell's own NUL byte, and nothing else was sent"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn ctrl_space_with_something_to_show_is_the_shells_nul_byte_in_native_mode(
    cx: &mut gpui::TestAppContext,
) {
    // The guard for the arm's place in the routing: after the return
    // that stands a not-live pane aside, and `native` is never live.
    // The engine's opener asks no input mode, so that place alone
    // keeps a native pane's typed line from opening the engine's list
    // and swallowing the press. The bare-prompt pin above cannot see
    // an arm moved above the return (nothing typed, nothing to open);
    // this one types a word a row extends.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Native,
        // The popup off, so the stage is plain: `native` keeps the
        // popup's own old chain, which opens an engine list nothing
        // paints.
        input_auto_popup: false,
        ..request_config()
    };
    let dir = tab_fixture("native-ctrl-space-row", &["Documents", "Docs"]);
    let path = format!("{}/Doc", dir.display());
    let sink = std::env::temp_dir().join(format!(
        "dropterm-native-ctrl-space-row-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sink);
    let (terminal, _pane, mut visual) =
        pane_under_kit_root(cx, &config, prompt_then_cat(&sink, &config));
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    // One frame past the paint: the prompt's update adopted it.
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: a native pane's overlays are never live"
    );

    type_a_cd_line(cx, &path);
    let typed = format!("cd {path}");
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| {
                buffer
                    .lines
                    .iter()
                    .any(|line| line.text().contains(path.as_str()))
            })
        },
        "the typed line never echoed",
    );
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: no list shows before the press"
    );

    cx.simulate_keystrokes("ctrl-space");
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the engine's list did not open: a native pane is never live, a row to show or not"
    );
    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        format!("{typed}\x00\n"),
        "a native pane's Ctrl+Space is the shell's own NUL byte, a row to show or not"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&sink);
}

// --- suggest-overlay SO-5: the switch. The overlays are the live
// rich pane's alone ---

/// A rich-mode config with the popup off: the menu is never open
/// behind the pin's dispatches, so each press meets a closed one.
fn rich_config() -> dropterm::core::config::DropTermConfig {
    dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Rich,
        input_auto_popup: false,
        ..request_config()
    }
}

#[gpui::test]
fn a_live_rich_pane_accepts_the_ghost_on_right(cx: &mut gpui::TestAppContext) {
    // The ghost's accepts are the overlay lane's: while a suggestion
    // shows on a live rich pane, a bare Right writes the whole suffix
    // and swallows the key.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-accept", &config);
    let cx = &mut visual;
    assert!(
        terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays are live"
    );
    let suffix = showing.expect("the pin's own stage: a suggestion shows");

    cx.simulate_keystrokes("right");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        format!("gi{suffix}\n"),
        "in rich mode the ghost's accept writes the showing suffix; Right's own bytes never reach the shell"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_stood_aside_rich_pane_forwards_the_ghosts_accept_key(cx: &mut gpui::TestAppContext) {
    // A stood-aside rich pane routes nothing: with the engine
    // unfocused the overlays are not live, and a Right press with a
    // suggestion showing is the shell's own key, byte for byte.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-aside", &config);
    let cx = &mut visual;
    terminal.lock().expect("engine lock").set_focused(false);
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays stand aside"
    );

    cx.simulate_keystrokes("right");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b[C\n",
        "a stood-aside rich pane forwards Right while the engine shows {showing:?}: \
         the line gains the key's bytes and nothing of the suffix"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- the ghost's dismiss key: the owner's 2026-11-30 report ("the
// --- ghosty always shows up, I need to press space twice to clear it") ---

#[gpui::test]
fn a_live_rich_pane_darkens_the_ghost_on_escape(cx: &mut gpui::TestAppContext) {
    // Escape is the ghost's dismiss key while it shows. Before: the
    // engine re-derived the suggestion on every update over the same
    // typed line, so no key that left the line alone could clear it -
    // the press went to the shell and the ghost stood; only a space
    // or an erase shook it. Now the press is DropTerm's - no byte
    // reaches the shell - and the ghost stays dark over the untouched
    // line, frame after frame, until a keystroke changes the line.
    // With nothing showing, the next Escape is the shell's own.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-dismiss", &config);
    let cx = &mut visual;
    let suffix = showing.expect("the pin's own stage: a suggestion shows");
    let line_reads = |engine: &Terminal, text: &str| {
        engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains(text)))
    };

    cx.simulate_keystrokes("escape");
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "the press darkens the ghost at once"
    );
    paint_frame(cx);
    paint_frame(cx);
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "the untouched line re-derives nothing: the ghost stays dark"
    );

    // The next keystroke's echo is a new line, and the ghost derives
    // over it again - here the very line it was dismissed on, typed
    // back after an erase.
    cx.simulate_keystrokes("backspace");
    paint_until(
        cx,
        &terminal,
        |engine| line_reads(engine, "P$ g") && !line_reads(engine, "P$ gi"),
        "the backspace never echoed",
    );
    cx.simulate_keystrokes("i");
    paint_until(
        cx,
        &terminal,
        |engine| line_reads(engine, "P$ gi") && engine.suggestion() == Some(suffix.as_str()),
        "the retyped line never showed its suggestion again",
    );

    // The new line takes its own dismiss, and with nothing showing
    // the next Escape is the shell's own byte: the witness carries
    // that one Escape and nothing of the suffix.
    cx.simulate_keystrokes("escape");
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "the retyped line's ghost dismisses too"
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b\n",
        "a dismiss press writes nothing; with nothing showing, Escape reaches the shell \
         while the engine showed {suffix:?}"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn an_escape_press_closes_the_showing_menu_and_darkens_the_ghost(cx: &mut gpui::TestAppContext) {
    // One press, both overlays: with the menu showing, Escape is the
    // menu's own close - and the ghost behind it falls with the list,
    // instead of standing over the line the user just cleared.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-dismiss-menu", &config);
    let cx = &mut visual;
    let suffix = showing.expect("the pin's own stage: a suggestion shows");

    // A showing menu over the line, staged through the engine's seam;
    // the ghost stands behind it.
    terminal
        .lock()
        .expect("engine lock")
        .stage_menu(staged_rows(2));
    assert!(
        terminal.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the menu shows"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        Some(suffix.as_str()),
        "the pin's own stage: the ghost shows behind the menu"
    );

    cx.simulate_keystrokes("escape");
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the menu closed"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "and the ghost fell with it"
    );
    paint_frame(cx);
    assert!(
        !terminal.lock().expect("engine lock").menu_is_open(),
        "the menu stays closed"
    );
    assert_eq!(
        terminal.lock().expect("engine lock").suggestion(),
        None,
        "and the ghost stays dark"
    );

    cx.simulate_keystrokes("enter");
    assert_eq!(
        poll_witness(&sink),
        "gi\n",
        "the one press spent nothing: neither the suffix nor Escape's own byte reached the shell"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_stood_aside_rich_pane_forwards_escape(cx: &mut gpui::TestAppContext) {
    // The focus gate, the accept's twin: a stood-aside rich pane
    // routes nothing, so an Escape press with a suggestion showing is
    // the shell's own key, byte for byte - the ghost's dismiss is the
    // live pane's alone.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "rich-aside-escape", &config);
    let cx = &mut visual;
    terminal.lock().expect("engine lock").set_focused(false);
    assert!(
        !terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays stand aside"
    );

    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b\n",
        "a stood-aside rich pane forwards Escape while the engine shows {showing:?}: \
         the line gains the key's bytes and nothing of the suffix"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_native_escape_press_reaches_the_shell(cx: &mut gpui::TestAppContext) {
    // `native`, the default, claims no key: with the engine showing a
    // suggestion (which native never paints), an Escape press is the
    // shell's own key - the dismiss belongs to the rich overlay lane.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = request_config();
    config.input_menu = false;
    let (terminal, sink, showing, mut visual) = ghost_showing(cx, "native-escape", &config);
    let cx = &mut visual;

    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");

    assert_eq!(
        poll_witness(&sink),
        "gi\x1b\n",
        "in native an Escape press is the shell's own key while the engine shows {showing:?}"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- the focus gate across the drop-down's windows: the owner's
// 2026-11-29 report ("autocomplete does not work on tab 1 ... when I
// closed the terminal and comeback, but it works with tab 2") ---

/// The drawer's tab mount in miniature: one pane mounted at a time -
/// the active tab's - and the mounted one takes the keyboard by
/// construction, so a switch blurs the tab the user leaves. The
/// swap's repair is the shell's own (`Shell::render`): the outgoing
/// pane's handle outlives its element, so the active pane takes the
/// keyboard back before it renders.
struct TwoTabs {
    panes: [Entity<TerminalPane>; 2],
    active: usize,
}

impl gpui::Render for TwoTabs {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let active = self.panes[self.active].clone();
        if let Some(focused) = window.focused(cx)
            && active.read(cx).focus_handle() != focused
            && self
                .panes
                .iter()
                .any(|pane| pane.read(cx).focus_handle() == focused)
        {
            active.read(cx).focus_handle().focus(window, cx);
        }
        div().size_full().child(active)
    }
}

/// The engine's focus gate - the fact the ghost and the menu stand
/// aside on, whatever the grid holds.
fn reads_focused(terminal: &Arc<Mutex<Terminal>>) -> bool {
    terminal
        .lock()
        .expect("engine lock")
        .overlay_gates()
        .focused
}

/// The tab switch: `tab` mounts and takes the keyboard, the pane
/// left behind unmounts.
fn switch_to(cx: &mut gpui::VisualTestContext, host: &Entity<TwoTabs>, tab: usize) {
    cx.update(|_, cx| {
        host.update(cx, |host, cx| {
            host.active = tab;
            cx.notify();
        });
    });
    paint_frame(cx);
}

/// The window holds the keyboard, as a summoned drop-down's does -
/// and until it does, the test platform's window reports itself
/// inactive and no focus event of ours carries a path.
fn take_keyboard(cx: &mut gpui::VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    paint_frame(cx);
}

/// Two booted prompt-then-cat tabs: their engines, the host, and the
/// witness files.
type TwoPromptTabs = (
    Arc<Mutex<Terminal>>,
    Arc<Mutex<Terminal>>,
    Entity<TwoTabs>,
    [std::path::PathBuf; 2],
);

/// Two prompt-then-cat tabs on the two-tab host, booted and not yet
/// shown.
fn two_prompt_tabs(
    cx: &mut gpui::TestAppContext,
    config: &dropterm::core::config::DropTermConfig,
) -> TwoPromptTabs {
    let sinks = [
        std::env::temp_dir().join(format!("dropterm-rewire-first-{}.txt", std::process::id())),
        std::env::temp_dir().join(format!("dropterm-rewire-second-{}.txt", std::process::id())),
    ];
    let _ = std::fs::remove_file(&sinks[0]);
    let _ = std::fs::remove_file(&sinks[1]);
    cx.update(|cx| {
        let boot = |cx: &mut gpui::App, request: PaneRequest, id: TabId| {
            boot_pane(cx, config, request, None, id, None).expect("boot a tab")
        };
        let (first, first_pane) = boot(cx, prompt_then_cat(&sinks[0], config), TabId(0));
        let (second, second_pane) = boot(cx, prompt_then_cat(&sinks[1], config), TabId(1));
        let host = cx.new(|_| TwoTabs {
            panes: [first_pane, second_pane],
            active: 0,
        });
        (first, second, host, sinks)
    })
}

/// One show: the drop-down's window opens over the same tabs and
/// takes the keyboard; its context comes back to drive it.
fn summon(cx: &mut gpui::TestAppContext, host: &Entity<TwoTabs>) -> gpui::VisualTestContext {
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(600.), px(400.)),
                    })),
                    ..Default::default()
                },
                |_, _| host.clone(),
            )
        })
        .expect("open the drop-down's window");
    let mut shown = gpui::VisualTestContext::from_window(handle.into(), cx);
    take_keyboard(&mut shown);
    shown
}

#[gpui::test]
fn a_left_tab_suggests_again_once_a_new_window_hosts_it(cx: &mut gpui::TestAppContext) {
    // Every hide destroys the drop-down's window and every show opens
    // a new one, and a focus listener belongs to the window it was
    // registered on. Before the fix a pane wired once, into its first
    // window, so its engine's focus flag froze at whatever it read
    // when that window died: a tab the user left before the hide
    // stayed unfocused for the rest of the run - its ghost and menu
    // silent, its caret and keys untouched - while a tab never left,
    // or never shown, still read focused. The tab that ran the
    // program is simply the one the user tends to leave; the program
    // itself is no party to it.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = rich_config();
    let (first, second, host, sinks) = two_prompt_tabs(cx, &config);
    let mut shown = summon(cx, &host);
    let prompt_painted = |engine: &Terminal| {
        engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
    };
    paint_until(
        &mut shown,
        &first,
        prompt_painted,
        "the first tab's prompt never painted",
    );
    paint_frame(&mut shown);
    shown.simulate_keystrokes("g");
    shown.simulate_keystrokes("i");
    paint_until(
        &mut shown,
        &first,
        |engine| engine.suggestion().is_some() && prompt_painted(engine),
        "the typed prefix never showed a suggestion",
    );
    assert!(
        reads_focused(&first),
        "the pin's own stage: the first tab suggests, focused"
    );

    // Leaving the tab for the second: the blur lands through the
    // first window's listener.
    switch_to(&mut shown, &host, 1);
    assert!(
        !reads_focused(&first),
        "the pin's own stage: the left tab read unfocused in the first window"
    );

    // The hide, then the return: a new window hosts the same tabs.
    shown.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let mut returned = summon(cx, &host);

    // Back on the first tab - the user's return to the tab they left.
    switch_to(&mut returned, &host, 0);
    assert!(
        reads_focused(&first),
        "a left tab reads focused again in the window that now hosts it"
    );
    paint_until(
        &mut returned,
        &first,
        |engine| engine.suggestion().is_some(),
        "the ghost never returned to the left tab",
    );

    // The new window's listeners are live ones: leaving again blurs
    // there too, and returning focuses.
    switch_to(&mut returned, &host, 1);
    assert!(
        !reads_focused(&first),
        "leaving the tab in the new window blurs it there"
    );
    assert!(
        reads_focused(&second),
        "and the tab mounted in its place reads focused"
    );
    switch_to(&mut returned, &host, 0);
    assert!(
        reads_focused(&first),
        "returning to the tab in the new window focuses it there"
    );

    // The engines outlive the pin (the tab pin's own note).
    std::mem::forget(first);
    std::mem::forget(second);
    for sink in sinks {
        let _ = std::fs::remove_file(sink);
    }
}

// --- suggest-overlay SO-6: the overlays paint over the prompt row ---

/// The staged menu's rows: `count` history lines.
fn staged_rows(count: usize) -> Vec<dropterm::core::terminal::suggest::MenuCandidate> {
    use dropterm::core::terminal::suggest::SuggestionSource;
    (0..count)
        .map(|index| dropterm::core::terminal::suggest::MenuCandidate {
            label: format!("sleep-{index}"),
            suffix: String::new(),
            description: None,
            source: SuggestionSource::History,
        })
        .collect()
}

/// The engine's cell in logical pixels: (width, height).
fn cell_of(terminal: &Arc<Mutex<Terminal>>) -> (f32, f32) {
    let size = terminal.lock().expect("engine lock").size();
    (size.cell_width, size.cell_height)
}

/// The staged menu's panel as the layout names it: whole cells wide,
/// `rows` rows tall at the density, no hint.
fn staged_panel_size(cell: (f32, f32), rows: usize, compact: bool) -> gpui::Size<Pixels> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a staged row count is far below f32's mantissa: exact"
    )]
    let height = rows as f32 * dropterm::core::terminal::suggest::menu_row_height(cell.1, compact);
    gpui::size(px(67. * cell.0), px(height))
}

/// A rich-mode config at the density, the popup off.
fn rich_at_density(compact: bool) -> dropterm::core::config::DropTermConfig {
    dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Rich,
        input_compact_rows: compact,
        ..request_config()
    }
}

/// Boot a pane in `config` over `argv` — its program the session
/// leader's own, so no child ever holds the foreground — in a window
/// 900 px wide and `height` tall, focused, with the visual context to
/// drive it. The boot rides the pump hand-off (pty-gate-harness): no
/// pump task exists, and the trayed receiver comes back with the pane
/// for the waits that drain it.
#[expect(
    clippy::type_complexity,
    reason = "the boot's whole return: the engine, the pane, its trayed event receiver, and the visual context — a param struct would hide the helper's one-shot shape"
)]
fn pane_over(
    cx: &mut gpui::TestAppContext,
    argv: &[&str],
    config: &dropterm::core::config::DropTermConfig,
    height: f32,
) -> (
    Arc<Mutex<Terminal>>,
    gpui::Entity<TerminalPane>,
    mpsc::UnboundedReceiver<(TabId, TermEvent)>,
    gpui::VisualTestContext,
) {
    cx.update(gpui_component::init);
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: argv[0].to_string(),
                args: argv[1..].iter().map(|arg| (*arg).to_string()).collect(),
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let events = take_boot_events();
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(height)),
                    })),
                    ..Default::default()
                },
                |_, _| pane.clone(),
            )
        })
        .expect("open the pane's window");
    let mut visual = gpui::VisualTestContext::from_window(handle.into(), cx);
    let cx = &mut visual;
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane.read(cx).focus_handle(), cx);
    });
    (terminal, pane, events, visual)
}

/// The menu panel's quad in the scene, its box in logical pixels: a
/// quad of the given size. `None` when no quad of that shape was
/// painted.
fn panel_quad(
    cx: &mut gpui::VisualTestContext,
    size: gpui::Size<Pixels>,
) -> Option<(gpui::Point<Pixels>, gpui::Size<Pixels>)> {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let near = |got: f32, want: f32| (got - want * scale).abs() <= 0.75 * scale;
        window
            .rendered_scene()
            .quads
            .iter()
            .find(|quad| {
                near(quad.bounds.size.width.as_f32(), size.width.as_f32())
                    && near(quad.bounds.size.height.as_f32(), size.height.as_f32())
            })
            .map(|quad| {
                (
                    gpui::Point {
                        x: px(quad.bounds.origin.x.as_f32() / scale),
                        y: px(quad.bounds.origin.y.as_f32() / scale),
                    },
                    gpui::Size {
                        width: px(quad.bounds.size.width.as_f32() / scale),
                        height: px(quad.bounds.size.height.as_f32() / scale),
                    },
                )
            })
    })
}

/// Scene quads snap to whole device pixels (the test window runs at
/// scale 2), so a cell-derived box reads within a pixel of the
/// layout's own: the pins' comparison tolerance.
fn assert_box_near(
    got: (gpui::Point<Pixels>, gpui::Size<Pixels>),
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    what: &str,
) {
    let near = |a: f32, b: f32| (a - b).abs() <= 1.;
    assert!(
        near(got.0.x.as_f32(), x)
            && near(got.0.y.as_f32(), y)
            && near(got.1.width.as_f32(), w)
            && near(got.1.height.as_f32(), h),
        "{what}: got {got:?}, the layout's box ({x}, {y}, {w}, {h})"
    );
}

/// Stage a showing menu on a live pane: the prompt-start mark makes
/// the overlays live, the engine's seam opens the menu.
fn stage_a_showing_menu(terminal: &Arc<Mutex<Terminal>>, rows: usize) {
    terminal.lock().expect("engine lock").note_prompt_start();
    assert!(
        terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays are live"
    );
    terminal
        .lock()
        .expect("engine lock")
        .stage_menu(staged_rows(rows));
}

/// The staged two-row menu's panel where the rule puts it, at the
/// density: above the prompt row when it fits there, otherwise below
/// it, at the pane's left edge plus a cell, whole cells wide.
fn assert_panel_placement(cx: &mut gpui::TestAppContext, compact: bool, cursor_down: bool) {
    cx.update(|cx| cx.background_executor().allow_parking());
    let (argv, row): (&[&str], i32) = if cursor_down {
        // Ten newlines put the cursor ten rows down; `sleep` is the
        // session leader.
        (
            &[
                "/bin/sh",
                "-c",
                "printf '\\n\\n\\n\\n\\n\\n\\n\\n\\n\\n'; exec sleep 60",
            ],
            10,
        )
    } else {
        (&["/bin/sleep", "60"], 0)
    };
    let (terminal, _pane, _events, mut visual) =
        pane_over(cx, argv, &rich_at_density(compact), 600.);
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| engine.term.lock().grid().cursor.point.line.0 == row,
        "the cursor never reached its row",
    );
    let cell = cell_of(&terminal);
    let size = staged_panel_size(cell, 2, compact);
    stage_a_showing_menu(&terminal, 2);
    paint_frame(cx);
    let got = panel_quad(cx, size).expect("the panel's quad is in the scene");
    #[expect(
        clippy::cast_precision_loss,
        reason = "a cursor row is far below f32's mantissa: exact"
    )]
    let prompt_row_top = row as f32 * cell.1;
    let wanted = if cursor_down {
        prompt_row_top - size.height.as_f32()
    } else {
        cell.1
    };
    assert_box_near(
        got,
        cell.0,
        wanted,
        size.width.as_f32(),
        size.height.as_f32(),
        if cursor_down {
            "above the prompt row, its foot on the row's top: whole cells wide, at the pane's left edge plus a cell"
        } else {
            "below the prompt row, no room over the screen's first row: whole cells wide, at the pane's left edge plus a cell"
        },
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn the_menu_panel_paints_above_the_prompt_row_when_it_fits(cx: &mut gpui::TestAppContext) {
    assert_panel_placement(cx, false, true);
}

#[gpui::test]
fn the_menu_panel_paints_above_the_prompt_row_at_the_compact_density(
    cx: &mut gpui::TestAppContext,
) {
    assert_panel_placement(cx, true, true);
}

#[gpui::test]
fn the_menu_panel_paints_below_a_top_prompt_row(cx: &mut gpui::TestAppContext) {
    // A fresh tab's first prompt: the cursor on the screen's first
    // row, no room over it, the panel under the prompt row.
    assert_panel_placement(cx, false, false);
}

#[gpui::test]
fn the_menu_panel_paints_below_a_top_prompt_row_at_the_compact_density(
    cx: &mut gpui::TestAppContext,
) {
    assert_panel_placement(cx, true, false);
}

#[gpui::test]
fn the_menu_panel_never_passes_half_the_pane(cx: &mut gpui::TestAppContext) {
    // The budget is the pane's (SO-10): a twelve-row menu shows one
    // comfortable row (three compact) on a 160 px window, six (eight,
    // the ceiling) on 600, and eight on 1200 — never the twelve
    // carried, never past half the pane, never outside it.
    let cases: [(f32, usize, usize); 3] = [(160., 1, 3), (600., 6, 8), (1200., 8, 8)];
    for (height, comfortable, compact) in cases {
        for (density, rows) in [(false, comfortable), (true, compact)] {
            cx.update(|cx| cx.background_executor().allow_parking());
            let (terminal, _pane, _events, mut visual) =
                pane_over(cx, &["/bin/sleep", "60"], &rich_at_density(density), height);
            let cx = &mut visual;
            paint_frame(cx);
            let cell = cell_of(&terminal);
            stage_a_showing_menu(&terminal, 12);
            paint_frame(cx);
            let size = staged_panel_size(cell, rows, density);
            let (origin, painted) = panel_quad(cx, size).unwrap_or_else(|| {
                panic!(
                    "the panel's quad is in the scene: a {height} px window shows {rows} rows (compact = {density})"
                )
            });
            assert_box_near(
                (origin, painted),
                cell.0,
                cell.1,
                size.width.as_f32(),
                size.height.as_f32(),
                "under the top prompt row: the afforded rows tall",
            );
            assert!(
                painted.height.as_f32() <= height / 2. + 1.,
                "never past half the {height} px pane: {painted:?}"
            );
            assert!(
                terminal.lock().expect("engine lock").menu_visible_rows() == rows,
                "the pin's own stage: the served budget is {rows}"
            );
            std::mem::forget(terminal);
        }
    }
}

#[gpui::test]
fn no_menu_panel_paints_in_native_or_on_a_stood_aside_pane(cx: &mut gpui::TestAppContext) {
    // The overlays are the live rich pane's alone: a staged menu
    // paints nothing in `native`, and nothing on a rich pane whose
    // zone is unfed; the same pane paints it the moment the overlays
    // go live (the control).
    cx.update(|cx| cx.background_executor().allow_parking());
    let native_config = dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Native,
        ..request_config()
    };

    let (native, _pane, _events, mut visual) =
        pane_over(cx, &["/bin/sleep", "60"], &native_config, 600.);
    let cx = &mut visual;
    let size = staged_panel_size(cell_of(&native), 2, false);
    native.lock().expect("engine lock").note_prompt_start();
    native
        .lock()
        .expect("engine lock")
        .stage_menu(staged_rows(2));
    assert!(
        native.lock().expect("engine lock").menu_is_open(),
        "the pin's own stage: the engine's menu is open"
    );
    paint_frame(cx);
    assert!(
        panel_quad(cx, size).is_none(),
        "in native no overlay paints, whatever the engine's menu holds"
    );
    std::mem::forget(native);

    let (rich, _pane, _events, mut visual) =
        pane_over(cx, &["/bin/sleep", "60"], &rich_at_density(false), 600.);
    let cx = &mut visual;
    {
        // The staged menu rides its wakeup (pty-gate-harness):
        // production stages a menu only inside an update pass a
        // Wakeup demanded, so the direct stage stages the wakeup too
        // — the paint path's `needs_update` gate, without which the
        // update's close leg never runs. The pre-harness pump
        // supplied this only by accident (a leftover boot wakeup),
        // which is exactly the flake this test carried.
        let mut engine = rich.lock().expect("engine lock");
        engine.stage_menu(staged_rows(2));
        engine.needs_update = true;
    }
    assert!(
        !rich.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: an unfed zone stands the overlays aside"
    );
    paint_frame(cx);
    assert!(
        panel_quad(cx, size).is_none(),
        "a stood-aside rich pane paints no overlay"
    );
    // The close rides the pane's own update pass; under suite-
    // parallel load one frame's park can miss it, so the frame
    // repeats until the staged menu is spent (the paint_until
    // harness' own pattern) — the pin is that the close happens
    // while the pane stands aside, never that it lands in one frame.
    paint_until(
        cx,
        &rich,
        |t| !t.menu_is_open(),
        "the gates' close spent the staged menu while the pane stood aside",
    );
    rich.lock().expect("engine lock").note_prompt_start();
    rich.lock().expect("engine lock").stage_menu(staged_rows(2));
    paint_frame(cx);
    assert!(
        panel_quad(cx, size).is_some(),
        "the control: a staged menu paints once the overlays are live"
    );
    std::mem::forget(rich);
}

#[gpui::test]
fn an_ellipsized_run_never_exceeds_its_box_nor_splits_a_character(cx: &mut gpui::TestAppContext) {
    // The menu's texts cut with an ellipsis (suggest-overlay SO-11),
    // through the engine's own truncation over the real text system:
    // a run wider than its box comes back narrower than the box, whole
    // characters off its front, the marker at its end; a run that fits
    // comes back whole; a box without the room for the marker alone
    // gets nothing.
    cx.update(gpui_component::init);
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(200.), px(60.)),
                    })),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| PureApp),
            )
        })
        .expect("open the probe window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.update(|window, _| {
        let text_system = window.text_system();
        let family = crate::terminal::host::resolve_family(text_system, None);
        let font = gpui::Font {
            family: family.into(),
            ..gpui::Font::default()
        };
        let font_px = px(14.);
        let label = "git status --short --branch --verbose";
        let whole = shape_overlay_line(label, &font, gpui::black(), font_px, window);
        let natural = whole.width.as_f32();

        let half = px(natural * 0.5);
        let cut = shape_overlay_line_fitting(label, &font, gpui::black(), font_px, half, window)
            .expect("a box half the label's width gets the cut label");
        assert!(
            cut.width < half,
            "the cut run fits its box: {} under {half:?}",
            cut.width
        );
        let text = cut.text.to_string();
        let kept = text
            .strip_suffix('…')
            .unwrap_or_else(|| panic!("the marker names the cut: {text:?}"));
        assert!(
            label.starts_with(kept)
                && kept.chars().count() > 0
                && kept.chars().count() < label.chars().count(),
            "whole characters off the front, never a split one: {kept:?}"
        );

        let roomy = px(natural + 1.);
        let fits = shape_overlay_line_fitting(label, &font, gpui::black(), font_px, roomy, window)
            .expect("a box with the room gets the whole label");
        assert_eq!(fits.text.as_ref(), label, "a fitting run comes back whole");
        assert_eq!(fits.width, whole.width);

        let marker = shape_overlay_line("…", &font, gpui::black(), font_px, window);
        let tiny = shape_overlay_line_fitting(
            label,
            &font,
            gpui::black(),
            font_px,
            marker.width * 0.5,
            window,
        );
        assert!(
            tiny.is_none(),
            "a box without the room for the marker alone gets nothing"
        );
    });
}

#[expect(
    clippy::too_many_lines,
    reason = "one pane's whole overlay lane through its own paint clock — the boot, the run, the ghost, the menu, and the scene read are one piece of evidence"
)]
#[gpui::test]
fn the_overlays_paint_over_the_shells_line(cx: &mut gpui::TestAppContext) {
    // The evidence pin, pty-driven: bash in rich mode, `sleep 15`
    // then `sleep 30` run, `sl` dispatched for the ghost, then `slee`
    // and Tab. The echo lands on the shell's own row, the ghost's
    // walk-log row appears, the Tab types the shared letter and
    // leaves the menu standing over the rows left, and the panel's
    // quad is in the scene. The store's
    // toggle is off, so the run commits to the tab's ring alone and
    // never to the owner's history file.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = rich_config();
    config.autosuggestions_history_context = false;
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/bash".to_string(),
                args: vec!["--norc".to_string(), "-i".to_string()],
                cwd: None,
                env: std::collections::HashMap::from([
                    ("PS1".to_string(), "P$ ".to_string()),
                    ("TERM".to_string(), "xterm-256color".to_string()),
                ]),
                spawned_as: "bash".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let mut events = take_boot_events();
    let pane_read = pane.clone();
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| pane,
            )
        })
        .expect("open the pane's window");
    let mut visual = gpui::VisualTestContext::from_window(handle.into(), cx);
    let cx = &mut visual;
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane_read.read(cx).focus_handle(), cx);
    });
    let prompt_painted = |engine: &Terminal| {
        engine.with_buffer(|buffer| {
            buffer
                .lines
                .iter()
                .any(|line| line.text().trim_end().ends_with("P$"))
        })
    };
    let ghost_logged = |cx: &mut gpui::VisualTestContext| -> Option<String> {
        cx.update(|_, cx| {
            pane_read
                .read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .ghost
                .clone()
        })
    };
    let menu_logged = |cx: &mut gpui::VisualTestContext| -> Option<(usize, usize)> {
        cx.update(|_, cx| pane_read.read(cx).walk_log.lock().expect("walk log").menu)
    };

    paint_until_drained(
        cx,
        &terminal,
        &pane_read,
        &mut events,
        prompt_painted,
        "the first prompt never painted",
    );
    frame_drained(cx, &pane_read, &mut events);

    // Each command typed, its echo landed, then run and interrupted:
    // the run commits to the tab's ring (the capture refreshes on an
    // idle update that observes the echoed line, so the Enter is its
    // own write), and the prompt returns. Two commands share `sleep
    // `, so the Tab below types their shared letters and leaves both
    // rows standing (at `slee`, where the PATH name `sleep` shares
    // the letter too; at `sl` the catalog's other names disagree, and
    // a Tab there is the shell's own).
    let mut run_and_interrupt = |cx: &mut gpui::VisualTestContext, command: &'static str| {
        terminal
            .lock()
            .expect("engine lock")
            .input_no_scroll(command.as_bytes().to_vec());
        paint_until_drained(
            cx,
            &terminal,
            &pane_read,
            &mut events,
            |engine| engine.typed_text() == command,
            "the typed command never echoed",
        );
        terminal
            .lock()
            .expect("engine lock")
            .input_no_scroll(&b"\r"[..]);
        paint_until_drained(
            cx,
            &terminal,
            &pane_read,
            &mut events,
            Terminal::foreground_child_running,
            "sleep never took the foreground",
        );
        // One frame past the poll's first sight of the child: the
        // history commit rides an update that observes it running, and
        // the poll can return before any frame has looked (the engine
        // harness's own lesson).
        frame_drained(cx, &pane_read, &mut events);
        terminal
            .lock()
            .expect("engine lock")
            .input_no_scroll(&b"\x03"[..]);
        paint_until_drained(
            cx,
            &terminal,
            &pane_read,
            &mut events,
            |engine| !engine.foreground_child_running(),
            "SIGINT never returned the prompt",
        );
    };
    run_and_interrupt(cx, "sleep 15");
    run_and_interrupt(cx, "sleep 30");
    paint_until_drained(
        cx,
        &terminal,
        &pane_read,
        &mut events,
        |engine| prompt_painted(engine) && engine.typed_text().is_empty(),
        "the bare prompt never stood on the shell's row",
    );
    assert!(
        terminal.lock().expect("engine lock").overlays_live(),
        "the pin's own stage: the overlays are live at the shell's prompt"
    );

    cx.simulate_keystrokes("s");
    cx.simulate_keystrokes("l");
    paint_until_drained(
        cx,
        &terminal,
        &pane_read,
        &mut events,
        |engine| engine.suggestion() == Some("eep 30"),
        "the ghost never showed the recorded command's remainder",
    );
    assert_eq!(
        ghost_logged(cx).as_deref(),
        Some("eep 30"),
        "the ghost's walk-log row: `dropterm: pane ghost now \"eep 30\" (6 cells past the caret)`"
    );
    println!("dropterm: evidence: pane ghost now \"eep 30\" (6 cells past the caret)");

    cx.simulate_keystrokes("e");
    cx.simulate_keystrokes("e");
    paint_until_drained(
        cx,
        &terminal,
        &pane_read,
        &mut events,
        |engine| engine.typed_text() == "slee",
        "`slee` never echoed",
    );
    cx.simulate_keystrokes("tab");
    // The Tab typed `p` and left the list over the rows left.
    paint_until_drained(
        cx,
        &terminal,
        &pane_read,
        &mut events,
        |engine| engine.typed_text() == "sleep",
        "the Tab never typed the shared letter",
    );
    let (rows, selected) = {
        let engine = terminal.lock().expect("engine lock");
        assert!(
            engine.menu_is_open(),
            "the Tab's fill left the menu standing over the rows left"
        );
        (engine.menu_rows().len(), engine.menu_selected())
    };
    assert!(
        rows >= 2,
        "both recorded commands stand in the list ({rows} rows)"
    );
    frame_drained(cx, &pane_read, &mut events);
    assert_eq!(
        menu_logged(cx),
        Some((rows, selected)),
        "the menu's walk-log row: `dropterm: pane menu now {rows} rows (selected {selected})`"
    );
    // The panel is the visible window tall (the pane's row budget),
    // the hint line over it when a spec carries the command, whole
    // cells wide.
    let (cell_w, cell_h) = cell_of(&terminal);
    let (visible, hint_h) = {
        let engine = terminal.lock().expect("engine lock");
        (
            suggest::menu_visible_window(engine.menu_scroll(), rows, engine.menu_visible_rows())
                .len(),
            engine.menu_hint_line().map_or(0., |_| {
                dropterm::core::terminal::suggest::menu_hint_height(cell_h)
            }),
        )
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "the visible row count is the menu's budget (<=8), exact in f32"
    )]
    let panel_h =
        visible as f32 * dropterm::core::terminal::suggest::menu_row_height(cell_h, false) + hint_h;
    let (origin, size) = panel_quad(cx, gpui::size(px(67. * cell_w), px(panel_h)))
        .expect("the panel's quad is in the scene");
    println!(
        "dropterm: evidence: pane menu now {rows} rows (selected {selected}), {visible} visible, the panel {:?} at ({}, {})",
        size,
        origin.x.as_f32(),
        origin.y.as_f32()
    );

    std::mem::forget(terminal);
}

/// One top-level function's source, from its header through its
/// closing brace at the module's indentation.
fn function_source<'a>(source: &'a str, header: &str) -> &'a str {
    let start = source
        .find(header)
        .unwrap_or_else(|| panic!("the source carries {header}"));
    let end = start
        + source[start..]
            .find("\n}\n")
            .unwrap_or_else(|| panic!("{header} closes at the top level"))
        + "\n}\n".len();
    &source[start..end]
}

#[test]
fn the_menus_paint_holds_no_pixel_of_its_own() {
    // Every size the menu paints with comes out of the layout
    // (suggest-overlay SO-11): the paint, its run placer, and its
    // fitting shaper name no `px(<literal>)`. The cell sizes
    // everything; a literal here would be a size the font cannot
    // scale.
    let source = include_str!("../view.rs");
    for header in [
        "fn paint_menu(",
        "fn place_run(",
        "fn shape_overlay_line_fitting(",
    ] {
        let body = function_source(source, header);
        for (index, _) in body.match_indices("px(") {
            let next = body[index + "px(".len()..]
                .chars()
                .next()
                .expect("a token after px(");
            assert!(
                !next.is_ascii_digit(),
                "{header}: a pixel literal of the paint's own: {:?}",
                &body[index..(index + 24).min(body.len())]
            );
        }
    }
}

/// The boot's half of the per-profile pane options: `boot_pane`
/// resolves the request's recorded profile id against the config and
/// hands the profile to the one options builder, so a pane under a
/// profile spawns with its overrides and a plain tab, or a dangling
/// id, with the global set. The boot seats a real PTY (the
/// pty-test-gate class), so the pin reads the wiring.
#[test]
fn boot_pane_hands_the_options_builder_the_requests_own_profile() {
    let source = include_str!("../view.rs");
    let body = function_source(source, "pub(crate) fn boot_pane(");
    let resolve = body
        .find("dropterm::core::profile::find(&config.profiles, id)")
        .expect("the boot resolves the request's profile id against the config");
    let hand = body
        .find("suggest::pane_options(config, specs_table, profile)")
        .expect("the boot hands the builder the resolved profile");
    assert!(
        resolve < hand,
        "the profile is resolved before it is handed over"
    );
}

// --- the covering report's third telling: a pasted path hides
// until a backspace redraws the line ---

#[gpui::test]
#[expect(
    clippy::too_many_lines,
    reason = "one pane's whole lifecycle through its own paint clock — the boot, the prompt wait, both paste shapes, the backspace redraw, and the shell-exit teardown are one scene"
)]
fn pasted_paths_read_on_the_painted_prompt_line(cx: &mut gpui::TestAppContext) {
    // The hidden-paste report's headless pin, the text half. The
    // boot defect was real — the app never set `TERM` for its
    // ptys, so a desktop-launched drop-down handed its shells a
    // GUI session's empty `TERM` and readline degraded (bracketed
    // paste off, conservative redraws) — but it was only half the
    // veil: with a real TERM the pasted line still vanished,
    // because bash's bracketed-paste preview draws wholly in SGR-7
    // reverse video and the pane's row painter dropped run
    // backgrounds (the pixels half lives in
    // `reverse_video_rows_paint_their_highlight_band`). This test
    // pins the text half: under the environment the fixed boot
    // guarantees — a real TERM — bash's bracketed paste rides and
    // the preview's characters paint whole across wrapped rows.
    // The walk rows own the boot-side half (a pane's `$TERM`
    // answers `alacritty` or `xterm-256color`).
    cx.update(gpui_component::init);
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            // The PI test's own pty shape, hand-resolved past
            // `for_command` (whose wrap exists for the real app's
            // command-then-shell seats), carrying the TERM the
            // fixed boot guarantees: an interactive bash with a
            // known prompt, straight onto the pane.
            let request = PaneRequest {
                program: "/bin/bash".to_string(),
                args: vec!["--norc".to_string(), "-i".to_string()],
                cwd: None,
                env: std::collections::HashMap::from([
                    ("PS1".to_string(), "P$ ".to_string()),
                    ("TERM".to_string(), "xterm-256color".to_string()),
                ]),
                spawned_as: "bash".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let mut events = take_boot_events();
    let pane_read = pane.clone();
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| pane,
            )
        })
        .expect("open the pane's window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);

    // The paint clock (frame_drained, the pane's pump stand-in ahead
    // of each refresh-then-draw). The assertion channel is the WALK
    // LOG — what the paint actually shaped, not the engine's rows
    // (the PTY reader updates the grid ahead of any paint, so engine
    // truth can race ahead of pixels; the walk log cannot).
    let painted = |cx: &mut gpui::VisualTestContext, needle: &str| {
        cx.update(|_, cx| {
            pane_read
                .read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .rows
                .iter()
                .any(|row| row.contains(needle))
        })
    };
    // The wrapped shape: a row that fills the grid's whole width
    // continues at the next row's first cell, so the trimmed rows
    // joined hold a wrapped line's full text.
    let painted_wrapped = |cx: &mut gpui::VisualTestContext, needle: &str| {
        cx.update(|_, cx| {
            let joined: String = pane_read
                .read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .rows
                .iter()
                .map(|row| row.trim_end())
                .collect::<Vec<_>>()
                .join("");
            joined.contains(needle)
        })
    };
    let wait_painted = |cx: &mut gpui::VisualTestContext,
                        needle: &str,
                        events: &mut mpsc::UnboundedReceiver<(TabId, TermEvent)>|
     -> Vec<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            frame_drained(cx, &pane_read, events);
            if painted(cx, needle) {
                return Vec::new();
            }
            if std::time::Instant::now() >= deadline {
                return cx.update(|_, cx| {
                    pane_read
                        .read(cx)
                        .walk_log
                        .lock()
                        .expect("walk log")
                        .rows
                        .clone()
                });
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    let missed = wait_painted(cx, "P$", &mut events);
    assert!(
        missed.is_empty(),
        "the first prompt never painted: {missed:?}"
    );

    // The paste, both shapes. Fitting: the real paste-cache
    // path's own length. Over-width: past the grid's width — the
    // bracketed-paste preview paints the WHOLE text (wrapped over
    // rows), never a scrolled window that hides its head.
    let fits = "/home/jpt/.cache/dropterm/paste/paste-20261119-101010-1.png";
    terminal.lock().expect("engine lock").paste(fits);
    let missed = wait_painted(cx, fits, &mut events);
    assert!(
        missed.is_empty(),
        "the fitting pasted path never painted: {missed:?}"
    );

    // A clean line for the over-width shape (^U), then the paste.
    let engine = terminal.lock().expect("engine lock");
    engine.input_scroll(&b"\x15"[..]);
    drop(engine);
    let missed = wait_painted(cx, "P$ ", &mut events);
    assert!(
        missed.is_empty(),
        "the cleared prompt never painted: {missed:?}"
    );
    let long = format!("/tmp/paste-20261119-{}.png", "x".repeat(160));
    terminal.lock().expect("engine lock").paste(&long);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        frame_drained(cx, &pane_read, &mut events);
        if painted_wrapped(cx, &long) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the over-width pasted path must paint whole (the bracketed-paste \
                 preview), not hide behind a scrolled window: {:?}",
            cx.update(|_, cx| {
                pane_read
                    .read(cx)
                    .walk_log
                    .lock()
                    .expect("walk log")
                    .rows
                    .clone()
            })
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(
        missed.is_empty(),
        "the over-width pasted path must paint whole (the bracketed-paste              preview), not hide behind a scrolled window: {missed:?}"
    );

    // The report's own reveal, still whole after it: one
    // backspace redraws the line (a char shorter at the tail)
    // and the path stays on the painted rows.
    let engine = terminal.lock().expect("engine lock");
    engine.input_scroll(&b"\x7f"[..]);
    drop(engine);
    let shortened = format!("/tmp/paste-20261119-{}.pn", "x".repeat(160));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        frame_drained(cx, &pane_read, &mut events);
        if painted_wrapped(cx, &shortened) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the backspace redraw must keep the pasted path painted: {:?}",
            cx.update(|_, cx| {
                pane_read
                    .read(cx)
                    .walk_log
                    .lock()
                    .expect("walk log")
                    .rows
                    .clone()
            })
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // Teardown: the gpui test scheduler demands determinism, and
    // the pane's PTY reader thread keeps scheduling wakeups while
    // its shell lives. Exit bash and let the reader drain to EOF
    // before the test ends.
    let engine = terminal.lock().expect("engine lock");
    engine.input_scroll(&b"\x15"[..]); // ^U: the line is the pasted path; exit needs it clear
    engine.input_scroll("exit\r".as_bytes());
    drop(engine);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while {
        cx.run_until_parked();
        terminal
            .lock()
            .expect("engine lock")
            .foreground_child_running()
    } {
        assert!(
            std::time::Instant::now() < deadline,
            "the pane's shell never exited for teardown"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // The reader's own endgame (its EIO wakeup and final
    // bookkeeping) lands after the child's reap; settle until a
    // full quiet second passes so the scheduler never sees the
    // reader thread again.
    let quiet_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let quiet = std::time::Instant::now();
    while std::time::Instant::now() < quiet_deadline {
        cx.run_until_parked();
        if quiet.elapsed() >= std::time::Duration::from_secs(1) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

// --- the veil's pixels: a reverse-video span paints its block ---

#[gpui::test]
fn reverse_video_rows_paint_their_highlight_band(cx: &mut gpui::TestAppContext) {
    // The hidden-paste veil, pixels side. bash's bracketed-paste
    // preview draws wholly in SGR-7 reverse video (a pty probe
    // holds the bytes: `\x1b[7m`…text…`\x1b[27m`, and the
    // backspace redraw plain — the report's own reveal), so the
    // pane's row painter owes every run background a pass under
    // its glyphs: gpui's `ShapedLine::paint` paints glyphs,
    // underlines and strikes only, and without the pane's own
    // `paint_background` call an INVERSE cell's glyphs paint in
    // the swapped foreground — the pane background — over the
    // pane background. Text and caret present, line reading as
    // blank. This pins real rasterized pixels: the reversed span
    // must hold a solid highlight block as wide as its three
    // cells — the block caret is one cell and cannot counterfeit
    // three.
    cx.update(gpui_component::init);
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest::for_command(
                &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                None,
                &config,
                &[],
            );
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let mut events = take_boot_events();
    let pane_read = pane.clone();
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| pane,
            )
        })
        .expect("open the pane's window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);

    // The paint clock (frame_drained, the pane's pump stand-in ahead
    // of each refresh-then-draw).
    // Feed the pane's shell a printf whose output is Q, a
    // three-cell reverse span, E — output, not echoed input: the
    // bytes pass back through the pty into the grid.
    terminal
        .lock()
        .expect("engine lock")
        .input_scroll("printf 'Q\u{1b}[7mWWW\u{1b}[27mE'\r".as_bytes());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        frame_drained(cx, &pane_read, &mut events);
        let painted = cx.update(|_, cx| {
            pane_read
                .read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .rows
                .iter()
                .any(|row| row.contains("QWWWE"))
        });
        if painted {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the reverse span never painted: {:?}",
            cx.update(|_, cx| {
                pane_read
                    .read(cx)
                    .walk_log
                    .lock()
                    .expect("walk log")
                    .rows
                    .clone()
            })
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // One more frame, then the scene itself: the rendered frame's
    // quads must hold the reversed span's background — a block
    // one cell tall and about three cells wide (the block caret
    // is a single cell and cannot counterfeit two more). The
    // raster path (`Window::render_to_image`) needs a headless
    // renderer this gpui-pre only configures on macOS, so the
    // scene walk — the tab-bar caret test's own channel — is the
    // pane's pixel truth on Linux. Quads ride scaled pixels; the
    // engine's cell metrics ride logical — one scale factor
    // reconciles them.
    frame_drained(cx, &pane_read, &mut events);
    let cell_w = terminal.lock().expect("engine lock").size().cell_width;
    let cell_h = terminal.lock().expect("engine lock").size().cell_height;
    let (block, quad_count) = cx.update(|window, _| {
        let scale = window.scale_factor();
        let quads = &window.rendered_scene().quads;
        (
            quads.iter().any(|quad| {
                quad.bounds.size.width.as_f32() >= 1.8 * cell_w * scale
                    && (quad.bounds.size.height.as_f32() - cell_h * scale).abs() <= 2. * scale
            }),
            quads.len(),
        )
    });
    assert!(
        block,
        "the reverse span's background quad never painted ({quad_count} quads \
             in the frame, none one cell tall and ≥ two cells wide) — the pane \
             painted its glyphs but not the run's background, the hidden-paste \
             veil"
    );
}

// --- select-accuracy S1: the release expands its sides ---

#[gpui::test]
#[expect(
    clippy::too_many_lines,
    reason = "one pane's whole gesture scene — the boot, the URL's paint wait, the drag's staging, the release, and the WYSIWYG witness pair are one story"
)]
fn a_released_drag_includes_both_boundary_cells(cx: &mut gpui::TestAppContext) {
    // The owner's report: a drag from the right half of a URL's
    // first cell to the left half of its last kept copying
    // `ttp://…dropter` — both boundary cells dropped. Alacritty's
    // `range_simple` drops a Right-anchored start's own cell and a
    // Left-ended release's own cell (the selection.rs pin); the
    // pane's release must expand the standing selection's sides so
    // the overlay and a Copy read every touched cell. Staged here
    // the way the gesture handlers stage it (viewport point +
    // side), released through the pane's own release path, and
    // witnessed by both the range the overlay paints and the
    // string a Copy takes — the WYSIWYG pair.
    cx.update(gpui_component::init);
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/sh".to_string(),
                // Output only, then park: the URL lands alone on
                // its row and the sleep keeps the shell (and the
                // engine's reader) alive past the pin's end.
                args: vec![
                    "-c".to_string(),
                    "printf 'http://0.0.0.0:4000/dropterm/\\n'; sleep 30".to_string(),
                ],
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let mut events = take_boot_events();
    let pane_read = pane.clone();
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| pane,
            )
        })
        .expect("open the pane's window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);

    // The paint clock (the reverse-video pin's own shape): the
    // gesture stages on painted content, so the URL must be in the
    // grid first — and the walk log names the display row it sits
    // on, the very row a pointer drag would land on.
    let url = "http://0.0.0.0:4000/dropterm/";
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let url_row = loop {
        frame_drained(cx, &pane_read, &mut events);
        let row = cx.update(|_, cx| {
            pane_read
                .read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .rows
                .iter()
                .position(|row| row.starts_with(url))
        });
        if let Some(row) = row {
            break row;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the URL never painted: {:?}",
            cx.update(|_, cx| {
                pane_read
                    .read(cx)
                    .walk_log
                    .lock()
                    .expect("walk log")
                    .rows
                    .clone()
            })
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    };

    // The reported gesture's exact shape, staged as on_press and
    // on_left_drag stage it: the press landed on the RIGHT half of
    // the cell at column 2, the release on the LEFT half of the
    // cell at column 9.
    {
        let terminal = terminal.lock().expect("engine lock");
        let start =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(url_row, Column(2)));
        let end =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(url_row, Column(9)));
        let mut drag = alacritty_terminal::selection::Selection::new(
            alacritty_terminal::selection::SelectionType::Simple,
            start,
            alacritty_terminal::index::Side::Right,
        );
        drag.update(end, alacritty_terminal::index::Side::Left);
        terminal.term.lock().selection = Some(drag);
    }

    // The release itself, through the pane's own path.
    cx.update(|_, cx| {
        pane_read.update(cx, |pane, cx| {
            pane.on_release(
                gpui::MouseButton::Left,
                gpui::Point::default(),
                gpui::Modifiers::default(),
                cx,
            );
        });
    });

    // The WYSIWYG pair after the release: the range the overlay
    // paints and the string a Copy takes both include the anchored
    // and released cells.
    let (range, copied) = {
        let terminal = terminal.lock().expect("engine lock");
        let term = terminal.term.lock();
        (
            term.selection.as_ref().and_then(|sel| sel.to_range(&term)),
            term.selection_to_string(),
        )
    };
    assert_eq!(
        range.map(|r| (r.start.column.0, r.end.column.0)),
        Some((2, 9)),
        "the released range must include the anchored cell 2 and the released cell 9"
    );
    assert_eq!(
        copied.as_deref(),
        Some(&url[2..10]),
        "Copy takes both boundary cells — the un-expanded release drops them \
             (the owner's `ttp://…dropter` copies)"
    );

    // The engine outlives the pin (the tab pin's own note: dropping
    // it here closes the PTY, whose reader-thread exit wakes the
    // pump from a foreign thread and trips the gpui test
    // scheduler's determinism gate at teardown).
    std::mem::forget(terminal);
}

// --- the context menu's site (context-menu-rows, CM4) ---

/// The site a menu open reads off a real pane: the word under the
/// clicked cell, the standing selection as Copy takes it, and the
/// working directory as the engine reports it.
#[gpui::test]
fn menu_site_reads_the_word_the_selection_and_the_cwd(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane) = staged_pane_over(
        cx,
        "/bin/sh",
        &["-c", "printf 'git status\\n'; sleep 30"],
        None,
    );
    // The line must be in the grid before its cells are addressed.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let line_row = loop {
        let rows = terminal.lock().expect("engine lock").visible_rows();
        if let Some(row) = rows.iter().position(|row| row.starts_with("git status")) {
            break row;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the line never printed: {rows:?}"
        );
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "a screen row is far below f32's mantissa: exact"
    )]
    let line_row_f = line_row as f32;
    let site_at = |cx: &mut gpui::VisualTestContext, cell: f32| {
        let position = cx.read(|cx| over_cell(pane.read(cx), line_row_f, cell, 0.5));
        cx.update(|_, cx| pane.read(cx).menu_site(position))
    };
    // The last word, from its first cell and from its last; the first
    // word from its last cell.
    assert_eq!(site_at(&mut cx, 4.).word.as_deref(), Some("status"));
    assert_eq!(site_at(&mut cx, 9.).word.as_deref(), Some("status"));
    assert_eq!(site_at(&mut cx, 2.).word.as_deref(), Some("git"));
    // The blank between the words, and a cell past the line.
    assert_eq!(site_at(&mut cx, 3.).word, None);
    assert_eq!(site_at(&mut cx, 40.).word, None);
    // Nothing selected, and the cwd is the engine's own read, as a
    // string.
    assert_eq!(site_at(&mut cx, 4.).selection, None);
    let cwd = terminal.lock().expect("engine lock").working_directory();
    assert!(cwd.is_some(), "a live shell has a working directory");
    assert_eq!(
        site_at(&mut cx, 4.).cwd,
        cwd.map(|path| path.to_string_lossy().into_owned())
    );
    // A staged selection, the way the gesture pins stage it: the site
    // carries the string a Copy takes, whatever cell was clicked.
    {
        let terminal = terminal.lock().expect("engine lock");
        let start =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(line_row, Column(0)));
        let end =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(line_row, Column(3)));
        let mut drag = alacritty_terminal::selection::Selection::new(
            alacritty_terminal::selection::SelectionType::Simple,
            start,
            alacritty_terminal::index::Side::Left,
        );
        drag.update(end, alacritty_terminal::index::Side::Right);
        terminal.term.lock().selection = Some(drag);
    }
    let copied = {
        let terminal = terminal.lock().expect("engine lock");
        let term = terminal.term.lock();
        term.selection_to_string()
    };
    assert!(copied.is_some(), "the staged selection stands");
    assert_eq!(site_at(&mut cx, 9.).selection, copied);
    // The engine outlives the pin (the tab pin's teardown note).
    std::mem::forget(terminal);
}

// --- the drag that would not let go: the release off the pane, and
// the release that never arrived ---

/// The gesture pins' strip over the pane: the tab strip's stand-in.
/// A release on it lands inside the window and outside the pane's
/// hitbox — the shape the first row sits under in the drawer.
const STRIP_HEIGHT: f32 = 40.;

/// The gesture pins' stage: a pane under the strip, mounted the
/// drawer's way (through the Kit Root).
struct GestureStage {
    pane: Entity<TerminalPane>,
}

impl gpui::Render for GestureStage {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().w_full().flex_none().h(px(STRIP_HEIGHT)))
            .child(div().flex_1().min_h_0().child(self.pane.clone()))
    }
}

/// A quiet pane on the gesture stage — a silent pty (`sleep`), so the
/// engine's reader stays parked — drawn once so the pane's hitbox and
/// listeners stand. The window's context, the engine, and the pane
/// come back; the pins leak the engine on purpose (the tab pin's
/// teardown note).
fn staged_pane(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::VisualTestContext,
    Arc<Mutex<Terminal>>,
    Entity<TerminalPane>,
) {
    staged_pane_over(cx, "/bin/sleep", &["60"], None)
}

/// [`staged_pane`] over a chosen program — the reporting pins' own
/// child, which has to speak (enable mouse tracking, record its
/// stdin) where the selection pins' `sleep` stays silent. `signals`
/// hands the pane its shell channel (`None` keeps the walk shape);
/// the hover pins read the pane's handed-up signals through it.
fn staged_pane_over(
    cx: &mut gpui::TestAppContext,
    program: &str,
    args: &[&str],
    signals: Option<std::sync::mpsc::Sender<PaneSignal>>,
) -> (
    gpui::VisualTestContext,
    Arc<Mutex<Terminal>>,
    Entity<TerminalPane>,
) {
    // The tab pin's own switch: the boot pre-warms the suggestion
    // generators on worker threads, and a landing worker wakes the
    // pane's pump off the test's thread.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    let config = request_config();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: program.to_string(),
                args: args.iter().map(|arg| (*arg).to_string()).collect(),
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), signals)
        })
        .expect("boot the quiet pane");
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(px_bounds(900., 600.))),
                    ..Default::default()
                },
                |window, cx| {
                    let stage = cx.new(|_| GestureStage { pane: pane.clone() });
                    cx.new(|cx| gpui_component::Root::new(stage, window, cx))
                },
            )
        })
        .expect("open the stage's window");
    let mut cx = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    (cx, terminal, pane)
}

/// A window point over the pane's `row`th row, `cell` cells in plus
/// `fraction` of one — the fraction picks the cell's side, so a
/// press at 0.75 anchors after its character and a drag to 0.25
/// ends before its target's.
fn over_cell(pane: &TerminalPane, row: f32, cell: f32, fraction: f32) -> gpui::Point<Pixels> {
    let (width, height) = {
        let terminal = pane.terminal.lock().expect("engine lock");
        let size = terminal.size();
        (size.cell_width, size.cell_height)
    };
    let origin = *pane.viewport_origin.lock().expect("pane origin");
    point(
        origin.x + px((cell + fraction) * width),
        origin.y + px((row + 0.5) * height),
    )
}

/// The columns a Copy would take: the standing selection's first and
/// last on its one row, `None` with nothing standing.
fn selected_columns(terminal: &Arc<Mutex<Terminal>>) -> Option<(usize, usize)> {
    let terminal = terminal.lock().expect("engine lock");
    let term = terminal.term.lock();
    term.selection
        .as_ref()
        .and_then(|selection| selection.to_range(&term))
        .map(|range| (range.start.column.0, range.end.column.0))
}

#[gpui::test]
fn a_release_inside_the_pane_ends_the_selection_drag(cx: &mut gpui::TestAppContext) {
    // The standing path through gpui's real dispatch — the control
    // for the two pins below it: press, drag, release over the grid
    // finalizes the selection, and a pointer with no button held
    // moves nothing after.
    let (mut cx, terminal, pane) = staged_pane(cx);
    let press = cx.read(|cx| over_cell(pane.read(cx), 0., 12., 0.75));
    let drag = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((13, 39)),
        "the drag stands unfinalized while the button holds"
    );

    cx.simulate_mouse_up(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "the release ends the drag with both boundary cells in"
    );

    let roam = cx.read(|cx| over_cell(pane.read(cx), 3., 60., 0.5));
    cx.simulate_mouse_move(roam, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "a pointer with no button never extends the selection"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_release_outside_the_pane_ends_the_selection_drag(cx: &mut gpui::TestAppContext) {
    // The owner's report: a drag across a row, the button held a
    // beat, released — and the highlight went on following the
    // pointer, as if Shift were held. gpui gates every div mouse
    // listener on the hitbox under the pointer, the pane's release
    // listener included, so a release landing off the pane — the tab
    // strip over the first row, the band under the last, the desktop
    // past the drawer's edge, every place a long drag ends — never
    // reached it, and the drag stood armed for each motion after.
    // The release is the drag's wherever it lands: off the hitbox,
    // the pane takes it in the capture phase.
    let (mut cx, terminal, pane) = staged_pane(cx);
    let press = cx.read(|cx| over_cell(pane.read(cx), 0., 12., 0.75));
    let drag = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((13, 39)),
        "the drag stands unfinalized while the button holds"
    );

    // The release lands on the strip: inside the window, off the pane.
    cx.simulate_mouse_up(
        point(drag.x, px(STRIP_HEIGHT / 2.)),
        gpui::MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "the off-pane release ends the drag through the release path, both boundary cells in"
    );

    // Back over the grid with no button held: nothing may move.
    let roam = cx.read(|cx| over_cell(pane.read(cx), 3., 60., 0.5));
    cx.simulate_mouse_move(roam, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "a pointer with no button never extends the selection"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_motion_with_no_button_held_ends_the_selection_drag(cx: &mut gpui::TestAppContext) {
    // The same stuck drag by the other door: no release reaches the
    // window at all. gpui's wayland client drops a button event that
    // follows a pointer leave, and any platform can lose one; the
    // pane had no second word on the drag. Every motion carries the
    // platform's own button state (`pressed_button`), so the drag
    // reconciles against it: a motion with no button held is the
    // release that never came.
    let (mut cx, terminal, pane) = staged_pane(cx);
    let press = cx.read(|cx| over_cell(pane.read(cx), 0., 12., 0.75));
    let drag = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.25));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((13, 39)),
        "the drag stands unfinalized while the button holds"
    );

    // No release arrives. The pointer moves on with no button held.
    let stray = cx.read(|cx| over_cell(pane.read(cx), 0., 30., 0.5));
    cx.simulate_mouse_move(stray, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "the buttonless motion ends the drag where the button was last seen held, \
         through the release path — the highlight does not follow it"
    );

    let roam = cx.read(|cx| over_cell(pane.read(cx), 3., 60., 0.5));
    cx.simulate_mouse_move(roam, None, gpui::Modifiers::default());
    assert_eq!(
        selected_columns(&terminal),
        Some((12, 40)),
        "nor any motion after"
    );
    std::mem::forget(terminal);
}

// --- the press a mouse-grabbing program hears: the cell it pointed
// at, converted once ---

#[gpui::test]
fn a_mouse_reporting_press_reports_the_cell_under_the_pointer(cx: &mut gpui::TestAppContext) {
    // The owner's opencode report: drag-select highlighting started
    // rows above the pointer. Every reported event converts window→pane
    // exactly once inside `report_pointer`; `on_press` converted first
    // and then handed the pane-local point in, so the press alone
    // landed a strip above the pointed cell (motion and release, one
    // conversion each, were right) — opencode anchors its drag
    // selection on the press cell, so its highlight and its
    // copy-on-select started above the pointer. The stage's 40 px
    // strip (two cells) makes a second subtraction name row 1 where
    // the pointer points at row 3.
    let sink =
        std::env::temp_dir().join(format!("dropterm-mouse-press-{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (mut cx, terminal, pane) = staged_pane_over(
        cx,
        "/bin/sh",
        &[
            "-c",
            &format!(
                "stty raw -echo 2>/dev/null; printf '\\033[?1002h\\033[?1006h'; exec cat > '{}'",
                sink.display()
            ),
        ],
        None,
    );
    paint_until(
        &mut cx,
        &terminal,
        |engine| engine.term.lock().mode().contains(TermMode::SGR_MOUSE),
        "the child never enabled SGR mouse reporting",
    );

    let press = cx.read(|cx| over_cell(pane.read(cx), 3., 12., 0.5));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());

    let reported = poll_witness_quiet(&sink);
    assert_eq!(
        reported, "\x1b[<0;13;4M",
        "the press must report the cell under the pointer (row 3, col 12 → SGR 13;4); \
         the double conversion names row 1 instead"
    );
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- suggest-overlay SO-5: the grid's caret is the only one on screen ---

/// The retired strip row's height, the layout's former constant: a
/// quad of this shape must never paint again.
const STRIP_ROW_PX: f32 = 30.;

/// What one frame's scene holds of the pane's carets, counted off
/// the rendered quads (the raster path needs a headless renderer
/// this gpui-pre configures on macOS only — the scene walk is the
/// pane's pixel truth on Linux, the reverse-video pin's own
/// channel).
#[derive(Debug, Default, PartialEq, Eq)]
struct CaretQuads {
    /// A quad the retired strip caret's size: two pixels wide, one
    /// font tall.
    strip_caret: bool,
    /// A quad the grid's block caret's size — one cell. Presence,
    /// not a count: the caret is the block quad plus the inverted
    /// run background the row painter draws under it.
    grid_caret: bool,
    /// A quad the retired strip row's own size — the pane's full
    /// width, its own height, at either edge.
    strip_row: bool,
}

/// Every `CaretQuads` the one-caret rule allows: the grid's caret,
/// and nothing of a second input.
const THE_GRID_CARET_ALONE: CaretQuads = CaretQuads {
    strip_caret: false,
    grid_caret: true,
    strip_row: false,
};

/// Boot a rich-mode pane whose program is the session leader itself
/// (`sleep`): the foreground check reads idle, since no child exists
/// to hold the PTY, and nothing ever prints, so the PTY stays quiet
/// and the overlays' liveness is the zone marks' alone.
#[gpui::test]
fn the_grids_caret_is_the_only_one(cx: &mut gpui::TestAppContext) {
    // The shell's line is the input in both modes: one caret on
    // screen, the grid's, whether the overlays stand aside or are
    // live. The editor's strip painted its own caret and its own
    // row beside the grid's prompt.
    cx.update(gpui_component::init);
    let config = dropterm::core::config::DropTermConfig {
        input_mode: dropterm::core::config::InputMode::Rich,
        ..request_config()
    };
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/sleep".to_string(),
                args: vec!["60".to_string()],
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the pane");
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(900.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| pane.clone(),
            )
        })
        .expect("open the pane's window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.focus(&pane.read(cx).focus_handle(), cx);
    });

    let font_px = f32::from(config.font_size) * 4. / 3.;
    let size = terminal.lock().expect("engine lock").size();
    let (cell_w, cell_h) = (size.cell_width, size.cell_height);
    // Quads ride scaled pixels; the pane's own metrics ride logical —
    // one scale factor reconciles them, and every match is exact to
    // well under a cell.
    let scene = |cx: &mut gpui::VisualTestContext| -> CaretQuads {
        cx.update(|window, _| {
            let scale = window.scale_factor();
            let viewport = window.viewport_size();
            let (width, height) = (viewport.width.as_f32(), viewport.height.as_f32());
            let near = |got: f32, want: f32| (got - want * scale).abs() <= 0.75 * scale;
            let mut found = CaretQuads::default();
            for quad in &window.rendered_scene().quads {
                let (w, h, top) = (
                    quad.bounds.size.width.as_f32(),
                    quad.bounds.size.height.as_f32(),
                    quad.bounds.origin.y.as_f32(),
                );
                if near(w, 2.) && near(h, font_px) {
                    found.strip_caret = true;
                } else if near(w, cell_w) && near(h, cell_h) {
                    found.grid_caret = true;
                }
                found.strip_row |= near(w, width)
                    && near(h, STRIP_ROW_PX)
                    && (near(top, 0.) || near(top, height - STRIP_ROW_PX));
            }
            found
        })
    };
    let overlays_live =
        |terminal: &Arc<Mutex<Terminal>>| terminal.lock().expect("engine lock").overlays_live();

    terminal.lock().expect("engine lock").note_terminal_reset();
    assert!(
        !overlays_live(&terminal),
        "the pin's own stage — an unfed zone stands the overlays aside"
    );
    paint_frame(cx);
    assert_eq!(
        scene(cx),
        THE_GRID_CARET_ALONE,
        "the overlays standing aside: the grid's caret, and no other input's"
    );

    terminal.lock().expect("engine lock").note_prompt_start();
    assert!(
        overlays_live(&terminal),
        "the pin's own stage — the prompt-start mark makes the overlays live"
    );
    paint_frame(cx);
    assert_eq!(
        scene(cx),
        THE_GRID_CARET_ALONE,
        "the overlays live: the grid's caret is still the only one on screen"
    );

    // The engine outlives the pin (the drag pin's own note): its PTY
    // reader must never exit inside the test.
    std::mem::forget(terminal);
}

/// The probe window's root: gpui demands a Render entity.
struct PureApp;
impl gpui::Render for PureApp {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        gpui::div()
    }
}

// --- select-accuracy S2's regression: a run's glyphs must sit on
// its own cells under the per-cell force ---

#[gpui::test]
fn a_runs_glyphs_land_on_their_cells_under_the_per_cell_force(cx: &mut gpui::TestAppContext) {
    // The owner's overlapping-text report, pinned at the seam it
    // rode: a run shaped with its TOTAL span as the force steps
    // every glyph past the run's half to multiples of that span —
    // dense clumps at the left, fragments scattered right. The
    // snap's force_width is the per-CELL step (its own source
    // calls glyph_pos the "cell counter"), so a run must be
    // forced with the cell width alone; then its glyph *i* sits
    // at i*cell_width and the paint's column placement means what
    // it paints.
    cx.update(gpui_component::init);
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(200.), px(60.)),
                    })),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| PureApp),
            )
        })
        .expect("open the probe window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    let (font, cell_width) = cx.update(|window, _| {
        let text_system = window.text_system();
        let family = crate::terminal::host::resolve_family(text_system, None);
        let font = gpui::Font {
            family: family.into(),
            ..gpui::Font::default()
        };
        // The monospace cell: the natural advance between two Ms
        // of an unforced shaping.
        let probe = text_system.shape_line(
            "MM".into(),
            px(14.),
            &[gpui::TextRun {
                len: 2,
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        let glyphs: Vec<f32> = probe
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| glyph.position.x.as_f32())
            .collect();
        assert_eq!(glyphs.len(), 2, "the probe shapes two glyphs");
        (font, px(glyphs[1] - glyphs[0]))
    });
    let geometry = GridGeometry {
        font_size: px(14.),
        cell_width,
        cell_height: px(20.),
    };
    let run = StyledRun {
        text: "hi  you".to_string(),
        start_col: 0,
        cell_len: 7,
        fg: gpui::black(),
        bg: None,
        bold: false,
        italic: false,
        underline: false,
        strikethrough: false,
    };
    cx.update(|window, _| {
        let shaped = shape_run(&run, &font, &geometry, window.text_system());
        #[expect(
            clippy::cast_precision_loss,
            reason = "a run's glyph count is far below 2^24: exact in f32"
        )]
        for (cell, x) in shaped
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| glyph.position.x)
            .enumerate()
        {
            assert!(
                (x - cell_width * cell as f32).as_f32().abs() <= 1.,
                "glyph {cell} at {x:?} against cell {} — a run's glyphs must sit \
                     on their own cells (a span-force steps glyphs past the half-span \
                     to whole-span multiples: the overlapping-text regression)",
                cell_width * cell as f32
            );
        }
    });
}

// --- event-hooks Task EH1: the engine funnel into the Lua bus ---

/// A scratch plugins dir holding one probe script — the lua-host
/// tests' own `TempDir` shape (std only, unique per test, removed on
/// drop even when an assertion fails).
struct PluginsDir(std::path::PathBuf);

impl PluginsDir {
    fn new(tag: &str, script: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-eh-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(path.join("probe")).expect("create scratch plugin dir");
        std::fs::write(path.join("probe").join("plugin.lua"), script).expect("write probe script");
        Self(path)
    }
}

impl Drop for PluginsDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Collect the host's log lines until one matches `wanted` (everything
/// seen, the match included) or five seconds pass. The pane holds only
/// the inlet handle — the outbound drain stays with the host's owner —
/// so this polls `try_event` on the test thread; the host thread never
/// touches gpui, and neither does this loop.
fn lua_lines_until(
    host: &dropterm::core::lua_host::LuaHost,
    wanted: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut lines = Vec::new();
    while std::time::Instant::now() < deadline {
        while let Some(event) = host.try_event() {
            if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                if wanted(&line) {
                    lines.push(line);
                    return lines;
                }
                // keep non-matching lines as evidence for the asserts
                // that follow
                lines.push(line);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    lines
}

/// Boot a quiet pane (`sleep` — the PTY produces nothing, so the
/// funnel is driven purely by injected engine events). The boot rides
/// the pump hand-off (pty-gate-harness): no pump task exists, and the
/// trayed receiver comes back with the pane.
fn boot_quiet_pane(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::Entity<TerminalPane>,
    mpsc::UnboundedReceiver<(TabId, TermEvent)>,
) {
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (_terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/sleep".to_string(),
                args: vec!["60".to_string()],
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the quiet pane");
    let events = take_boot_events();
    (pane, events)
}

/// The probe script every delivery test shares: one handler per engine
/// name, each printing its payload fields (`nil` fields absent — the
/// minimal-payload pin reads the exact shape through the print).
const EH_PROBE: &str = r"
local function say(tag, p, keys)
    local parts = {tag}
    for _, k in ipairs(keys) do
        local v = p[k]
        if v ~= nil then parts[#parts + 1] = k .. '=' .. tostring(v) end
    end
    print(table.concat(parts, ' '))
end
local d = require('dropterm')
d.on('bell', function(p) say('EH bell', p, {'tab'}) end)
d.on('title', function(p) say('EH title', p, {'tab', 'title'}) end)
d.on('title-reset', function(p) say('EH title-reset', p, {'tab'}) end)
d.on('child-exit', function(p) say('EH child-exit', p, {'tab', 'code'}) end)
d.on('exit', function(p) say('EH exit', p, {'tab'}) end)
";

#[gpui::test]
fn the_five_engine_events_reach_registered_lua_handlers(cx: &mut gpui::TestAppContext) {
    // EH1's headless pin, against the real vendored interpreter
    // through the real channels: each tapped arm forwards with the
    // minimal payload — the pane's opaque tab id, plus the one
    // event-specific field where there is one.
    let dir = PluginsDir::new("five", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("probe one".into()), cx);
        });
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::ResetTitle, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::PromptExit(7), cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Exit, cx));
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH exit"));
    for want in [
        "EH bell tab=0",
        "EH title tab=0 title=probe one",
        "EH title-reset tab=0",
        "EH child-exit tab=0 code=7",
        "EH exit tab=0",
    ] {
        assert!(
            lines.iter().any(|line| line.contains(want)),
            "the funnel missed {want:?} — saw {lines:?}"
        );
    }
}

#[gpui::test]
fn title_forwards_are_change_gated(cx: &mut gpui::TestAppContext) {
    // Title reports fire on every prompt; the tap speaks only when
    // the latched title moves. The exact sequence pin: a repeat of
    // the standing title forwards nothing, a different one does, a
    // reset forwards once (the second reset is already standing at
    // None), and a re-set after the clear forwards again.
    let dir = PluginsDir::new("gated", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        for title in ["alpha", "alpha", "beta"] {
            pane.update(cx, |pane, cx| {
                pane.on_event(TermEvent::Title(title.into()), cx);
            });
        }
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::ResetTitle, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::ResetTitle, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("alpha".into()), cx);
        });
    });
    let through_reset = lua_lines_until(&host, |line| line.contains("EH title-reset"));
    let after_reset = lua_lines_until(&host, |line| line.contains("EH title tab=0 title=alpha"));
    let seq: Vec<String> = through_reset
        .iter()
        .chain(after_reset.iter())
        .filter_map(|line| line.split("EH ").nth(1))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        seq,
        [
            "title tab=0 title=alpha",
            "title tab=0 title=beta",
            "title-reset tab=0",
            "title tab=0 title=alpha",
        ],
        "the change gate must forward exactly the four real changes — saw {through_reset:?} {after_reset:?}"
    );
}

#[gpui::test]
fn a_gate_closed_pane_forwards_nothing_into_the_channel(cx: &mut gpui::TestAppContext) {
    // A pane handed no inlet sends nothing: its events never reach
    // the channel, so the host stays dormant and its channel never
    // even materializes. Engine events arrive constantly; nobody
    // drains a channel whose host never spawned. The shell no longer
    // closes this gate itself (panel-bands decision 11 stands the bus
    // in every session); the pane's own rule is what this pins.
    let dir = PluginsDir::new("closed", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    // no set_lua_bus — the gate closed at the shell's handoff
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("alpha".into()), cx);
        });
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Exit, cx));
    });
    assert!(
        !host.spawned(),
        "engine events on a gate-closed pane must never reach the channel"
    );
}

#[gpui::test]
fn unregistered_engine_events_dispatch_to_nobody(cx: &mut gpui::TestAppContext) {
    // The bus contract: an event nobody registered for dispatches to
    // nobody, silently — no log line per event. The probe registers
    // only a title handler; exit and bell flow past unheard, and the
    // registered sibling still gets its own delivery afterwards.
    let script = r"
local d = require('dropterm')
d.on('title', function(p) print('EH title tab=' .. tostring(p.tab) .. ' title=' .. tostring(p.title)) end)
";
    let dir = PluginsDir::new("unregistered", script);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Exit, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("quiet probe".into()), cx);
        });
    });
    let lines = lua_lines_until(&host, |line| {
        line.contains("EH title tab=0 title=quiet probe")
    });
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("EH exit") || line.contains("EH bell")),
        "unregistered names must dispatch to nobody — saw {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("raised")),
        "delivery to a registered handler must not raise — saw {lines:?}"
    );
}

#[gpui::test]
fn a_raising_handler_costs_one_line_and_events_still_deliver(cx: &mut gpui::TestAppContext) {
    // The runtime's one-line discipline through the funnel: a raising
    // handler costs exactly one log line, its registered sibling on
    // the same event still runs, and the next event delivers
    // afterwards — the terminal and the bus carry on.
    let script = r"
local d = require('dropterm')
d.on('bell', function() error('boom') end)
d.on('bell', function(p) print('EH sibling tab=' .. tostring(p.tab)) end)
d.on('title', function(p) print('EH title tab=' .. tostring(p.tab) .. ' title=after') end)
";
    let dir = PluginsDir::new("raising", script);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH sibling tab=0"));
    assert_eq!(
        lines.iter().filter(|line| line.contains("raised")).count(),
        1,
        "the raise costs exactly one line — saw {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("a handler for 'bell' raised:") && line.contains("boom")),
        "the one line names the event and the error — saw {lines:?}"
    );
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("after".into()), cx);
        });
    });
    let after = lua_lines_until(&host, |line| line.contains("EH title tab=0 title=after"));
    assert!(
        after
            .iter()
            .any(|line| line.contains("EH title tab=0 title=after")),
        "the next event still delivers after a raise — saw {after:?}"
    );
}

// --- the wheel's direction over the scrollback ---

/// GPUI hands a wheel's vertical delta with its sign intact: positive
/// is up, negative is down. Each platform delivers it with the user's
/// natural-scrolling choice already applied (libinput inside the
/// Wayland compositor, `AppKit`'s `scrollingDeltaY`, the Windows wheel
/// message), so the pane forwards the sign and never inverts it
/// itself: inverting here would undo the desktop's setting. A scroll
/// up travels into the history; a scroll down returns toward the
/// prompt. Both delta shapes carry the sign.
#[gpui::test]
fn a_wheel_scrolls_the_scrollback_in_the_delta_direction(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| cx.background_executor().allow_parking());
    let (terminal, _pane, _events, mut visual) = pane_over(
        cx,
        &["/bin/sh", "-c", "seq 1 80; exec sleep 60"],
        &request_config(),
        400.,
    );
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.term.lock().grid().history_size() >= 50
                && engine.visible_rows().iter().any(|row| row.contains("80"))
        },
        "the seq never built its scrollback",
    );
    // One frame past the last line, so the reader has no bytes left.
    paint_frame(cx);
    let back = || terminal.lock().expect("engine lock").scrolled_back_lines();
    assert_eq!(back(), 0, "a fresh pane sits at the bottom of its history");

    let over = gpui::point(gpui::px(450.), gpui::px(200.));
    let wheel = |delta: gpui::ScrollDelta| gpui::ScrollEvent {
        position: over,
        delta,
        ..Default::default()
    };

    // One wheel notch on Linux carries three lines.
    cx.simulate_event(wheel(gpui::ScrollDelta::Lines(gpui::point(0., 3.))));
    assert_eq!(
        back(),
        3,
        "a positive line delta scrolls up, into the history"
    );

    cx.simulate_event(wheel(gpui::ScrollDelta::Lines(gpui::point(0., -3.))));
    assert_eq!(
        back(),
        0,
        "a negative line delta scrolls down, back toward the prompt"
    );

    // A touchpad's continuous delta arrives in pixels: two cells up.
    let cell_height = terminal.lock().expect("engine lock").size().cell_height;
    cx.simulate_event(wheel(gpui::ScrollDelta::Pixels(gpui::point(
        gpui::px(0.),
        gpui::px(2. * cell_height),
    ))));
    assert_eq!(
        back(),
        2,
        "a positive pixel delta scrolls up, into the history"
    );

    std::mem::forget(terminal);
}

// --- keybind-clear KC5: a standing pane takes the key map it is handed ---

/// A pane matches against the map it was handed last, not the one it
/// booted on (keybind-clear KC5): `set_binds` swaps the map in place,
/// so a chord the new map no longer owns falls through to the pane's
/// own rules with no reboot. `prev_tab` owns Primary+PageUp by default
/// (Ctrl+PageUp here, Cmd+PageUp on macOS); with the action cleared the
/// press is any unbound chord, and its xterm sequence reaches the shell.
/// The witness's tty goes raw with
/// echo off before the prompt prints, so the painted prompt proves raw
/// mode and `cat` records exactly what the pane wrote.
#[gpui::test]
fn a_standing_pane_takes_the_key_map_it_is_handed(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let sink = std::env::temp_dir().join(format!(
        "dropterm-keybind-map-hand-{}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sink);
    let request = PaneRequest {
        program: "/bin/sh".to_string(),
        args: vec![
            "-c".to_string(),
            format!(
                "stty raw -echo 2>/dev/null; printf 'P$ '; exec cat > '{}'",
                sink.display()
            ),
        ],
        cwd: None,
        env: std::collections::HashMap::default(),
        spawned_as: "sh".to_string(),
        profile_id: None,
        spawn_wsl: None,
        appearance: PaneAppearance {
            colors: boot_colors(&config, &[]),
            font_size: config.font_size,
            scrollback: config.scrollback_lines,
            font_name: config.font_name.clone(),
            opacity: config.opacity,
        },
    };
    let (terminal, pane, mut visual) = pane_under_kit_root(cx, &config, request);
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| {
            engine.with_buffer(|buffer| buffer.lines.iter().any(|line| line.text().contains("P$")))
        },
        "the prompt never painted",
    );
    paint_frame(cx);

    // Bound by default: the press is the app's, and the witness holds
    // nothing of it. Pressed on the platform's primary, the default's
    // own spelling: a literal Ctrl+PageUp is no owned chord on macOS,
    // and reached the shell in both 2026-12-05 CI runs.
    let primary = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.simulate_keystrokes(&format!("{primary}-pageup"));
    paint_frame(cx);
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert_eq!(
        std::fs::read_to_string(&sink).unwrap_or_default(),
        "",
        "a chord an action owns never reaches the shell"
    );

    // The map a Clear leaves: no action owns Ctrl+PageUp.
    let cleared = std::collections::BTreeMap::from([(
        "prev_tab".to_string(),
        dropterm::core::keybinds::Binding::cleared(),
    )]);
    let binds = crate::terminal::input::effective_key_binds(&cleared);
    cx.update(|_, cx| pane.update(cx, |pane, _| pane.set_binds(binds)));

    cx.simulate_keystrokes("ctrl-pageup");
    assert_eq!(
        poll_witness(&sink),
        "\x1b[5;5~",
        "the cleared chord is any unbound chord: its xterm sequence reaches the shell"
    );

    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

// --- the scrollbar (terminal-scrollbar spec) ---

#[test]
fn the_scrollbar_geometry_stands_on_the_ratios() {
    // The shared derivation's math: the strip starts at the grid's
    // right edge, the thumb band is the ratios mapped onto the pane,
    // and no scrollback resolves to nothing at all.
    let geometry =
        ScrollbarGeometry::resolve(592., 400., Some((0.25, 0.5))).expect("ratios resolve");
    assert_eq!(geometry.strip_x, 592.);
    assert_eq!(geometry.thumb_top, 100.);
    assert_eq!(geometry.thumb_height, 100.);
    assert_eq!(ScrollbarGeometry::resolve(592., 400., None), None);
}

#[test]
fn the_scrollbar_thumb_hit_tests_the_strip_over_the_band() {
    // The retired widget's rect: the strip's whole width over the
    // thumb's y range, so a hair-off press still grabbed.
    let geometry =
        ScrollbarGeometry::resolve(592., 400., Some((0.25, 0.5))).expect("ratios resolve");
    assert!(geometry.on_thumb(592., 100.));
    assert!(geometry.on_thumb(599.9, 199.9));
    assert!(!geometry.on_thumb(591.9, 150.), "left of the strip");
    assert!(!geometry.on_thumb(596., 200.), "below the band");
    assert!(geometry.in_strip(592.));
    assert!(!geometry.in_strip(591.9));
    assert_eq!(geometry.ratio_at(100.), 0.25);
    assert_eq!(geometry.ratio_at(400.), 1.);
}

#[test]
fn the_scrollbar_thumb_rects_expanded_and_pill() {
    // The two widths: hovered or dragged takes the strip whole, the
    // rest draws the centered half-width pill — the same band
    // either way.
    let geometry =
        ScrollbarGeometry::resolve(592., 400., Some((0.25, 0.5))).expect("ratios resolve");
    let expanded = geometry.thumb_rect(true);
    assert_eq!(
        (expanded.origin.x.as_f32(), expanded.size.width.as_f32()),
        (592., SCROLLBAR_WIDTH)
    );
    let pill = geometry.thumb_rect(false);
    assert_eq!(
        (pill.origin.x.as_f32(), pill.size.width.as_f32()),
        (594., SCROLLBAR_WIDTH / 2.)
    );
    assert_eq!(pill.origin.y, expanded.origin.y);
    assert_eq!(pill.size.height, expanded.size.height);
}

/// The scrollbar stories' seat: a pane under the Kit Root printing
/// more lines than a pane shows, its viewport scrolled back by its
/// own output — the thumb standing. The caller owes `allow_parking`,
/// the Kit's init, and the key bind (the harness's own debts).
fn thumb_standing(
    cx: &mut gpui::TestAppContext,
    config: &dropterm::core::config::DropTermConfig,
) -> (
    Arc<Mutex<Terminal>>,
    gpui::Entity<TerminalPane>,
    gpui::VisualTestContext,
) {
    let (terminal, pane, mut visual) = pane_under_kit_root(
        cx,
        config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            config,
            &[],
        ),
    );
    terminal
        .lock()
        .expect("engine lock")
        .input_no_scroll(b"printf 'line %s\\n' $(seq 1 120)\n".to_vec());
    paint_until(
        &mut visual,
        &terminal,
        |terminal| terminal.scrollbar().is_some(),
        "the shell printed its lines",
    );
    (terminal, pane, visual)
}

/// The pane's painted origin, the pointer events' window→pane input
/// (the paint's own truth, read straight off the pane).
fn pane_origin(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
) -> gpui::Point<Pixels> {
    visual.update(|_, cx| *pane.read(cx).viewport_origin.lock().expect("pane origin"))
}

/// A left press at the pane-local point, through the pane's own
/// handler (the window point is the painted origin plus the local).
fn press_at(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
    local: (f32, f32),
) {
    let origin = pane_origin(pane, visual);
    let at = point(
        px(origin.x.as_f32() + local.0),
        px(origin.y.as_f32() + local.1),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_press(gpui::MouseButton::Left, at, gpui::Modifiers::default(), cx);
        });
    });
}

/// A left-button motion to the pane-local point, through the pane's
/// own handler.
fn motion_to(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
    local: (f32, f32),
) {
    let origin = pane_origin(pane, visual);
    let at = point(
        px(origin.x.as_f32() + local.0),
        px(origin.y.as_f32() + local.1),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_motion(
                at,
                Some(gpui::MouseButton::Left),
                gpui::Modifiers::default(),
                cx,
            );
        });
    });
}

/// A bare hover to the pane-local point, through the pane's own
/// handler: no button held, the pointer's free-motion word.
fn hover_at(
    pane: &gpui::Entity<TerminalPane>,
    visual: &mut gpui::VisualTestContext,
    local: (f32, f32),
) {
    let origin = pane_origin(pane, visual);
    let at = point(
        px(origin.x.as_f32() + local.0),
        px(origin.y.as_f32() + local.1),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_motion(at, None, gpui::Modifiers::default(), cx);
        });
    });
}

#[gpui::test]
fn the_strip_narrows_the_grid_and_leaves_it_when_off(cx: &mut gpui::TestAppContext) {
    // The reservation (terminal-scrollbar spec): while the setting
    // stands the grid renders pane-minus-strip; with it off the pane
    // is byte-identical to the pre-scrollbar shape.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, _pane, mut visual) = pane_under_kit_root(
        cx,
        &config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        ),
    );
    paint_frame(&mut visual);
    assert_eq!(
        terminal.lock().expect("engine lock").size().width,
        592,
        "the strip is the grid's reservation at the harness's 600 px window"
    );

    let mut off = request_config();
    off.scrollbar_visible = false;
    let (off_terminal, _off_pane, mut off_visual) = pane_under_kit_root(
        cx,
        &off,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &off,
            &[],
        ),
    );
    paint_frame(&mut off_visual);
    assert_eq!(
        off_terminal.lock().expect("engine lock").size().width,
        600,
        "no strip, no reservation"
    );
    std::mem::forget(terminal);
    std::mem::forget(off_terminal);
}

#[gpui::test]
fn a_thumb_drag_moves_the_viewport_and_a_release_disarms(cx: &mut gpui::TestAppContext) {
    // The drag story (terminal-scrollbar spec): a thumb press arms
    // (and the strip's hover lights), a motion travels the ratios
    // through `scroll_to`, a release disarms and the viewport holds.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = thumb_standing(cx, &config);
    let (strip_x, thumb_top) = {
        let terminal = terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (start, _end) = terminal.scrollbar().expect("the thumb stands");
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px are far below 2^24: exact in f32"
        )]
        let width = size.width as f32;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a ratio maps onto surface px: exact in f32"
        )]
        let top = start * size.height as f32;
        (width, top)
    };
    press_at(&pane, &mut visual, (strip_x + 4., thumb_top + 2.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(pane.scrollbar_drag.is_some(), "the thumb press arms");
        assert!(
            pane.scrollbar_hovered,
            "the strip's hover lights with the press"
        );
    });
    let before = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();

    // The drag up: the viewport follows the pointer's travel.
    motion_to(
        &pane,
        &mut visual,
        (strip_x + 4., (thumb_top - 150.).max(0.)),
    );
    let after = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();
    assert!(
        after > before,
        "the drag up scrolled the viewport back: {before} -> {after}"
    );
    visual.update(|_, cx| {
        assert!(
            pane.read(cx).scrollbar_drag.is_some(),
            "the drag stands through the motion"
        );
    });

    // The release disarms, the viewport holds where the drag left it.
    let origin = pane_origin(&pane, &mut visual);
    let held_at = point(
        px(origin.x.as_f32() + strip_x + 4.),
        px(origin.y.as_f32() + (thumb_top - 150.).max(0.)),
    );
    visual.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.on_release(
                gpui::MouseButton::Left,
                held_at,
                gpui::Modifiers::default(),
                cx,
            );
        });
    });
    visual.update(|_, cx| {
        assert!(
            pane.read(cx).scrollbar_drag.is_none(),
            "the release disarms"
        );
    });
    assert_eq!(
        terminal
            .lock()
            .expect("engine lock")
            .term
            .lock()
            .grid()
            .display_offset(),
        after,
        "the release holds the viewport"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_hover_over_the_strip_lights_it_without_indexing_past_the_grid(cx: &mut gpui::TestAppContext) {
    // The right-edge crash (terminal-scrollbar spec): the strip is
    // reserved past the grid's last column, so a motion there floored
    // to column `columns` — `link_under_point`'s `grid[point]`
    // panicked before the hover's own flag ever moved. The clamp
    // keeps the lookup inside the last cell, so the corner hovers.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = thumb_standing(cx, &config);
    let (strip_x, pane_height, thumb_mid) = {
        let terminal = terminal.lock().expect("engine lock");
        let size = terminal.size();
        let (start, end) = terminal.scrollbar().expect("the thumb stands");
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px are far below 2^24: exact in f32"
        )]
        let (width, height) = (size.width as f32, size.height as f32);
        let mid = start * height + (end - start) * height / 2.;
        (width, height, mid)
    };
    // The top-right and bottom-right corners: both sit past the grid's
    // last column, the bottom one past its last row too. The top
    // corner is track, the bottom one the thumb itself.
    hover_at(&pane, &mut visual, (strip_x + 4., 1.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(
            pane.scrollbar_hovered,
            "the top-right corner lights the strip"
        );
        assert!(
            !pane.scrollbar_thumb_hovered,
            "the track is not the thumb's grab"
        );
    });
    hover_at(&pane, &mut visual, (strip_x + 4., pane_height - 1.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(
            pane.scrollbar_hovered,
            "the bottom-right corner lights the strip"
        );
        assert!(
            pane.scrollbar_thumb_hovered,
            "the bottom-right corner sits on the thumb's band"
        );
    });
    // The thumb's own band carries the grab.
    hover_at(&pane, &mut visual, (strip_x + 4., thumb_mid));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(pane.scrollbar_hovered, "the thumb's hover stands");
        assert!(
            pane.scrollbar_thumb_hovered,
            "the thumb's band feeds the grab cursor"
        );
    });
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_track_press_jumps_then_drags(cx: &mut gpui::TestAppContext) {
    // The track story (terminal-scrollbar spec): a press off the
    // thumb jumps first — the viewport landing at the press's ratio —
    // and arms the same drag from the jumped ratios.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = thumb_standing(cx, &config);
    let (strip_x, pane_height) = {
        let terminal = terminal.lock().expect("engine lock");
        let size = terminal.size();
        #[expect(
            clippy::cast_precision_loss,
            reason = "surface px are far below 2^24: exact in f32"
        )]
        let (width, height) = (size.width as f32, size.height as f32);
        (width, height)
    };
    press_at(&pane, &mut visual, (strip_x + 4., 5.));
    let jumped = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();
    assert!(
        jumped > 0,
        "the track press jumped the viewport off the bottom: {jumped}"
    );
    visual.update(|_, cx| {
        assert!(
            pane.read(cx).scrollbar_drag.is_some(),
            "the jump arms the drag"
        );
    });

    // The armed drag answers the next motion like a thumb drag.
    motion_to(&pane, &mut visual, (strip_x + 4., pane_height - 5.));
    let settled = terminal
        .lock()
        .expect("engine lock")
        .term
        .lock()
        .grid()
        .display_offset();
    assert!(
        settled < jumped,
        "dragging down returned the viewport toward the bottom: {jumped} -> {settled}"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_press_on_the_thumbless_strip_selects_nothing(cx: &mut gpui::TestAppContext) {
    // The strip's claim (terminal-scrollbar spec): a press past the
    // grid's width never reaches the selection — thumb or not. A
    // fresh pane has no thumb; the press lands nowhere and the grid
    // keeps its clean selection.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let config = request_config();
    let (terminal, pane, mut visual) = pane_under_kit_root(
        cx,
        &config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        ),
    );
    paint_frame(&mut visual);
    #[expect(
        clippy::cast_precision_loss,
        reason = "surface px are far below 2^24: exact in f32"
    )]
    let strip_x = terminal.lock().expect("engine lock").size().width as f32;
    press_at(&pane, &mut visual, (strip_x + 4., 50.));
    visual.update(|_, cx| {
        let pane = pane.read(cx);
        assert!(pane.scrollbar_drag.is_none(), "no thumb, no drag");
        assert!(!pane.scrollbar_hovered, "no thumb, no hover");
    });
    assert!(
        terminal
            .lock()
            .expect("engine lock")
            .term
            .lock()
            .selection
            .is_none(),
        "the strip is chrome, never text"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn with_the_setting_off_the_same_press_is_the_grids(cx: &mut gpui::TestAppContext) {
    // The off pin (terminal-scrollbar spec): with the setting off the
    // strip does not exist — the same x is a grid press again, and
    // today's selection behavior stands byte-identical.
    cx.update(|cx| cx.background_executor().allow_parking());
    cx.update(gpui_component::init);
    cx.update(bind_pane_keys);
    let mut config = request_config();
    config.scrollbar_visible = false;
    let (terminal, pane, mut visual) = pane_under_kit_root(
        cx,
        &config,
        PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        ),
    );
    paint_frame(&mut visual);
    press_at(&pane, &mut visual, (596., 50.));
    assert!(
        terminal
            .lock()
            .expect("engine lock")
            .term
            .lock()
            .selection
            .is_some(),
        "no strip, the press is the grid's"
    );
    std::mem::forget(terminal);
}

// --- the kept rows: a standing row is never shaped again -------------------
//
// GPUI's line cache keeps only what the last two frames shaped, so a
// tab's rows used to re-shape whole at every switch back to it, and a
// frame that moved one row still paid for the rest. The pane now keeps
// each row's shaped runs while its cells stand.

/// A kept row's shaping key over the default font and a two-color
/// scheme: the default foreground is white and index 3 red, so a cell
/// in index 3 styles apart from its neighbors (an all-unset scheme
/// resolves every color to the same black, and runs merge on style).
fn kept_key() -> RowKey {
    let mut colors = Colors::default();
    colors[alacritty_terminal::vte::ansi::NamedColor::Foreground] =
        Some(alacritty_terminal::vte::ansi::Rgb {
            r: 0xEE,
            g: 0xEE,
            b: 0xEE,
        });
    colors[3] = Some(alacritty_terminal::vte::ansi::Rgb {
        r: 0xCC,
        g: 0x33,
        b: 0x33,
    });
    RowKey {
        font: gpui::Font::default(),
        font_size: 0,
        cell_width: 0,
        colors,
    }
}

/// A display of `rows` rows by `cols` cells, every cell of a row one
/// letter (row 0 all `a`, row 1 all `b`, ...) — a grid as plain as
/// `display_iter` yields one.
fn plain_display(rows: usize, cols: usize) -> Vec<Vec<Cell>> {
    (0..rows)
        .map(|row| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a test's row index, far below 26"
            )]
            let letter = char::from(b'a' + row as u8);
            vec![
                Cell {
                    c: letter,
                    ..Cell::default()
                };
                cols
            ]
        })
        .collect()
}

/// The display in `display_iter`'s own shape: top row first, each
/// row's cells left to right.
fn display_iter(
    display: &[Vec<Cell>],
) -> impl Iterator<Item = alacritty_terminal::grid::Indexed<&Cell>> {
    display.iter().enumerate().flat_map(|(row, cells)| {
        cells
            .iter()
            .enumerate()
            .map(move |(col, cell)| alacritty_terminal::grid::Indexed {
                point: alacritty_terminal::index::Point {
                    line: Line(i32::try_from(row).expect("a test's row index is a Line")),
                    column: Column(col),
                },
                cell,
            })
    })
}

#[gpui::test]
fn a_standing_row_keeps_its_runs_and_a_moved_one_shapes_again(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let visual = cx.add_empty_window();
    visual.update(|window, _cx| {
        let text_system = window.text_system();
        let shape = |run: &StyledRun| {
            text_system.shape_line(
                run.text.clone().into(),
                px(14.),
                &[gpui::TextRun {
                    len: run.text.len(),
                    font: gpui::Font::default(),
                    color: gpui::black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }],
                None,
            )
        };
        let sync = |kept: &mut KeptRows,
                    display: &[Vec<Cell>],
                    rows: usize,
                    caret: Option<usize>,
                    col: usize,
                    key: &RowKey| {
            kept.sync(display_iter(display), rows, caret, col, key.clone(), shape);
        };
        let mut display = plain_display(4, 12);
        let mut kept = KeptRows::default();

        // First sight: every row shapes once.
        sync(&mut kept, &display, 4, None, 0, &kept_key());
        assert_eq!(kept.reshaped(), 4);
        assert_eq!(kept.rows[1].text, "bbbbbbbbbbbb");
        assert_eq!(kept.rows[1].runs.len(), 1);

        // A frame over a grid that moved nothing: no row shapes again.
        sync(&mut kept, &display, 4, None, 0, &kept_key());
        assert_eq!(kept.reshaped(), 4, "a standing row keeps its runs");

        // A restyled cell in one row re-shapes that row alone, its run
        // split at the cell that moved (runs split on style, never on
        // the character: a plain letter in the same colors merges).
        display[2][5].c = 'Z';
        display[2][5].fg = alacritty_terminal::vte::ansi::Color::Indexed(3);
        sync(&mut kept, &display, 4, None, 0, &kept_key());
        assert_eq!(kept.reshaped(), 5);
        assert_eq!(kept.rows[2].text, "cccccZcccccc");
        let starts: Vec<usize> = kept.rows[2].runs.iter().map(|run| run.start_col).collect();
        assert_eq!(starts, [0, 5, 6]);

        // The caret splits and inverts its own cell: its landing
        // re-shapes the row it lands on, its leaving the row it left.
        sync(&mut kept, &display, 4, Some(1), 3, &kept_key());
        assert_eq!(kept.reshaped(), 6);
        sync(&mut kept, &display, 4, Some(3), 0, &kept_key());
        assert_eq!(kept.reshaped(), 8);
        assert_eq!(kept.rows[1].caret, None, "the caret left the row");

        // A moved scheme re-shapes every row.
        let mut moved = kept_key();
        moved.colors[alacritty_terminal::vte::ansi::NamedColor::Foreground] =
            Some(alacritty_terminal::vte::ansi::Rgb { r: 1, g: 2, b: 3 });
        sync(&mut kept, &display, 4, Some(3), 0, &moved);
        assert_eq!(kept.reshaped(), 12);

        // A smaller grid: the rows beyond it drop, and a shortened
        // row is not the row it was.
        display.truncate(2);
        for row in &mut display {
            row.truncate(6);
        }
        sync(&mut kept, &display, 2, None, 0, &moved);
        assert_eq!(kept.reshaped(), 14);
        assert_eq!(kept.len(), 2);
        assert!(kept.rows.iter().all(|row| row.cells.len() == 6));
    });
}

/// The remount pin's stage: the pane, or an empty surface while the flag
/// is down — a tab switched away and back.
struct RemountStage {
    pane: Entity<TerminalPane>,
    shown: std::rc::Rc<std::cell::Cell<bool>>,
}

impl gpui::Render for RemountStage {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        div()
            .size_full()
            .when(self.shown.get(), |stage| stage.child(self.pane.clone()))
    }
}

/// A pane over an interactive bash with the prompt `prompt`, straight
/// onto the pane (the pasted-paths pin's own pty shape): a grid that
/// prints one prompt and then stands still.
fn quiet_bash_pane(
    cx: &mut gpui::TestAppContext,
    prompt: &str,
) -> (Arc<Mutex<Terminal>>, Entity<TerminalPane>) {
    let config = request_config();
    let request = PaneRequest {
        program: "/bin/bash".to_string(),
        args: vec!["--norc".to_string(), "-i".to_string()],
        cwd: None,
        env: std::collections::HashMap::from([
            ("PS1".to_string(), prompt.to_string()),
            ("TERM".to_string(), "xterm-256color".to_string()),
        ]),
        spawned_as: "bash".to_string(),
        profile_id: None,
        spawn_wsl: None,
        appearance: PaneAppearance {
            colors: boot_colors(&config, &[]),
            font_size: config.font_size,
            scrollback: config.scrollback_lines,
            font_name: config.font_name.clone(),
            opacity: config.opacity,
        },
    };
    cx.update(|cx| boot_pane(cx, &config, request, None, TabId(0), None))
        .expect("boot the pane")
}

/// The tab-switch regression, at the pane: a pane mounted again after a
/// frame out of the tree — what a switch back to its tab does — used to
/// re-shape every row, GPUI's two-frame line cache having let them go.
/// The kept rows carry the standing rows across the gap.
#[gpui::test]
fn a_pane_mounted_again_reshapes_no_standing_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (terminal, pane) = quiet_bash_pane(cx, "K$ ");
    let shown = std::rc::Rc::new(std::cell::Cell::new(true));
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(px_bounds(900., 600.))),
                    ..Default::default()
                },
                |_, cx| {
                    cx.new(|_| RemountStage {
                        pane: pane.clone(),
                        shown: shown.clone(),
                    })
                },
            )
        })
        .expect("open the stage's window");
    let visual = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    let frame = |visual: &mut gpui::VisualTestContext| {
        visual.run_until_parked();
        visual.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    };
    let reshaped =
        |visual: &mut gpui::VisualTestContext| visual.update(|_, cx| pane.read(cx).reshaped_rows());
    let painted = |visual: &mut gpui::VisualTestContext, needle: &str| {
        visual.update(|_, cx| {
            pane.read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .rows
                .iter()
                .any(|row| row.contains(needle))
        })
    };

    // The prompt paints, and the grid then stands: the shell prints
    // nothing more, so frame after frame shapes no row.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !painted(visual, "K$") {
        assert!(
            std::time::Instant::now() < deadline,
            "the first prompt never painted"
        );
        frame(visual);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let standing = reshaped(visual);
    for _ in 0..5 {
        frame(visual);
    }
    assert_eq!(
        reshaped(visual),
        standing,
        "a frame over a standing grid shapes no row"
    );

    // The pane leaves the tree for two frames, as a switch away does.
    shown.set(false);
    frame(visual);
    frame(visual);

    // Back in: the rows that stood still are still shaped.
    shown.set(true);
    frame(visual);
    assert_eq!(
        reshaped(visual),
        standing,
        "a pane mounted again re-shapes none of its standing rows"
    );
    visual.update(|window, _| window.remove_window());
    std::mem::forget(terminal);
}

// --- the hovered link (link-hover spec) ---

use dropterm::core::links::LinkKind;

/// A staged pane whose shell channel stands: the hover pins read the
/// pane's handed-up signals through the returned receiver.
fn staged_pane_with_signals(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::VisualTestContext,
    Arc<Mutex<Terminal>>,
    Entity<TerminalPane>,
    std::sync::mpsc::Receiver<PaneSignal>,
) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (cx, terminal, pane) = staged_pane_over(cx, "/bin/sleep", &["60"], Some(tx));
    (cx, terminal, pane, rx)
}

/// Write bytes straight into the staged engine's term — the
/// engine-pin probe door (`terminal/grid.rs`'s): no PTY, no echo.
/// One `update()` afterwards rebuilds the spotted list the hover's
/// lookup reads.
fn feed_pane(terminal: &Arc<Mutex<Terminal>>, bytes: &[u8]) {
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    let mut engine = terminal.lock().expect("engine lock");
    {
        let mut term = engine.term.lock();
        processor.advance(&mut *term, bytes);
    }
    engine.update();
}

#[gpui::test]
fn the_pointer_arriving_at_a_link_sends_one_hover_and_nothing_on_the_next_cell_of_the_same_link(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://example.com/a?b=1\r\n");
    paint_frame(&mut cx);
    let arrive = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(arrive, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let signal = signals.try_recv().expect("one hover for the arrival");
    let PaneSignal::LinkHover(id, link) = signal else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(id, TabId(0));
    let hit = link.expect("the arrival carries the hit");
    assert_eq!(hit.kind, LinkKind::Spotted);
    assert_eq!(hit.url, "https://example.com/a?b=1");

    let next_cell = cx.read(|cx| over_cell(pane.read(cx), 0., 9., 0.5));
    cx.simulate_mouse_move(next_cell, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        signals.try_recv().is_err(),
        "the same link's next cell is no hit change: nothing sends"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn moving_to_a_different_link_sends_the_new_link(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\nhttps://two.example\r\n");
    paint_frame(&mut cx);
    let first = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(first, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the first link's arrival")
    else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(link.expect("a hit").url, "https://one.example");

    let second = cx.read(|cx| over_cell(pane.read(cx), 1., 2., 0.5));
    cx.simulate_mouse_move(second, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the second link's arrival")
    else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(link.expect("a hit").url, "https://two.example");
    std::mem::forget(terminal);
}

#[gpui::test]
fn leaving_every_link_sends_the_leave_and_leaving_the_pane_clears_the_hover(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(signals.try_recv().is_ok(), "the arrival stands");

    // Off the link to plain text: the leave, exactly once.
    let plain = cx.read(|cx| over_cell(pane.read(cx), 0., 40., 0.5));
    cx.simulate_mouse_move(plain, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the leave") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_none(), "plain text is no link");
    assert!(signals.try_recv().is_err(), "one leave, not two");

    // The pane exit's word, driven on the pane itself: gpui's
    // `MouseExitEvent` is the platform's pointer-left-the-window
    // event, which a simulated within-window move never produces —
    // the handler, not the dispatch, is what the pin owns. The exit
    // with no hover standing sends nothing.
    cx.update(|_window, cx| pane.update(cx, TerminalPane::on_pointer_exit));
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).hovered.is_none()),
        "the pane's hover stands clear outside"
    );
    assert!(
        signals.try_recv().is_err(),
        "a leave with no hover sends nothing"
    );

    // Back on, then out again: the exit is the leave's word.
    let back = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(back, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(signals.try_recv().is_ok(), "the second arrival stands");
    cx.update(|_window, cx| pane.update(cx, TerminalPane::on_pointer_exit));
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the pane exit's leave") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_none(), "leaving the pane leaves the link");
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_scrolled_or_rewritten_screen_recomputes_the_hovered_link(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the arrival stands") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_some(), "the hover stands on the link");

    // Thirty new lines: the link scrolls off the top. The next
    // frame's recompute must retire the hover — the underline never
    // outlives its link.
    feed_pane(&terminal, &b"\r\n".repeat(30));
    paint_frame(&mut cx);
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).hovered.is_none()),
        "the scrolled-off link's hover is gone"
    );
    let PaneSignal::LinkHover(_, link) = signals.try_recv().expect("the recompute's leave") else {
        panic!("a link hover rides the channel");
    };
    assert!(link.is_none(), "the scroll sends the leave");
    std::mem::forget(terminal);
}

#[gpui::test]
fn hover_with_mouse_reporting_on_forwards_nothing_to_the_child(cx: &mut gpui::TestAppContext) {
    // The reporting child records its stdin; a hover that forwarded
    // anything — a press, a drag, a release, a motion — would land
    // in the witness. The pointer carries no button through the
    // whole pin, so nothing may arrive.
    let sink =
        std::env::temp_dir().join(format!("dropterm-hover-report-{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&sink);
    let (mut cx, terminal, pane) = staged_pane_over(
        cx,
        "/bin/sh",
        &[
            "-c",
            &format!(
                "stty raw -echo 2>/dev/null; printf '\\033[?1002h\\033[?1006h'; exec cat > '{}'",
                sink.display()
            ),
        ],
        None,
    );
    paint_until(
        &mut cx,
        &terminal,
        |engine| engine.term.lock().mode().contains(TermMode::SGR_MOUSE),
        "the child never enabled SGR mouse reporting",
    );
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane
            .read(cx)
            .hovered
            .as_ref()
            .is_some_and(|hover| hover.hit.url == "https://one.example")),
        "the hover tracks under a reporting program too"
    );
    // A beat for any wrongly forwarded byte to land, then the
    // silence pin.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let witness = std::fs::read_to_string(&sink).unwrap_or_default();
    assert_eq!(witness, "", "hover never forwards anything to the child");
    std::mem::forget(terminal);
    let _ = std::fs::remove_file(&sink);
}

#[gpui::test]
fn a_selection_drag_does_not_track_the_hover(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\nhttps://two.example\r\n");
    paint_frame(&mut cx);
    // The drag runs over plain rows, both links out of its path.
    let press = cx.read(|cx| over_cell(pane.read(cx), 3., 2., 0.5));
    cx.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    let drag = cx.read(|cx| over_cell(pane.read(cx), 4., 20., 0.5));
    cx.simulate_mouse_move(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        signals.try_recv().is_err(),
        "a drag motion never tracks the hover"
    );
    cx.simulate_mouse_up(drag, gpui::MouseButton::Left, gpui::Modifiers::default());
    assert!(signals.try_recv().is_err(), "nor does the release");

    // The gesture over, the first free motion tracks again.
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let PaneSignal::LinkHover(_, link) = signals
        .try_recv()
        .expect("the hover resumes after the gesture")
    else {
        panic!("a link hover rides the channel");
    };
    assert_eq!(link.expect("a hit").url, "https://one.example");
    std::mem::forget(terminal);
}

// --- the hovered link's tooltip ask (link-hover spec, criteria 5-6) ---
//
// The window's own tooltip and cursor are the headless harness's
// blind spot (no read exists); what the pins own is the decision the
// pane hands the canvas: the text, the anchor, the none.

#[gpui::test]
fn a_hovered_link_yields_its_tooltip_text_and_an_anchor_under_its_row(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, terminal, pane, _signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"https://one.example\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let (text, anchor) = cx
        .read(|cx| pane.read(cx).tooltip_request())
        .expect("a hovered link asks for a tooltip");
    assert_eq!(text, "https://one.example");
    // The anchor rides the pointer's x and the hovered row's bottom
    // edge, in window coordinates — the tooltip opens under the
    // link's own row.
    let (origin, cell_height) = cx.read(|cx| {
        let pane = pane.read(cx);
        (
            *pane.viewport_origin.lock().expect("pane origin"),
            pane.terminal
                .lock()
                .expect("engine lock")
                .size()
                .cell_height,
        )
    });
    assert_eq!(anchor.x, on.x);
    assert_eq!(anchor.y, origin.y + gpui::px(cell_height));
    std::mem::forget(terminal);
}

#[gpui::test]
fn no_hovered_link_yields_no_tooltip_request(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, _signals) = staged_pane_with_signals(cx);
    feed_pane(&terminal, b"plain words only\r\n");
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).tooltip_request()).is_none(),
        "plain text asks for no tooltip"
    );
    // A hovered link that the pointer then leaves stops asking.
    // The second feed lands under the first line, so the link sits
    // on row 1 and row 0 stays plain.
    feed_pane(&terminal, b"https://one.example\r\n\r\n");
    paint_frame(&mut cx);
    let link = cx.read(|cx| over_cell(pane.read(cx), 1., 5., 0.5));
    cx.simulate_mouse_move(link, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).tooltip_request()).is_some(),
        "the stage's own fact: the link hovers"
    );
    let plain = cx.read(|cx| over_cell(pane.read(cx), 0., 5., 0.5));
    cx.simulate_mouse_move(plain, None, gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.read(|cx| pane.read(cx).tooltip_request()).is_none(),
        "the leave stops the ask"
    );
    std::mem::forget(terminal);
}

#[gpui::test]
fn a_hovered_tagged_link_yields_the_tagged_address(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane, _signals) = staged_pane_with_signals(cx);
    feed_pane(
        &terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\\r\n",
    );
    paint_frame(&mut cx);
    let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
    cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
    cx.run_until_parked();
    let (text, _anchor) = cx
        .read(|cx| pane.read(cx).tooltip_request())
        .expect("a hovered tagged link asks for a tooltip");
    assert_eq!(
        text, "https://example.org",
        "the tooltip shows the tagged address, never the label"
    );
    std::mem::forget(terminal);
}

// --- the link modifier (link-open Task 1) ---

#[test]
fn a_held_modifier_is_read_from_the_matching_gpui_flag() {
    // The name-to-flag mapping `chord` applies (input.rs), read the
    // other way: Ctrl is the control flag, Super the platform flag.
    let mut held = gpui::Modifiers::default();
    assert!(!modifier_held(ModifierName::Ctrl, held));
    held.control = true;
    assert!(modifier_held(ModifierName::Ctrl, held));
    assert!(!modifier_held(ModifierName::Super, held));
    held.control = false;
    held.platform = true;
    assert!(modifier_held(ModifierName::Super, held));
    assert!(!modifier_held(ModifierName::Ctrl, held));
    held.shift = true;
    assert!(modifier_held(ModifierName::Shift, held));
    held.alt = true;
    assert!(modifier_held(ModifierName::Alt, held));
}

// --- the link gesture (link-open spec) ---

/// The gesture's pins, one module: the chunk's own `just test
/// link_gesture` reaches exactly these (their names are the chunk's,
/// and none of them carries the filter).
mod link_gesture {
    use super::*;

    /// The link modifier held, as a mouse event's modifiers — built
    /// from the one constant through `chord`, so the pins hold on
    /// every platform.
    fn link_modifiers() -> gpui::Modifiers {
        input::chord(&[dropterm::core::keybinds::LINK_MODIFIER], "").modifiers
    }

    /// The staged pane with its shell channel: one link on the first
    /// row, plain text under it, a second link under that.
    fn staged_link_pane(
        cx: &mut gpui::TestAppContext,
    ) -> (
        gpui::VisualTestContext,
        Arc<Mutex<Terminal>>,
        Entity<TerminalPane>,
        std::sync::mpsc::Receiver<PaneSignal>,
    ) {
        let (mut cx, terminal, pane, signals) = staged_pane_with_signals(cx);
        feed_pane(
            &terminal,
            b"https://one.example\r\nplain text row\r\nhttps://two.example\r\n",
        );
        paint_frame(&mut cx);
        (cx, terminal, pane, signals)
    }

    /// Every open the pane handed up so far, whatever else rode the
    /// channel beside them (a hover may precede a press).
    fn open_links(signals: &std::sync::mpsc::Receiver<PaneSignal>) -> Vec<(TabId, LinkHit)> {
        let mut opens = Vec::new();
        while let Ok(PaneSignal::OpenLink(id, hit)) = signals.try_recv() {
            opens.push((id, hit));
        }
        opens
    }

    /// The reporting child's witness file, fresh: `cat` behind SGR
    /// mouse tracking records its stdin there.
    fn reporting_sink(tag: &str) -> std::path::PathBuf {
        let sink = std::env::temp_dir().join(format!(
            "dropterm-link-gesture-{tag}-{}.bin",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&sink);
        sink
    }

    /// The staged pane over the reporting child, one link on the
    /// first row and plain text under it.
    fn staged_reporting_link_pane(
        cx: &mut gpui::TestAppContext,
        sink: &std::path::Path,
    ) -> (
        gpui::VisualTestContext,
        Arc<Mutex<Terminal>>,
        Entity<TerminalPane>,
    ) {
        let (mut cx, terminal, pane) = staged_pane_over(
            cx,
            "/bin/sh",
            &[
                "-c",
                &format!(
                    "stty raw -echo 2>/dev/null; printf '\\033[?1002h\\033[?1006h'; exec cat > '{}'",
                    sink.display()
                ),
            ],
            None,
        );
        paint_until(
            &mut cx,
            &terminal,
            |engine| engine.term.lock().mode().contains(TermMode::SGR_MOUSE),
            "the child never enabled SGR mouse reporting",
        );
        feed_pane(&terminal, b"https://one.example\r\nplain text row\r\n");
        paint_frame(&mut cx);
        (cx, terminal, pane)
    }

    #[gpui::test]
    fn a_ctrl_click_on_a_link_sends_open_link_once(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "the press alone opens nothing"
        );
        assert!(
            cx.read(|cx| pane.read(cx).link_gesture.is_some()),
            "the press holds the link until its release"
        );
        cx.simulate_mouse_up(on, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        let opens = open_links(&signals);
        assert_eq!(
            opens.len(),
            1,
            "the release on the link the press took opens it once"
        );
        assert_eq!(opens[0].0, TabId(0));
        assert_eq!(opens[0].1.url, "https://one.example");
        assert_eq!(opens[0].1.kind, LinkKind::Spotted);
        assert!(
            cx.read(|cx| pane.read(cx).link_gesture.is_none()),
            "the gesture ends with its release"
        );
        assert_eq!(selected_columns(&terminal), None, "no selection stands");
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_release_on_plain_text_after_a_link_press_sends_nothing_and_selects_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        let plain = cx.read(|cx| over_cell(pane.read(cx), 1., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_move(plain, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(plain, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "a release off the link opens nothing"
        );
        assert_eq!(selected_columns(&terminal), None, "and selects nothing");
        assert!(
            !cx.read(|cx| pane.read(cx).dragging),
            "the gesture never armed a drag"
        );
        assert!(cx.read(|cx| pane.read(cx).link_gesture.is_none()));
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_release_on_a_different_link_sends_nothing(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let first = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        let second = cx.read(|cx| over_cell(pane.read(cx), 2., 2., 0.5));
        cx.simulate_mouse_down(first, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(second, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "the press and the release must name the same link"
        );
        assert_eq!(
            selected_columns(&terminal),
            None,
            "nothing is selected either"
        );
        // The gesture is spent: a plain click on the pressed link
        // afterwards is nobody's open.
        cx.simulate_mouse_down(first, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(first, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(open_links(&signals).is_empty(), "a plain press never opens");
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_press_with_the_modifier_over_plain_text_still_selects(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let start = cx.read(|cx| over_cell(pane.read(cx), 1., 0., 0.75));
        let end = cx.read(|cx| over_cell(pane.read(cx), 1., 4., 0.25));
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert_eq!(
            selected_columns(&terminal),
            Some((0, 4)),
            "a modifier press over plain text drags a selection, as today"
        );
        assert!(open_links(&signals).is_empty());
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_press_without_the_modifier_on_a_link_still_selects(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let start = cx.read(|cx| over_cell(pane.read(cx), 0., 0., 0.75));
        let end = cx.read(|cx| over_cell(pane.read(cx), 0., 8., 0.25));
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_move(end, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            selected_columns(&terminal),
            Some((0, 8)),
            "a plain press on a link drags a selection, as today"
        );
        assert!(open_links(&signals).is_empty(), "and never opens");
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_double_ctrl_click_on_a_link_sends_open_link_once(cx: &mut gpui::TestAppContext) {
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        for _ in 0..2 {
            cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
            cx.simulate_mouse_up(on, gpui::MouseButton::Left, link_modifiers());
            cx.run_until_parked();
        }
        let opens = open_links(&signals);
        assert_eq!(opens.len(), 1, "a double Ctrl+click opens once: {opens:?}");
        assert_eq!(opens[0].1.url, "https://one.example");
        assert_eq!(
            selected_columns(&terminal),
            None,
            "and the second press selects nothing"
        );
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn a_link_press_whose_release_never_came_opens_nothing_later(cx: &mut gpui::TestAppContext) {
        // The drag's own lost-release rule (a free motion after a
        // press ends it), read for the gesture: a release that never
        // reached the pane must not turn the next plain click on the
        // same link into an open.
        let (mut cx, terminal, pane, signals) = staged_link_pane(cx);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        // No release: the pointer comes back holding nothing.
        cx.simulate_mouse_move(on, None, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            cx.read(|cx| pane.read(cx).link_gesture.is_none()),
            "a free motion ends a gesture whose release never came"
        );
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(on, gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.run_until_parked();
        assert!(
            open_links(&signals).is_empty(),
            "the plain click after a lost release opens nothing"
        );
        std::mem::forget(terminal);
    }

    #[gpui::test]
    fn with_mouse_reporting_on_a_ctrl_click_on_a_link_forwards_nothing_to_the_child(
        cx: &mut gpui::TestAppContext,
    ) {
        // The reporting child records its stdin: a press, a drag or a
        // release that reached it would land in the witness. The link
        // gesture is the pane's own, start to end.
        let sink = reporting_sink("on-link");
        let (mut cx, terminal, pane) = staged_reporting_link_pane(cx, &sink);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        let along = cx.read(|cx| over_cell(pane.read(cx), 0., 6., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_move(along, gpui::MouseButton::Left, link_modifiers());
        cx.simulate_mouse_up(along, gpui::MouseButton::Left, link_modifiers());
        cx.run_until_parked();
        assert!(
            !cx.read(|cx| pane.read(cx).reporting_gesture),
            "the pane's own gesture never latches the reporting one"
        );
        // A beat for any wrongly forwarded byte to land, then the
        // silence pin.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let witness = std::fs::read_to_string(&sink).unwrap_or_default();
        assert_eq!(witness, "", "nothing of a link gesture reaches the child");
        std::mem::forget(terminal);
        let _ = std::fs::remove_file(&sink);
    }

    #[gpui::test]
    fn with_mouse_reporting_on_a_ctrl_click_off_a_link_is_forwarded_as_today(
        cx: &mut gpui::TestAppContext,
    ) {
        let sink = reporting_sink("off-link");
        let (mut cx, terminal, pane) = staged_reporting_link_pane(cx, &sink);
        let plain = cx.read(|cx| over_cell(pane.read(cx), 1., 2., 0.5));
        cx.simulate_mouse_down(plain, gpui::MouseButton::Left, link_modifiers());
        let reported = poll_witness_quiet(&sink);
        // Row 1, col 2 is SGR `3;2`, and the control flag rides
        // wherever the link modifier is Ctrl.
        let control = if link_modifiers().control { 16 } else { 0 };
        assert_eq!(
            reported,
            format!("\x1b[<{control};3;2M"),
            "a modifier press off a link is the child's press, as today"
        );
        std::mem::forget(terminal);
        let _ = std::fs::remove_file(&sink);
    }

    #[gpui::test]
    fn with_mouse_reporting_on_a_plain_click_is_still_the_childs(cx: &mut gpui::TestAppContext) {
        let sink = reporting_sink("plain");
        let (mut cx, terminal, pane) = staged_reporting_link_pane(cx, &sink);
        let on = cx.read(|cx| over_cell(pane.read(cx), 0., 2., 0.5));
        cx.simulate_mouse_down(on, gpui::MouseButton::Left, gpui::Modifiers::default());
        let reported = poll_witness_quiet(&sink);
        // Row 0, col 2 is SGR `3;1`.
        assert_eq!(
            reported, "\x1b[<0;3;1M",
            "a plain click on a link is the child's, as today"
        );
        std::mem::forget(terminal);
        let _ = std::fs::remove_file(&sink);
    }
}
