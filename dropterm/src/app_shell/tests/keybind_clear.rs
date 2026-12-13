use super::*;
// --- clearing a keybinding (keybind-clear) ---

/// The keybinds store is where a test names it (keybind-clear KD10):
/// `keybinds_store_dir` reads the `settings_dir` seam, the way
/// `write_settings` does, and a test build refuses to answer a store
/// that was not named. Every keybinds read and write goes through it,
/// so no test can read a person's `keybinds.ron` or overwrite it: the
/// whole-map write replaces the file's one key. A source pin on
/// purpose: the red of a run would be that very write.
#[test]
fn the_keybinds_write_lands_in_the_test_store() {
    let source = include_str!("../../app_shell/settings_editor.rs");
    let store_dir = source
        .split("    fn keybinds_store_dir(")
        .nth(1)
        .expect("the keybinds store's resolution stands")
        .split("\n    }\n")
        .next()
        .expect("the resolution's own body");
    assert!(
        store_dir.contains(".settings_dir"),
        "the keybinds store skips the test seam:\n{store_dir}"
    );
    assert!(
        store_dir.contains("self.settings_dir.is_some()"),
        "a test's keybinds read or write that names no store is not refused:\n{store_dir}"
    );
    let write = source
        .split("    fn write_keybinds(")
        .nth(1)
        .expect("the keybinds write stands")
        .split("\n    }\n")
        .next()
        .expect("the write path's own body");
    assert!(
        write.contains("self.keybinds_store_dir()"),
        "the write resolves its store in the one place:\n{write}"
    );
}

/// The scratch store's keybinds section, as the next cold start
/// would read it.
fn keybinds_section(store: &ScratchDir) -> dropterm::core::config::KeybindsSection {
    dropterm::core::config::store::load(&store.0.join(dropterm::core::config::store::KEYBINDS_FILE))
        .expect("the keybinds section on disk")
}

/// The Clear gesture's shell half (keybind-clear KD4): one write lands
/// exactly the cleared entry under the row's id in the scratch store,
/// and Revert empties it again, both through the one write path.
#[gpui::test]
fn the_shell_s_clear_writes_the_cleared_entry_to_the_test_store(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "keybind-clear-write", 1);
    let store = ScratchDir::new("keybind-clear-write");
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.keybind_clear("copy", cx));
    });
    assert_eq!(
        keybinds_section(&store).custom_key_binds,
        std::collections::BTreeMap::from([(
            "copy".to_owned(),
            dropterm::core::keybinds::Binding::cleared()
        )]),
        "the Clear wrote the one cleared entry"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.keybind_revert("copy", cx));
    });
    assert!(
        keybinds_section(&store).custom_key_binds.is_empty(),
        "the Revert removed it"
    );
}

fn capture_keystroke(modifiers: gpui::Modifiers, key: &str) -> gpui::Keystroke {
    gpui::Keystroke {
        modifiers,
        key: key.to_string(),
        key_char: None,
    }
}

#[gpui::test]
fn summon_hotkey_capture_commits_valid_chord_and_updates_live(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "summon-capture-commit", 1);
    let store = ScratchDir::new("summon-capture-commit");
    let (_, window) = cx.add_window_view(|_, _| gpui::Empty);
    window.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_dir = Some(store.0.clone());
            shell.config.hotkey = "Alt+Space".to_string();
            shell.settings.summon_hotkey_error = Some("stale error".to_string());
            shell.keybind_capture_start(
                crate::settings::SUMMON_HOTKEY_CAPTURE_ID.to_string(),
                window,
                cx,
            );
            let stroke = capture_keystroke(
                gpui::Modifiers {
                    control: true,
                    shift: true,
                    ..gpui::Modifiers::default()
                },
                "f12",
            );
            shell.keybind_capture_key(&stroke, window, cx);
        });
    });
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(shell.config.hotkey, "Ctrl+Shift+F12");
        assert_eq!(shell.settings.keybind_capture, None);
        assert_eq!(shell.settings.summon_hotkey_error, None);
    });
    assert_eq!(
        dropterm::core::config::DropTermConfig::load_from(&store.0).hotkey,
        "Ctrl+Shift+F12"
    );
}

