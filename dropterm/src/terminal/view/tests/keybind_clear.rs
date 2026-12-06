use super::*;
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