#[gpui::test]
fn summon_hotkey_capture_own_bare_error_escape_and_revert(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "summon-capture-edge", 1);
    let store = ScratchDir::new("summon-capture-edge");
    let (_, window) = cx.add_window_view(|_, _| gpui::Empty);

    // Own chord disarms silently without writing to disk.
    window.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_dir = Some(store.0.clone());
            shell.config.hotkey = "Alt+Space".to_string();
            shell.keybind_capture_start(
                crate::settings::SUMMON_HOTKEY_CAPTURE_ID.to_string(),
                window,
                cx,
            );
            let stroke = capture_keystroke(
                gpui::Modifiers {
                    alt: true,
                    ..gpui::Modifiers::default()
                },
                "space",
            );
            shell.keybind_capture_key(&stroke, window, cx);
            assert_eq!(shell.settings.keybind_capture, None);
            assert_eq!(shell.settings.summon_hotkey_error, None);
        });
    });
    assert!(!store.0.join("config.ron").exists());

    // Bare modifier stays armed with no error; bare non-modifier and
    // unsupported key set error and stay armed; Escape disarms and clears error.
    window.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start(
                crate::settings::SUMMON_HOTKEY_CAPTURE_ID.to_string(),
                window,
                cx,
            );
            shell.keybind_capture_key(
                &capture_keystroke(gpui::Modifiers::default(), "alt"),
                window,
                cx,
            );
            assert_eq!(
                shell.settings.keybind_capture.as_deref(),
                Some(crate::settings::SUMMON_HOTKEY_CAPTURE_ID)
            );
            assert_eq!(shell.settings.summon_hotkey_error, None);

            shell.keybind_capture_key(
                &capture_keystroke(gpui::Modifiers::default(), "f12"),
                window,
                cx,
            );
            assert_eq!(
                shell.settings.keybind_capture.as_deref(),
                Some(crate::settings::SUMMON_HOTKEY_CAPTURE_ID)
            );
            assert!(shell.settings.summon_hotkey_error.is_some());

            shell.keybind_capture_key(
                &capture_keystroke(
                    gpui::Modifiers {
                        control: true,
                        ..gpui::Modifiers::default()
                    },
                    "semicolon",
                ),
                window,
                cx,
            );
            assert_eq!(
                shell.settings.keybind_capture.as_deref(),
                Some(crate::settings::SUMMON_HOTKEY_CAPTURE_ID)
            );
            assert!(shell.settings.summon_hotkey_error.is_some());

            shell.keybind_capture_key(
                &capture_keystroke(gpui::Modifiers::default(), "escape"),
                window,
                cx,
            );
            assert_eq!(shell.settings.keybind_capture, None);
            assert_eq!(shell.settings.summon_hotkey_error, None);
        });
    });
    assert!(!store.0.join("config.ron").exists());

    // Revert writes DEFAULT_HOTKEY and clears any standing error.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.hotkey = "Ctrl+Shift+F12".to_string();
            shell.settings.summon_hotkey_error = Some("refused".to_string());
            shell.summon_hotkey_revert(cx);
        });
    });
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(shell.config.hotkey, dropterm::core::config::DEFAULT_HOTKEY);
        assert_eq!(shell.settings.summon_hotkey_error, None);
    });
    assert_eq!(
        dropterm::core::config::DropTermConfig::load_from(&store.0).hotkey,
        dropterm::core::config::DEFAULT_HOTKEY
    );
}

/// What the Keybindings page shows after a repaint for two neighbouring
/// rows: the Copy row's Clear, its Revert, and Paste's Clear.
fn keybind_rows_show(settings: &mut gpui::VisualTestContext) -> (bool, bool, bool) {
    settings.run_until_parked();
    (
        settings
            .debug_bounds("settings-keybind-clear-copy")
            .is_some(),
        settings
            .debug_bounds("settings-keybind-revert-copy")
            .is_some(),
        settings
            .debug_bounds("settings-keybind-clear-paste")
            .is_some(),
    )
}

/// The rig's hand echo: the reload, then the notify the window
/// observes, then a repaint, as after the real tick. The rig carries
/// no config watcher.
fn echo_keybinds(cx: &mut gpui::VisualTestContext, shell: &Entity<Shell>, store: &ScratchDir) {
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
            cx.notify();
        });
    });
    cx.run_until_parked();
}

/// The Clear button, end to end on a rendered row (keybind-clear KC3,
/// KC6): the press writes the one cleared entry and lands it at once;
/// the Copy row loses its Clear and keeps its Revert while the other
/// rows keep theirs; and Revert's press empties the map and brings
/// Copy's Clear back. The rig carries no config watcher, so each echo
/// is by hand and must change nothing.
#[gpui::test]
fn the_clear_button_unbinds_the_row_and_leaves_its_revert(cx: &mut gpui::TestAppContext) {
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    let store = ScratchDir::new("keybind-clear-click");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    settings.run_until_parked();

    let clear_copy = settings
        .debug_bounds("settings-keybind-clear-copy")
        .expect("Copy's Clear rendered");
    assert!(
        settings
            .debug_bounds("settings-keybind-row-copy_primary")
            .is_some(),
        "the control: the row rendered, so its missing Clear is the rule"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-clear-copy_primary")
            .is_none(),
        "a row that ships unbound shows no Clear"
    );
    settings.simulate_click(clear_copy.center(), gpui::Modifiers::default());
    cx.run_until_parked();

    // The file first.
    let cleared = std::collections::BTreeMap::from([(
        "copy".to_owned(),
        dropterm::core::keybinds::Binding::cleared(),
    )]);
    assert_eq!(
        keybinds_section(&store).custom_key_binds,
        cleared,
        "the press wrote the one cleared entry"
    );
    // The write lands at once (KC6): the row flips on the click's own
    // notify, before any echo.
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).config.custom_key_binds.clone()),
        cleared,
        "the press landed the map on the running config at once"
    );
    assert_eq!(
        keybind_rows_show(&mut settings),
        (false, true, true),
        "a cleared row has no chord to clear, its custom entry keeps the Revert, and the other rows keep their Clear"
    );
    echo_keybinds(cx, &shell, &store);
    assert!(
        !cx.update(|_, cx| shell.read(cx).pending_binds),
        "the echo stages nothing: the file already equals the running config"
    );
    assert_eq!(
        keybind_rows_show(&mut settings),
        (false, true, true),
        "the echo changes nothing the click already landed"
    );

    let revert_copy = settings
        .debug_bounds("settings-keybind-revert-copy")
        .expect("the cleared row's Revert stands");
    settings.simulate_click(revert_copy.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(
        keybinds_section(&store).custom_key_binds.is_empty(),
        "the Revert's press emptied the map"
    );
    assert_eq!(
        keybind_rows_show(&mut settings),
        (true, false, true),
        "the defaults are back and Clear with them, at once; no custom entry, no Revert"
    );
    echo_keybinds(cx, &shell, &store);
    assert!(
        !cx.update(|_, cx| shell.read(cx).pending_binds),
        "and the echo stages nothing again"
    );
    assert_eq!(
        keybind_rows_show(&mut settings),
        (true, false, true),
        "and changes nothing"
    );
}

/// Whether the pane's effective map still fires `action`.
fn pane_matches(
    pane: &gpui::Entity<view::TerminalPane>,
    action: &crate::terminal::input::TermAction,
    cx: &mut gpui::TestAppContext,
) -> bool {
    cx.update(|cx| pane.read(cx).binds().values().any(|bound| bound == action))
}

/// Whether the pane's effective map holds `chord`.
fn pane_holds(
    pane: &gpui::Entity<view::TerminalPane>,
    chord: &crate::terminal::input::Chord,
    cx: &mut gpui::TestAppContext,
) -> bool {
    cx.update(|cx| pane.read(cx).binds().contains_key(chord))
}

/// A keybinds write from Settings reaches a tab that is already open
/// (keybind-clear KC5, KC6): `keybind_clear` hands the fleet the
/// written map at once, with no echo and no tick, and the running
/// config carries it. Revert's write rides the same path.
#[gpui::test]
fn a_keybinds_write_hands_a_standing_pane_its_map_at_once(cx: &mut gpui::TestAppContext) {
    let (shell, pane) = shell_with_a_live_pane(cx);
    let store = ScratchDir::new("keybind-clear-standing-pane");
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    assert!(
        pane_matches(&pane, &crate::terminal::input::TermAction::PrevTab, cx),
        "the pane booted on the defaults"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.keybind_clear("prev_tab", cx)));
    assert!(
        !pane_matches(&pane, &crate::terminal::input::TermAction::PrevTab, cx),
        "the standing pane took the cleared map at once"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.custom_key_binds.clone()),
        std::collections::BTreeMap::from([(
            "prev_tab".to_owned(),
            dropterm::core::keybinds::Binding::cleared()
        )]),
        "the running config carries the write"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.keybind_revert("prev_tab", cx)));
    assert!(
        pane_matches(&pane, &crate::terminal::input::TermAction::PrevTab, cx),
        "the Revert's write rides the same path: the default chord is back at once"
    );
}

/// A hand edit's echo reaches the standing panes on the tick (keybind-clear
/// KC5): `apply_config_reload` has no context, so it stages the hand
/// and the tick's apply point gives every pane the config's map, the
/// opacity pass's shape. Before the tick, the pane keeps its old map.
#[gpui::test]
fn a_hand_edited_key_map_reaches_the_standing_panes_on_the_tick(cx: &mut gpui::TestAppContext) {
    let (shell, pane) = shell_with_a_live_pane(cx);
    let store = ScratchDir::new("keybind-clear-hand-edit");
    let cleared = std::collections::BTreeMap::from([(
        "prev_tab".to_owned(),
        dropterm::core::keybinds::Binding::cleared(),
    )]);
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::KEYBINDS_FILE),
        &dropterm::core::config::KeybindsSection {
            custom_key_binds: cleared,
        },
    )
    .expect("the hand edit lands in the store");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });
    assert!(
        pane_matches(&pane, &crate::terminal::input::TermAction::PrevTab, cx),
        "the echo stages the hand: the pane keeps its map until the tick"
    );
    cx.update(|cx| shell.update(cx, Shell::apply_pending_binds));
    assert!(
        !pane_matches(&pane, &crate::terminal::input::TermAction::PrevTab, cx),
        "the tick's apply point hands the pane the config's map"
    );
}

/// Two keybinds writes inside the echo's quiet window both stand
/// (keybind-clear KC6). The window drops the signal of a write that
/// lands inside it, so a write that only persisted left the running
/// config behind the file, and the next gesture planned the whole map
/// from it: the second Clear was lost. A Settings write lands on the
/// running config at once, the rail keys' rule.
#[gpui::test]
fn two_keybinds_writes_inside_the_echo_s_quiet_window_both_stand(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "keybinds-quiet-window", 1);
    let store = ScratchDir::new("keybinds-quiet-window");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_dir = Some(store.0.clone());
            // The echo's signal, pending inside the window: the drain
            // returns before any reload.
            let (config_tx, config_rx) = std::sync::mpsc::channel::<()>();
            config_tx.send(()).expect("the signal queues");
            shell.config_changes = config_rx;
            shell.keybind_clear("copy", cx);
            shell.keybind_clear("prev_tab", cx);
            shell.config_quiet_until = Some(Instant::now() + Duration::from_hours(1));
            let epoch = shell.settings.config_epoch;
            shell.drain_config_changes(&mut Vec::new());
            assert_eq!(
                shell.settings.config_epoch, epoch,
                "the quiet window returns before any reload"
            );
        });
    });
    let both = std::collections::BTreeMap::from([
        (
            "copy".to_owned(),
            dropterm::core::keybinds::Binding::cleared(),
        ),
        (
            "prev_tab".to_owned(),
            dropterm::core::keybinds::Binding::cleared(),
        ),
    ]);
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.custom_key_binds.clone()),
        both,
        "the running config carries both writes, though their echoes were dropped"
    );
    assert_eq!(
        keybinds_section(&store).custom_key_binds,
        both,
        "and the file holds both"
    );
}

/// A keybinds write that fails to persist applies nothing (keybind-clear
/// KC6, the rail keys' rule): the running config and the panes take a
/// map only after the file took it, so a store that cannot hold the
/// file leaves both as they were.
#[gpui::test]
fn a_keybinds_write_that_fails_to_persist_applies_nothing(cx: &mut gpui::TestAppContext) {
    let (shell, pane) = shell_with_a_live_pane(cx);
    let store = ScratchDir::new("keybinds-write-failed");
    // A store dir that cannot hold a file: a regular file stands
    // where the directory would be.
    let blocked = store.0.join("blocked");
    std::fs::write(&blocked, b"").expect("the blocker file");
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(blocked));
    });
    cx.update(|cx| shell.update(cx, |shell, cx| shell.keybind_clear("prev_tab", cx)));
    assert!(
        cx.update(|cx| shell.read(cx).config.custom_key_binds.is_empty()),
        "a write the file did not take never reaches the running config"
    );
    assert!(
        pane_matches(&pane, &crate::terminal::input::TermAction::PrevTab, cx),
        "nor the standing pane"
    );
}

/// A keybinds gesture keeps a hand edit its echo has not landed (the
/// rule KC6 rests on): the gestures plan the whole map from the file's
/// current map, not from the running config, which lags the file for
/// as long as a hand edit's echo is pending, and for good when the
/// echo's quiet window dropped it. A gesture that planned from the
/// config wrote the lagging map back over the file and erased the
/// hand edit.
#[gpui::test]
fn a_keybinds_write_keeps_a_hand_edit_its_echo_has_not_landed(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "keybinds-hand-edit-kept", 1);
    let store = ScratchDir::new("keybinds-hand-edit-kept");
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    // A hand edit, saved and not echoed: the running config does not
    // know it.
    let hand = dropterm::core::config::KeybindsSection {
        custom_key_binds: std::collections::BTreeMap::from([(
            "copy".to_owned(),
            dropterm::core::keybinds::Binding::cleared(),
        )]),
    };
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::KEYBINDS_FILE),
        &hand,
    )
    .expect("the hand edit lands in the store");
    cx.update(|cx| shell.update(cx, |shell, cx| shell.keybind_clear("prev_tab", cx)));
    let both = std::collections::BTreeMap::from([
        (
            "copy".to_owned(),
            dropterm::core::keybinds::Binding::cleared(),
        ),
        (
            "prev_tab".to_owned(),
            dropterm::core::keybinds::Binding::cleared(),
        ),
    ]);
    assert_eq!(
        keybinds_section(&store).custom_key_binds,
        both,
        "the file keeps the hand edit beside the write"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.custom_key_binds.clone()),
        both,
        "and the running config lands both at once"
    );
}

/// A captured chord reaches a tab that is already open (keybind-clear KC5,
/// KC6): the capture's commit is a keybinds write like the others, so
/// the pane takes the rebound action's new chord and loses the default
/// it replaced, at once.
#[gpui::test]
fn a_captured_chord_reaches_a_standing_pane_at_once(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Keybindings);
    let store = ScratchDir::new("keybind-capture-standing-pane");
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    let page_up =
        crate::terminal::input::chord(&[dropterm::core::keybinds::PRIMARY_MODIFIER], "pageup");
    let alt_p = crate::terminal::input::chord(&[dropterm::core::keybinds::ModifierName::Alt], "p");
    assert!(
        pane_holds(&pane, &page_up, cx),
        "the pane booted on the defaults: Ctrl+PageUp is prev_tab"
    );
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("prev_tab".to_owned(), window, cx);
            shell.keybind_capture_key(
                &gpui::Keystroke::parse("alt-p").expect("a keystroke"),
                window,
                cx,
            );
        });
    });
    assert!(
        pane_holds(&pane, &alt_p, cx),
        "the pane took the captured chord at once"
    );
    assert!(
        !pane_holds(&pane, &page_up, cx),
        "and lost the default the capture replaced"
    );
    let rebound = std::collections::BTreeMap::from([(
        "prev_tab".to_owned(),
        dropterm::core::keybinds::Binding {
            modifiers: vec![dropterm::core::keybinds::ModifierName::Alt],
            key: "P".to_owned(),
        },
    )]);
    assert_eq!(
        keybinds_section(&store).custom_key_binds,
        rebound,
        "the capture committed its chord to the file"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.custom_key_binds.clone()),
        rebound,
        "and landed it on the running config at once"
    );
}

/// The capture's conflict gate reads the file's current map (keybind-clear
/// KC6's rule, the gate's half): a chord a hand edit holds, whose echo
/// has not landed, is refused with that holder named, where a gate that
/// read the running config would have committed and erased the edit.
#[gpui::test]
fn the_capture_gate_reads_the_file_s_current_map(cx: &mut gpui::TestAppContext) {
    let (shell, mut settings, _cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    let store = ScratchDir::new("keybind-capture-gate-reads-file");
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    // A hand edit, saved and not echoed: new_tab on Alt+P.
    let hand = std::collections::BTreeMap::from([(
        "new_tab".to_owned(),
        dropterm::core::keybinds::Binding {
            modifiers: vec![dropterm::core::keybinds::ModifierName::Alt],
            key: "P".to_owned(),
        },
    )]);
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::KEYBINDS_FILE),
        &dropterm::core::config::KeybindsSection {
            custom_key_binds: hand.clone(),
        },
    )
    .expect("the hand edit lands in the store");
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("prev_tab".to_owned(), window, cx);
            shell.keybind_capture_key(
                &gpui::Keystroke::parse("alt-p").expect("a keystroke"),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).settings.keybind_conflict.clone()),
        Some(("prev_tab".to_owned(), "new_tab".to_owned())),
        "the gate names the hand edit's holder"
    );
    assert_eq!(
        keybinds_section(&store).custom_key_binds,
        hand,
        "and nothing writes: the hand edit stands as saved"
    );
    assert!(
        cx.update(|cx| shell.read(cx).settings.keybind_capture.is_some()),
        "the capture stays armed, as on any conflict"
    );
}

#[gpui::test]
fn keybindings_shortcut_chips_paint_solid_accent_at_rest_across_themes(
    cx: &mut gpui::TestAppContext,
) {
    let (_shell, mut settings) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    for (name, dark) in [
        (dropterm::core::theme_source::GITHUB_THEME_DARK, true),
        (dropterm::core::theme_source::GITHUB_THEME_LIGHT, false),
        ("Solarized Light", false),
    ] {
        let (expected_rest, expected_hover): (gpui::Background, gpui::Background) = settings
            .update(|window, cx| {
                let colors =
                    dropterm::core::theme_source::by_name(name).expect("shipped scheme resolves");
                let json = crate::theme_gen::kit_theme_json(&colors, name, dark);
                let config: gpui_component::ThemeConfig =
                    serde_json::from_value(json).expect("generated theme parses");
                gpui_component::Theme::update(cx, |theme| {
                    theme.apply_config(&std::rc::Rc::new(config));
                });
                window.refresh();
                window.draw(cx).clear(cx);
                let (hover, _) = crate::theme_gen::solid_button_states(
                    cx.theme().accent,
                    cx.theme().accent_foreground,
                );
                (cx.theme().accent.into(), hover.into())
            });
        settings.simulate_mouse_move(
            gpui::point(gpui::px(1.), gpui::px(1.)),
            None,
            gpui::Modifiers::default(),
        );
        settings.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let row_bounds = settings
            .debug_bounds("settings-keybind-row-new_tab")
            .expect("the New tab keybind row paints");
        let chip_center = settings.update(|window, _| {
            let scale = window.scale_factor();
            let row_top = row_bounds.origin.y.scale(scale);
            let row_bottom = (row_bounds.origin.y + row_bounds.size.height).scale(scale);
            window
                .painted_quads()
                .into_iter()
                .find(|quad| {
                    quad.background == expected_rest
                        && quad.bounds.origin.y >= row_top
                        && (quad.bounds.origin.y + quad.bounds.size.height) <= row_bottom
                })
                .map(|quad| {
                    let center = quad.bounds.center();
                    gpui::point(
                        gpui::px(center.x.as_f32() / scale),
                        gpui::px(center.y.as_f32() / scale),
                    )
                })
        });
        let chip_center = chip_center.unwrap_or_else(|| {
            panic!(
                "{name}: keybindings shortcut chip must paint its full opaque accent ground at rest"
            )
        });
        settings.simulate_mouse_move(chip_center, None, gpui::Modifiers::default());
        settings.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let chip_hovered = settings.update(|window, _| {
            let scale = window.scale_factor();
            let row_top = row_bounds.origin.y.scale(scale);
            let row_bottom = (row_bounds.origin.y + row_bounds.size.height).scale(scale);
            window.painted_quads().into_iter().any(|quad| {
                quad.background == expected_hover
                    && quad.bounds.origin.y >= row_top
                    && (quad.bounds.origin.y + quad.bounds.size.height) <= row_bottom
            })
        });
        assert!(
            chip_hovered,
            "{name}: hovering the shortcut chip must paint its opaque hover fill over the rest ground"
        );
    }
}

#[gpui::test]
fn settings_close_button_hover_paints_secondary_hover_surface(cx: &mut gpui::TestAppContext) {
    let (_shell, mut settings) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    let expected_hover: gpui::Background = settings.update(|window, cx| {
        let colors =
            dropterm::core::theme_source::by_name(dropterm::core::theme_source::GITHUB_THEME_DARK)
                .expect("GitHub Dark resolves");
        let json = crate::theme_gen::kit_theme_json(&colors, "GitHub Dark", true);
        let config: gpui_component::ThemeConfig =
            serde_json::from_value(json).expect("generated theme parses");
        gpui_component::Theme::update(cx, |theme| {
            theme.apply_config(&std::rc::Rc::new(config));
        });
        window.refresh();
        window.draw(cx).clear(cx);
        cx.theme().secondary_hover.into()
    });
    let close_bounds = settings
        .debug_bounds("settings-popup-close")
        .expect("settings close button renders");
    settings.simulate_mouse_move(close_bounds.center(), None, gpui::Modifiers::default());
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    let hovered_with_surface = settings.update(|window, _| {
        let scale = window.scale_factor();
        let top = close_bounds.origin.y.scale(scale);
        let bottom = (close_bounds.origin.y + close_bounds.size.height).scale(scale);
        let left = close_bounds.origin.x.scale(scale);
        let right = (close_bounds.origin.x + close_bounds.size.width).scale(scale);
        window.painted_quads().into_iter().any(|quad| {
            quad.background == expected_hover
                && quad.bounds.origin.x >= left
                && (quad.bounds.origin.x + quad.bounds.size.width) <= right
                && quad.bounds.origin.y >= top
                && (quad.bounds.origin.y + quad.bounds.size.height) <= bottom
        })
    });
    assert!(
        hovered_with_surface,
        "hovering the settings close button must paint the theme's secondary_hover surface"
    );
}
