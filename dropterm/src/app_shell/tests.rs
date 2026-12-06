use super::*;

/// One section painter, two callers (panel-float spec): the rail's
/// view painter is a `Shell` method and its channel painter a
/// `Shell` function, which a floating Panel calls too, and every
/// section selector is built in exactly one place, so a second
/// painter cannot creep in.
#[test]
fn the_section_painters_are_two_methods_and_every_selector_is_built_once() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    for painter in ["fn paint_panel_view(", "fn paint_output_section("] {
        assert_eq!(
            production.matches(painter).count(),
            1,
            "{painter} is defined once"
        );
    }
    assert_eq!(
        production
            .matches("self.paint_panel_view(&shared, ")
            .count(),
        2,
        "two callers of the view painter: the rail, and the floating layer"
    );
    assert_eq!(
        production
            .matches("Self::paint_output_section(&shared, ")
            .count(),
        2,
        "two callers of the channel painter: the rail, and the floating layer"
    );
    for selector in [
        "panel-view-{",
        "panel-row-{",
        "panel-input-{",
        "panel-chip-{",
        "output-channel-{",
        "output-line-{",
    ] {
        assert_eq!(
            production.matches(&format!("format!(\"{selector}")).count(),
            1,
            "'{selector}' is built in one place, the section painters"
        );
    }
    let model = include_str!("../panels.rs")
        .split("\n#[cfg(test)]\nmod ")
        .next()
        .expect("the model's production half");
    for id in ["\"panel-rail\"", "\"panel-rail-left\""] {
        assert_eq!(
            model.matches(id).count(),
            1,
            "the rail id {id} is built in one place, the edge's"
        );
        assert_eq!(
            production.matches(id).count(),
            0,
            "and nowhere in the shell: the rail's id comes off its edge"
        );
    }
}
#[test]
fn the_slide_exits_through_the_anchored_edge() {
    // The bounce walk's regression pin: the window-space top sign
    // sends the content out through the surface's anchored screen
    // edge — a top drawer's hidden pose sits above the surface
    // (negative top), a bottom one's sits below it (positive). The
    // crossed arms had each drawer rising in and sinking out
    // through its free edge, which read as bouncing on the
    // mid-screen line.
    assert_eq!(Shell::slide_top_offset(Edge::Top, 835.0), -835.0);
    assert_eq!(Shell::slide_top_offset(Edge::Bottom, 835.0), 835.0);
    // Rest is rest on either edge — byte-identical to the
    // unwrapped column.
    assert_eq!(Shell::slide_top_offset(Edge::Top, 0.0), 0.0);
    assert_eq!(Shell::slide_top_offset(Edge::Bottom, 0.0), 0.0);
}

#[gpui::test]
fn the_kit_backdrop_paints_no_window_of_its_own(cx: &mut gpui::TestAppContext) {
    // The slide's canvas rule (the fifth walk's pin): the Kit's
    // window-frame token is neutralized on the theme apply route —
    // a static 1 px frame at the window bounds would read as a
    // fixed rectangle while the drawer slides inside it. The
    // drawer paints its own frame (the band's border overlay);
    // the window is the transparent canvas behind it.
    cx.update(gpui_component::init);
    cx.update(|cx| apply_kit_theme(cx, &DropTermConfig::default(), &[]));
    cx.update(|cx| {
        assert_eq!(
            cx.theme().window_border,
            gpui::transparent_black(),
            "the Kit's window frame must not paint over the slide's canvas"
        );
    });
}

#[test]
fn the_drag_edge_strip_paints_the_bands_chrome() {
    // The free-edge gap's pin: the grab strip is 8 px of column
    // height the drawer's frame overlay borders on both ends —
    // built without a background it paints nothing, and the
    // desktop behind the dropdown shows through the border's
    // inner side as a gap. The strip must carry the band chrome
    // it merges into (the same strip pair the status band and the
    // tab strip paint), a GPUI-side fact with no headless paint
    // assertion — so the builder's body is pinned, the manifest
    // pins' own idiom.
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("fn drag_edge_strip(")
        .expect("the drag edge's builder beside its doc");
    let body = &source[start
        ..source[start..]
            .find("\n    fn ")
            .map(|at| start + at)
            .expect("the next method closes the builder's slice")];
    assert!(
        body.contains(".bg("),
        "the grab strip paints chrome — a transparent slot shows what is behind the drawer:\n{body}"
    );
}

#[test]
fn the_windows_drag_edge_move_is_the_live_path() {
    // W19 (windows-surface task 10): the Windows rule answers
    // every shape with one in-place `SetBounds` (task 8), so the
    // drag arm's Windows path is the machine's live cadence —
    // `drag_move` — and the mac degraded `drag_pointer` tracks
    // under a mac-only gate, its cfg naming no windows; the
    // compiled `DRAG_MODE` the shell hands the machine answers
    // Live off mac. The source is pinned, the manifest pins' own
    // idiom.
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("fn drag_edge_move(")
        .expect("the drag edge's move beside its doc");
    let body = &source[start..{
        // The next method closes the slice, in either visibility
        // the house writes (`fn` and `pub(crate) fn` both follow
        // this method).
        let plain = source[start..].find("\n    fn ");
        let publ = source[start..].find("\n    pub(crate) fn ");
        match (plain, publ) {
            (Some(a), Some(b)) => start + a.min(b),
            (Some(a), None) => start + a,
            (None, Some(b)) => start + b,
            (None, None) => panic!("the next method closes the move's slice"),
        }
    }];
    let gate_of = |marker: &str| {
        let at = body.find(marker).expect("the call the arm's gate decides");
        let before = &body[..at];
        let gate_at = before
            .rfind("#[cfg(")
            .expect("every arm's cfg gate names itself");
        let end = before[gate_at..]
            .find(")]")
            .map(|at| gate_at + at + 2)
            .expect("the cfg attr closes");
        &before[gate_at..end]
    };
    let pointer_gate = gate_of("self.machine.drag_pointer(");
    assert!(
        pointer_gate.contains("target_os = \"macos\"")
            && !pointer_gate.contains("windows")
            && !pointer_gate.contains("not("),
        "drag_pointer is the mac arm's own gate - macos named, windows absent, \
             no negation that could smuggle Windows in: {pointer_gate}"
    );
    let live_gate = gate_of(".drag_move(");
    assert!(
        !live_gate.contains("linux"),
        "the live cadence is not a linux-only arm — Windows drags live: {live_gate}"
    );
    let executor_source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/executor/popup.rs"
    ))
    .expect("the popup core beside the crate root");
    assert!(
            executor_source.contains(
                "#[cfg(target_os = \"macos\")]\n    pub(crate) const DRAG_MODE: DragMode = DragMode::ReleaseOnly;"
            ),
            "the mac executor's drag stays release-only"
        );
    assert!(
            executor_source.contains(
                "#[cfg(not(target_os = \"macos\"))]\n    pub(crate) const DRAG_MODE: DragMode = DragMode::Live;"
            ),
            "the Windows executor's drag mode is the live one"
        );
}

#[test]
fn the_re_show_pre_grant_frame_queues_nothing() {
    // The steady-state re-show's self-hide (2026-11-18): a carried
    // `Some(true)` from the destroyed predecessor made the fresh
    // window's pre-grant inactive frame read as a real focus loss,
    // and the pump's decision hid the just-shown surface. The rule
    // the render applies must queue only a genuine GAINED->LOST
    // transition on the watched window — the seatless rest state a
    // fresh open starts from (`reset_show_watch` clears the carry)
    // and every stay-put read queue nothing.
    assert!(activation_loss_queues(Some(true), false));
    assert!(!activation_loss_queues(None, false));
    assert!(!activation_loss_queues(Some(false), false));
    assert!(!activation_loss_queues(None, true));
    assert!(!activation_loss_queues(Some(true), true));
}

#[test]
fn the_toggle_log_resets_on_the_first_dump_and_appends_after() {
    // The trace's own bound (resource-audit ra-1): dumps append,
    // so without a reset the env-gated log grows across runs
    // while `DROPTERM_TOGGLE_DEBUG` is set. The process's first
    // dump truncates the file; every later dump appends behind it.
    let dir = std::env::temp_dir().join("dropterm-toggle-log-tests-ra1");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let log = dir.join("toggle.log");
    std::fs::write(&log, "a stale run's evidence\n").expect("stale fixture");

    Shell::append_toggle_dump(&log, true, "first").expect("the first dump writes");
    Shell::append_toggle_dump(&log, false, "second").expect("a later dump writes");

    // The stale run is gone — one session's evidence per file —
    // and this run's two dumps both stand in order.
    assert_eq!(
        std::fs::read_to_string(&log).expect("the log stands"),
        "first\nsecond\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[expect(
    clippy::too_many_lines,
    reason = "the paste walk's one-shot scenario: standing panel, seated pane, verb, and row assertion in a single narrative"
)]
#[gpui::test]
fn a_paste_closes_a_standing_panel_and_records_its_row(cx: &mut gpui::TestAppContext) {
    // The covering report's model half: with the images panel
    // standing — the drawer-width pane and its backdrop over the
    // terminal — an image paste must close it first (the armed
    // pair dies with the close), the path's ledger row must
    // land, and a standing refusal verdict must retire. A paste
    // on a closed panel records the row and touches nothing
    // else.
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig::default();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let mut tabs = tab_bar::TabList::default();
    let tab = tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tabs,
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });

    let path = std::path::PathBuf::from("/cache/paste/paste-20261119-101010-1.png");
    let bytes = b"png-bytes".to_vec();
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.images_panel = PanelContainer::Overlay(OverlayPanel {
                open: true,
                armed: Some(path.clone()),
                ..OverlayPanel::default()
            });
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now(),
            ));
        });
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.note_pasted_image(tab, path.clone(), &bytes, cx);
        });
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(
            !shell.images_panel.is_open(),
            "the paste must close the standing panel"
        );
        assert_eq!(
            shell.images_panel.armed(),
            None,
            "the armed pair dies with the close"
        );
        assert_eq!(
            shell.paste_refusal, None,
            "a landed paste retires the refusal verdict"
        );
        assert!(
            shell
                .tabs
                .pasted_images(tab)
                .is_some_and(|rows| rows.iter().any(|row| row.path == path)),
            "the ledger row must record"
        );
    });

    // A paste on a closed panel: the row records, the closed
    // panel stays closed.
    let second = std::path::PathBuf::from("/cache/paste/paste-20261119-101010-2.png");
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.note_pasted_image(tab, second, b"more".as_slice(), cx);
        });
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(!shell.images_panel.is_open(), "a closed panel stays closed");
        assert_eq!(
            shell
                .tabs
                .pasted_images(tab)
                .map(<[dropterm::core::tabs::PastedImage]>::len),
            Some(2)
        );
    });
}

/// The shared scaffold of the paste-clearance tests below: a
/// shell over one empty tab, its pane-signal channel wired, and
/// the panel left standing with a row armed and a refusal verdict
/// flashing — the exact state a paste lands into. The windowed
/// context rides home with the shell (the verb calls need a
/// window).
fn shell_with_standing_panel(
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    std::sync::mpsc::Sender<view::PaneSignal>,
    TabId,
    &mut gpui::VisualTestContext,
) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig::default();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let mut tabs = tab_bar::TabList::default();
    let tab = tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tabs,
                HashMap::new(),
                config.clone(),
                signals_tx.clone(),
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.images_panel = PanelContainer::Overlay(OverlayPanel {
                open: true,
                armed: Some(std::path::PathBuf::from(
                    "/cache/paste/paste-20261119-101010-1.png",
                )),
                ..OverlayPanel::default()
            });
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now(),
            ));
        });
    });
    (shell, signals_tx, tab, cx)
}

#[gpui::test]
fn a_text_paste_signal_drops_the_standing_panel(cx: &mut gpui::TestAppContext) {
    // The covering report's second report: a keyboard text paste
    // lands while the panel stands (the pane holds the keyboard
    // under the veil) and nothing closed it — the text pasted
    // into the veil, the cursor visibly marching right under it.
    // The TextPasted signal rides the pane's text-paste funnel to
    // the pump, and the panel must yield with no ledger row
    // recorded (a text paste leaves none).
    let (shell, signals_tx, tab, cx) = shell_with_standing_panel(cx);
    signals_tx
        .send(view::PaneSignal::TextPasted)
        .expect("the signal queues");
    cx.update(|_window, cx| {
        shell.update(cx, Shell::pump);
    });
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert!(
            !shell.images_panel.is_open(),
            "the text paste must close the standing panel"
        );
        assert_eq!(
            shell.images_panel.armed(),
            None,
            "the armed pair dies with the close"
        );
        assert_eq!(
            shell.paste_refusal, None,
            "a landed paste retires the refusal verdict"
        );
        assert_eq!(
            shell
                .tabs
                .pasted_images(tab)
                .map(<[dropterm::core::tabs::PastedImage]>::len),
            Some(0),
            "a text paste records no ledger row"
        );
    });
}

#[gpui::test]
fn a_repaste_verb_pastes_with_the_panel_standing_down(cx: &mut gpui::TestAppContext) {
    // The covering report's third report: the panel's own
    // Re-paste verb wrote the row's path while its veil stood —
    // the paste landed under the very panel that issued it. The
    // verb must clear its own panel first, then reach the
    // engine's paste channel.
    // The pump hand-off (pty-gate-harness): the pane boots
    // without its pump task, so no foreign reader wake can trip
    // the test scheduler's gate; the trayed receiver dies here —
    // the verb sets the engine's `needs_update` itself.
    let _handoff = view::PanePumpHandoff::arm();
    let (shell, _signals_tx, tab, cx) = shell_with_standing_panel(cx);
    // One real pane behind the standing panel: the verb's paste
    // needs the active seat (the engine's own PTY, the boot
    // funnel's plain shell) — seated on the scaffold's own tab,
    // the active one.
    let config = DropTermConfig::default();
    let (engine, pane) = cx
        .update(|_window, cx| {
            let request = view::PaneRequest::for_command(
                &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                None,
                &config,
                &[],
            );
            view::boot_pane(cx, &config, request, None, tab, None)
        })
        .expect("boot the pane");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.panes.insert(tab, pane);
        });
    });
    let path = std::path::PathBuf::from("/cache/paste/paste-20261119-101010-1.png");
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.images_verb(
                crate::images_panel::PanelVerb::Repaste(path.clone()),
                window,
                cx,
            );
        });
    });
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert!(
            !shell.images_panel.is_open(),
            "the re-paste must not paste under its own panel"
        );
        assert_eq!(
            shell.images_panel.armed(),
            None,
            "the armed pair dies with the close"
        );
        assert!(
            engine.lock().expect("engine lock").needs_update,
            "the re-paste must reach the engine's paste funnel"
        );
    });
    drop(view::take_deferred_pane_events());
}

/// The respawn pin's `sh` profile — a literal that outgrew the
/// test it fed once `Profile` gained `input_mode` (rich-input
/// RI-1); a named constructor keeps the test under the line
/// ceiling.
fn sh_profile() -> dropterm::core::profile::Profile {
    dropterm::core::profile::Profile {
        name: "sh".to_owned(),
        command: "/bin/sh".to_owned(),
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

/// The respawn test's one-profile config: `/bin/sh` under the
/// name "sh", everything else default.
fn sh_profile_config() -> DropTermConfig {
    DropTermConfig {
        shell: Some("/bin/sh".to_string()),
        profiles: vec![sh_profile()],
        ..DropTermConfig::default()
    }
}

#[gpui::test]
fn a_profile_respawn_seeds_the_departed_pane_repair(cx: &mut gpui::TestAppContext) {
    // The respawn's keyboard hand-off (the switch-profile focus
    // loss): the swap drops its pane in place, so the departed
    // handle belongs to no live pane — the render's repair needs
    // the slot, seeded with the departed handle, never the
    // respawned pane's.
    // The pump hand-off (pty-gate-harness): neither the direct
    // boot nor the verb's internal respawn boot spawns a pump
    // task, so no foreign reader wake can trip the test
    // scheduler's gate; both trayed receivers die at the close.
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = sh_profile_config();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let mut tabs = tab_bar::TabList::default();
    let tab = tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tabs,
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });

    // One real pane behind the scaffold's tab (the active one):
    // the respawn replaces exactly it.
    let old_handle = cx.update(|_window, cx| {
        let request = view::PaneRequest::for_command(
            &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
            None,
            &config,
            &[],
        );
        let (_terminal, pane) =
            view::boot_pane(cx, &config, request, None, tab, None).expect("boot the pane");
        let handle = pane.read(cx).focus_handle();
        shell.update(cx, |shell, _| {
            shell.panes.insert(tab, pane);
        });
        handle
    });

    cx.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.switch_tab_profile(tab, 0, cx);
        });
    });
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.respawn_focus_repair,
            Some(old_handle.clone()),
            "the respawn must seed the repair slot with the departed pane's handle"
        );
        let new_handle = shell
            .panes
            .get(&tab)
            .map(|pane| pane.read(cx).focus_handle());
        assert_ne!(
            new_handle,
            Some(old_handle),
            "the respawn must replace the pane, not keep it"
        );
        assert_ne!(
            shell.respawn_focus_repair, new_handle,
            "the repair slot must never carry the respawned pane's own handle"
        );
    });
    drop(view::take_deferred_pane_events());
}

#[gpui::test]
fn a_landed_system_open_closes_the_standing_panel(cx: &mut gpui::TestAppContext) {
    // The open-behavior supersession's pin (owner ruling,
    // 2026-11-20): the Open-shaped verbs hand their path to the
    // system and the drawer closes for the launch — the launched
    // window is the feedback, the drawer gets out of its way, an
    // armed pair dies with the close like every close. The
    // launch call itself stays outside the hermetic tests (a
    // real viewer spawn), so the verb's Ok arm routes through
    // the landed seam; its refusal arm — the warn — leaves the
    // panel put, nothing opened to close for.
    let (shell, _signals_tx, _tab, cx) = shell_with_standing_panel(cx);
    cx.update(|_window, cx| {
        shell.update(cx, super::Shell::system_open_landed);
    });
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert!(
            !shell.images_panel.is_open(),
            "the landed launch must close the standing panel"
        );
        assert_eq!(
            shell.images_panel.armed(),
            None,
            "the armed pair dies with the close"
        );
    });
}

struct ConfirmVerbProbe {
    fired: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl gpui::Render for ConfirmVerbProbe {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let cancel: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("cancel"))
        };
        let proceed: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("proceed"))
        };
        // The verbs at known seats — the window's own top-left
        // corners, inside sized frames — so the click needs no
        // card-layout geometry.
        gpui::div()
            .size_full()
            .child(gpui::div().absolute().top_0().left_0().child(confirm_verb(
                "probe-cancel",
                "Cancel",
                false,
                cancel,
            )))
            .child(
                gpui::div()
                    .absolute()
                    .top_0()
                    .left(px(200.))
                    .child(confirm_verb("probe-proceed", "Close Tab", true, proceed)),
            )
    }
}

struct CloseConfirmProbe {
    fired: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    focus: gpui::FocusHandle,
    /// The armed verb — the shell's own slot in miniature, and
    /// the cycle/press closures below in miniature: the pair is
    /// written to mirror `close_confirm_modal`'s, so a drift on
    /// either side fails these walks. The `Rc` lets the closures
    /// reach the slot the way the shell's actions reach its own.
    armed: std::rc::Rc<std::cell::Cell<Option<usize>>>,
}

impl gpui::Render for CloseConfirmProbe {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let cancel: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("cancel"))
        };
        let proceed: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("proceed"))
        };
        // The probe's own cycle/press, the shell's actions
        // mirrored: Tab cycles the armed slot, Enter presses it.
        // The verbs ride in cloned, the originals stay for the
        // layer's click wiring.
        let armed = std::rc::Rc::clone(&self.armed);
        let cycle = |first: usize, step: usize| -> ModalFn {
            let armed = std::rc::Rc::clone(&armed);
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| {
                let index = match armed.get() {
                    None => first,
                    Some(index) => (index + step) % CLOSE_CONFIRM_VERBS,
                };
                armed.set(Some(index));
                fired
                    .borrow_mut()
                    .push(if index == 0 { "cycle 0" } else { "cycle 1" });
            })
        };
        let next = cycle(0, 1);
        let prev = cycle(CLOSE_CONFIRM_VERBS - 1, CLOSE_CONFIRM_VERBS - 1);
        let press: ModalFn = {
            let armed = std::rc::Rc::clone(&self.armed);
            let listener_cancel = std::rc::Rc::clone(&cancel);
            let listener_proceed = std::rc::Rc::clone(&proceed);
            std::rc::Rc::new(move |window: &mut Window, cx: &mut App| match armed.get() {
                None => {}
                Some(0) => listener_cancel(window, cx),
                Some(_) => listener_proceed(window, cx),
            })
        };
        let colors = tab_bar::strip_pair(None);
        close_confirm_layer(
            "probe",
            colors,
            &self.focus,
            gpui::div().into_any_element(),
            &cancel,
            &proceed,
            &next,
            &prev,
            &press,
            self.armed.get(),
        )
    }
}

/// The close-confirm probe's mount: the modal layer over the
/// shell's own band shape, drawn once, its keyboard focused —
/// the palette's own harness shape, hosted by the Kit Root. The
/// hosting is the point: the app's windows are KitRoot-hosted
/// (`open_shaped_window`), and the Kit Root's surface div carries
/// the `Root` key context whose tab bindings sit above every
/// other surface's. A probe mounted bare hides that context from
/// the dispatch path, so its pins pass while the real window
/// routes Tab to the Root's traversal — the exact harness drift
/// that landed the sink green on 2026-11-26 while the hardware
/// stayed dead.
fn mount_close_confirm_probe(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::VisualTestContext,
    gpui::Entity<CloseConfirmProbe>,
    std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
) {
    cx.update(gpui_component::init);
    // The boot's close-confirm binds: the verbs' keys in the
    // modal's own context, so they outrank the Kit Root's
    // `Root`-context tab traversal this mount deliberately hosts.
    cx.update(|cx| {
        cx.bind_keys([
            gpui::KeyBinding::new("tab", CloseConfirmNextVerb, Some("close-confirm")),
            gpui::KeyBinding::new("shift-tab", CloseConfirmPrevVerb, Some("close-confirm")),
            gpui::KeyBinding::new("enter", CloseConfirmPressVerb, Some("close-confirm")),
            gpui::KeyBinding::new("space", CloseConfirmPressVerb, Some("close-confirm")),
        ]);
    });
    let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let probe = std::rc::Rc::clone(&fired);
    let handle = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(640.), px(400.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                let probe = cx.new(|cx| CloseConfirmProbe {
                    fired: probe,
                    focus: cx.focus_handle(),
                    armed: std::rc::Rc::new(std::cell::Cell::new(None)),
                });
                cx.new(|cx| KitRoot::new(probe, window, cx))
            },
        )
        .expect("open the modal probe window")
    });
    let root: gpui::Entity<KitRoot> = cx.update(|cx| {
        handle
            .root(cx)
            .expect("the probe window rides its Kit Root")
    });
    let entity: gpui::Entity<CloseConfirmProbe> = cx.update(|cx| {
        root.read(cx)
            .view()
            .clone()
            .downcast::<CloseConfirmProbe>()
            .expect("the probe is the Root's own content")
    });
    let mut cx = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    // The layer's keyboard hold: focused, the modal's standing
    // shape once the shell's arm has taken the seat.
    cx.update(|window, cx| {
        let focus = entity.read(cx).focus.clone();
        focus.focus(window, cx);
    });
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    (cx, entity, fired)
}

#[gpui::test]
fn a_modal_button_click_routes_its_verb(cx: &mut gpui::TestAppContext) {
    // The Kit-Button migration's pin, the close-confirm's own
    // copy of the images panel's: the modal's verbs moved from
    // on_mouse_down divs to Button on_click — a full press and
    // release must route the verb (the bare divs this replaces
    // gave the hand no hover or pressed feedback at all, and
    // fired on the raw press instead of a click).
    cx.update(gpui_component::init);
    let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let probe = std::rc::Rc::clone(&fired);
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(640.), px(400.)),
                    })),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| ConfirmVerbProbe { fired: probe }),
            )
        })
        .expect("open the verb probe window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });

    // A full click on each verb: the quiet Cancel, then the
    // danger Close Tab.
    cx.simulate_click(gpui::point(px(20.), px(14.)), gpui::Modifiers::default());
    cx.simulate_click(gpui::point(px(220.), px(14.)), gpui::Modifiers::default());
    assert_eq!(
        *fired.borrow(),
        vec!["cancel", "proceed"],
        "the modal button clicks must route their verbs: {:?}",
        fired.borrow()
    );
}

#[gpui::test]
fn a_card_press_stays_and_a_scrim_press_cancels(cx: &mut gpui::TestAppContext) {
    // The occlusion pin (the images panel's nested-backdrop
    // lesson applied to the modal): the card's own occlusion
    // must keep its presses — the buttons' included — off the
    // scrim's cancel listener, so a click on the card's bare
    // interior records nothing while a press on the exposed
    // scrim is the one cancel. The nested build without the
    // occlusion saw every card press bubble into the scrim and
    // cancel under the user's hand.
    let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);

    // The card's bare interior (the centered 320 px card holds
    // this seat; the right-justified verbs sit far right of it).
    cx.simulate_click(gpui::point(px(200.), px(200.)), gpui::Modifiers::default());
    assert!(
        fired.borrow().is_empty(),
        "a card interior press cancelled the modal: {:?}",
        fired.borrow()
    );

    // The exposed scrim, left of the card.
    cx.simulate_click(gpui::point(px(40.), px(40.)), gpui::Modifiers::default());
    assert_eq!(
        *fired.borrow(),
        vec!["cancel"],
        "the scrim press must be the one cancel"
    );
}

#[gpui::test]
fn one_tab_arms_cancel_and_enter_presses_it(cx: &mut gpui::TestAppContext) {
    // The close-confirm keyboard's own pin: Tab arms the first
    // verb with the ring, Enter presses it. The harness hosts the
    // probe in the Kit Root, so the `Root` context's traversal
    // binding is live — the 2026-11-30 dead keyboard (bindings
    // outrank listeners, so the key-down sink never saw Tab) and
    // the 2026-11-26 Escape-only modal both fail here.
    let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
    cx.simulate_keystrokes("tab enter");
    assert_eq!(
        *fired.borrow(),
        ["cycle 0", "cancel"],
        "Tab arms the first verb, Enter presses it"
    );
}

#[gpui::test]
fn two_tabs_cycle_to_proceed(cx: &mut gpui::TestAppContext) {
    let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
    cx.simulate_keystrokes("tab tab enter");
    assert_eq!(
        *fired.borrow(),
        ["cycle 0", "cycle 1", "proceed"],
        "two Tabs cycle to the destructive verb"
    );
}

#[gpui::test]
fn shift_tab_cycles_back(cx: &mut gpui::TestAppContext) {
    let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
    cx.simulate_keystrokes("tab tab shift-tab enter");
    assert_eq!(
        *fired.borrow(),
        ["cycle 0", "cycle 1", "cycle 0", "cancel"],
        "Shift-Tab cycles back"
    );
}

#[gpui::test]
fn an_unarmed_enter_is_swallowed(cx: &mut gpui::TestAppContext) {
    // The swallow rule's edge: with no verb armed, Enter dies on
    // the path — never a silent proceed on a modal the keyboard
    // never walked.
    let (mut cx, _entity, fired) = mount_close_confirm_probe(cx);
    cx.simulate_keystrokes("enter");
    assert!(
        fired.borrow().is_empty(),
        "an unarmed Enter must not fire any verb: {:?}",
        fired.borrow()
    );
}

#[gpui::test]
fn a_landed_open_hides_a_stay_open_surface_itself(cx: &mut gpui::TestAppContext) {
    // The ruling's second leg: a grab-holding surface
    // (`hide_on_focus_loss` on) loses its keyboard to the viewer
    // and the focus-loss hide walks it out — the launch sends
    // nothing. A stay-open surface (`off`) shares focus and
    // never loses it that way, so the landed launch hands its
    // own Hide through the pane-signal channel: the same funnel
    // the Hide action rides, decided at the tick's window point.
    let (shell, _signals_tx, _tab, cx) = shell_with_standing_panel(cx);
    // Flag on: the launch hands nothing — the viewer's grab runs
    // the natural focus-loss hide.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.inputs.hide_on_focus_loss = true;
        });
    });
    cx.update(|_, cx| {
        shell.update(cx, super::Shell::system_open_landed);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(
            shell.pane_signals.try_recv().is_err(),
            "the grab-holding surface hides through focus loss, never through the launch"
        );
    });
    // Flag off: the stay-open surface hands its own Hide into
    // the pane-signal channel — the same funnel the Hide action
    // rides (the funnel's consume side is the machine's own
    // decide_hide pin).
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.inputs.hide_on_focus_loss = false;
        });
    });
    cx.update(|_, cx| {
        shell.update(cx, super::Shell::system_open_landed);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(
            matches!(shell.pane_signals.try_recv(), Ok(view::PaneSignal::Hide)),
            "the stay-open surface must hand its own hide for the launch"
        );
    });
}

/// The hide button's door rides the chord's own funnel (close-button
/// R1): `request_hide` sends `PaneSignal::Hide` down the wire the
/// pump drains at the tick, once, and never the debounced verb
/// queue.
#[gpui::test]
fn request_hide_sends_the_pane_signal(cx: &mut gpui::TestAppContext) {
    let (wire, cx) = shell_with_signal_wire(cx);
    let (shell, _verbs, _signals, _phase) = wire;
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.request_hide());
        let shell = shell.read(cx);
        assert!(
            matches!(shell.pane_signals.try_recv(), Ok(view::PaneSignal::Hide)),
            "the wire holds the hide"
        );
        assert!(shell.pane_signals.try_recv().is_err(), "and one hide alone");
    });
}

#[test]
fn the_thumbs_cache_sheds_orphans_when_a_tab_closes() {
    // The thumbnail cache's lifetime bound (ra-2): decoded panel
    // thumbnails outlived their tabs — the panel only ever shows
    // ledgers that are still alive, so a path no live ledger
    // holds is unreachable and drops at the close. A duplicate
    // tab shares its source's paths, so the rule is the union of
    // live ledgers: a path held by a second tab survives the
    // first's close.
    let mut tabs = tab_bar::TabList::default();
    let first = tabs.spawn(false);
    let second = tabs.spawn(false);
    let shared = std::path::PathBuf::from("/cache/paste/paste-20261108-140301-1.png");
    let only_first = std::path::PathBuf::from("/cache/paste/paste-20261108-140301-2.png");
    tabs.note_pasted_image(first, shared.clone(), b"bytes");
    tabs.note_pasted_image(first, only_first.clone(), b"bytes");
    tabs.note_pasted_image(second, shared.clone(), b"bytes");

    let mut thumbs = HashMap::new();
    thumbs.insert(shared.clone(), 1u8);
    thumbs.insert(only_first.clone(), 2u8);
    assert_eq!(Shell::prune_orphaned_thumbs(&mut thumbs, &tabs), 0);

    let _ = tabs.close(first);
    assert_eq!(Shell::prune_orphaned_thumbs(&mut thumbs, &tabs), 1);
    assert!(thumbs.contains_key(&shared));
    assert!(!thumbs.contains_key(&only_first));
}

#[test]
fn the_session_shape_detects_every_structural_change() {
    // The change detector's coverage (gpui-parity Task 3): every
    // structural truth the save triggers on moves the shape — a
    // reorder, a pin, a rename pin, an active switch, a cwd move
    // — while shell-title churn stays quiet. Ids are deterministic
    // from a default list, so a fresh two-tab pair is the shared
    // baseline each mutation compares against.
    use dropterm::core::tabs::MoveDirection;

    fn two_tabs() -> tab_bar::TabList {
        let mut tabs = tab_bar::TabList::default();
        let first = tabs.spawn(false);
        let _ = tabs.spawn(false);
        // The spawns leave the second active; the baseline holds
        // the first so the switch arm has a direction.
        tabs.select(first);
        tabs
    }
    let baseline = session_shape(&two_tabs());

    let mut moved = two_tabs();
    let second = moved.records()[1].id;
    moved.move_by(second, MoveDirection::Left);
    assert_ne!(session_shape(&moved), baseline, "a reorder marks");

    let mut pinned = two_tabs();
    let first = pinned.records()[0].id;
    pinned.toggle_pin(first);
    assert_ne!(session_shape(&pinned), baseline, "a pin marks");

    let mut renamed = two_tabs();
    renamed.commit_rename(first, "work");
    assert_ne!(session_shape(&renamed), baseline, "a rename pin marks");

    let mut labelled = two_tabs();
    let label = dropterm::core::tabs::TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    labelled.set_label(first, Some(label));
    assert_ne!(session_shape(&labelled), baseline, "a label marks");
    let labelled_shape = session_shape(&labelled);
    labelled.set_label(first, None);
    assert_ne!(session_shape(&labelled), labelled_shape, "a clear marks");

    let mut switched = two_tabs();
    switched.select(second);
    assert_ne!(session_shape(&switched), baseline, "a switch marks");

    let mut retitled = two_tabs();
    retitled.sync_title(first, Some("churn".to_string()), None);
    assert_eq!(
        session_shape(&retitled),
        baseline,
        "a shell title without a cwd move stays quiet (the Guake cadence)"
    );

    let mut cd = two_tabs();
    cd.sync_title(
        first,
        Some("elsewhere".to_string()),
        Some(std::path::PathBuf::from("/elsewhere")),
    );
    assert_ne!(session_shape(&cd), baseline, "a cwd move marks");
}

/// Pins `XDG_STATE_HOME` to `dir` for the guard's lifetime and
/// restores the process's prior value on drop — the quit tests'
/// session writes land inside `dir`, never the developer's own
/// state (the TERM test's save/restore precedent; no parallel test
/// of this crate reads the real state dir).
struct XdgStateRedirect(Option<std::ffi::OsString>);

impl XdgStateRedirect {
    fn to(dir: &std::path::Path) -> Self {
        // SAFETY: single-threaded within the owning test's
        // critical section; restored in Drop below.
        unsafe {
            let prior = std::env::var_os("XDG_STATE_HOME");
            std::env::set_var("XDG_STATE_HOME", dir);
            Self(prior)
        }
    }
}

impl Drop for XdgStateRedirect {
    fn drop(&mut self) {
        // SAFETY: as above — restoring what the process carried.
        unsafe {
            match self.0.take() {
                Some(value) => std::env::set_var("XDG_STATE_HOME", value),
                None => std::env::remove_var("XDG_STATE_HOME"),
            }
        }
    }
}

/// The quit-decision scaffold (tray Task T2, grown by T3): a shell
/// over one empty tab with its verb channel's and tray channel's
/// senders in hand — the exact wires a forwarded `quit` and a
/// tray activation ride (`shell_with_standing_panel`'s shape,
/// minus its standing panel, plus the senders).
fn shell_with_verb_wire(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
) -> (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::sync::mpsc::Sender<crate::tray::TrayAction>,
    &mut gpui::VisualTestContext,
) {
    let ((shell, verbs, tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, config, Verdict::LayerShell);
    (shell, verbs, tray, cx)
}

/// The mode-aware verb-wire scaffold's handles: the shell, both
/// senders, and the published phase's handle — a plain-mode shell
/// has no measuring pass, so a test seeds the retained output
/// itself, and the phase is what `--is-visible` derives from.
type VerbWire = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::sync::mpsc::Sender<crate::tray::TrayAction>,
    Arc<std::sync::Mutex<SurfacePhase>>,
);

/// [`shell_with_verb_wire`] under a chosen surface strategy.
fn shell_with_verb_wire_in_mode(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
    mode: Verdict,
) -> (VerbWire, &mut gpui::VisualTestContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let (verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (tray_tx, tray_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
    let mut tabs = tab_bar::TabList::default();
    tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        let shell_phase = Arc::clone(&phase);
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                mode,
                SurfaceInputs::from_config(&config),
                shell_phase,
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tabs,
                HashMap::new(),
                config,
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                tray_rx,
                // Dormant here too: nothing dispatches Lua in
                // this scaffold.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(mode),
            )
        })
    });
    ((shell, verbs_tx, tray_tx, phase), cx)
}

/// The pane-signal tests' scaffold handles: the shell, both wires
/// (the verb channel a dispatch-shaped probe rides, the signal
/// channel the panes hold), and the published phase's handle.
type SignalWire = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::sync::mpsc::Sender<view::PaneSignal>,
    std::sync::Arc<std::sync::Mutex<SurfacePhase>>,
);

/// The scaffold the pane-signal tests share: the shell plus both
/// wires and the published phase's handle, so a test can read
/// what the tick published.
fn shell_with_signal_wire(
    cx: &mut gpui::TestAppContext,
) -> (SignalWire, &mut gpui::VisualTestContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let (verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let phase = Arc::new(std::sync::Mutex::new(SurfacePhase::Hidden));
    let mut tabs = tab_bar::TabList::default();
    tabs.spawn(false);
    let signals_wire = signals_tx.clone();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        let shell_phase = Arc::clone(&phase);
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&DropTermConfig::default()),
                shell_phase,
                Arc::new(std::sync::Mutex::new(0u32)),
                verbs_rx,
                // The scaffold's startup action: Hide, not the
                // default Toggle — the surface stands hidden
                // while the first pump still arms the toggle
                // debounce exactly as any accepted verb does,
                // which is the pane-signal tests' precondition.
                cli::Action::Hide,
                tabs,
                HashMap::new(),
                DropTermConfig::default(),
                signals_wire,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    ((shell, verbs_tx, signals_tx, phase), cx)
}

#[gpui::test]
fn a_quit_verb_bypasses_the_debounce_persists_then_quits(cx: &mut gpui::TestAppContext) {
    // The quit decision layer (tray Task T2): a quit must not be
    // dropped by the toggle debounce — the guard sees only
    // toggle-shaped verbs, and this pump dispatches the startup
    // Toggle plus a queued one before the quit, so the 150 ms
    // window is genuinely armed when the quit arrives. The quit's
    // own order is fixed inside the dispatch: the session write
    // happens before the exit request, so when the pump returns
    // quit the file is already on disk — the tick's cx.quit() is
    // the next and final step. The persistence-toggle half rides
    // the same test on purpose: the redirect is a process-global
    // env write, and two parallel gpui tests each mutating
    // `XDG_STATE_HOME` race — one scoped redirect at a time,
    // sequentially, is the hygiene the TERM test's precedent
    // demands.
    let state = std::env::temp_dir().join(format!("dropterm-quit-test-{}", std::process::id()));
    {
        let _xdg = XdgStateRedirect::to(&state);
        let (shell, verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
        verbs.send(cli::Action::Toggle).expect("the toggle queues");
        verbs.send(cli::Action::Quit).expect("the quit queues");
        let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
        assert!(
            pumped.quit,
            "the quit must not be dropped by the armed toggle debounce"
        );
        assert!(
            dropterm::core::session::state_file_path().is_file(),
            "the session persisted before the quit landed"
        );
    }
    std::fs::remove_dir_all(&state).ok();
    // The persistence toggle gates the quit write exactly as it
    // gates the debounced tick's ("disabled, the file on disk
    // waiting untouched"): a quit must not resurrect a session the
    // user turned persistence off for — but the quit itself is
    // unconditional (the T-A ruling on the interpretation).
    let state = std::env::temp_dir().join(format!("dropterm-quit-off-test-{}", std::process::id()));
    {
        let _xdg = XdgStateRedirect::to(&state);
        let config = DropTermConfig {
            session_persistence_enabled: false,
            ..DropTermConfig::default()
        };
        let (shell, verbs, _tray, cx) = shell_with_verb_wire(cx, config);
        verbs.send(cli::Action::Quit).expect("the quit queues");
        let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
        assert!(pumped.quit, "the quit is unconditional");
        assert!(
            !dropterm::core::session::state_file_path().is_file(),
            "a disabled persistence leaves the session file untouched"
        );
    }
    std::fs::remove_dir_all(&state).ok();
}

#[test]
fn a_tray_toggle_is_swallowed_only_over_a_fresh_focus_loss_hide() {
    // The tray click's two halves (owner report 2026-11-21, "not
    // handling show/hide properly"): the press unfocuses the
    // shown surface — with `hide_on_focus_loss` on, the hide
    // funnel fires a tick before the SNI `Activate`'s Toggle
    // arrives — and the Toggle, dispatched against the just-hidden
    // surface, would re-show what the same click just hid. The
    // swallow covers exactly that pairing: hidden NOW, hidden by
    // a focus loss JUST NOW. A plain hidden toggle (no focus loss
    // behind it), a stale one (the window past), and a shown
    // surface's toggle all pass through untouched.
    use dropterm::core::intent::SurfaceHandle;
    use dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE;
    let now = Instant::now();
    let shown = SurfaceState::Shown(SurfaceHandle::next());
    let hiding = SurfaceState::Hiding(SurfaceHandle::next());
    let hidden = SurfaceState::Hidden;
    assert!(
        tray_toggle_swallowed(&hidden, Some(now), now),
        "the same click's focus-loss hide swallows its own Toggle"
    );
    assert!(
        tray_toggle_swallowed(&hiding, Some(now), now),
        "the slide-out the focus loss started swallows it too — the Toggle \
             would otherwise reverse-show the hide mid-flight"
    );
    assert!(
        !tray_toggle_swallowed(&shown, Some(now), now),
        "a shown surface's toggle is never swallowed"
    );
    assert!(
        !tray_toggle_swallowed(&hidden, None, now),
        "a plain hidden toggle — the summon — still shows"
    );
    let stale = now
        .checked_sub(TOGGLE_DEBOUNCE + Duration::from_millis(50))
        .expect("an instant comfortably before the window");
    assert!(
        !tray_toggle_swallowed(&hidden, Some(stale), now),
        "a focus-loss hide outside the window no longer swallows"
    );
}

#[gpui::test]
fn a_tray_click_hides_once_not_hide_then_reshow(cx: &mut gpui::TestAppContext) {
    // The end-to-end repro of the owner's report: shown and
    // focused, the tray click's press unfocuses the surface (the
    // focus-loss hide fires on the next pump), then the click's
    // release delivers the SNI Activate's Toggle (the pump after
    // that). The end state must be hidden — once — never the
    // hide-then-reshow flicker the two independent signals
    // produced without coalescing. The report's config carried
    // `hide_on_focus_loss` on, so the fixture states it.
    let (shell, _verbs, tray, cx) = shell_with_verb_wire(
        cx,
        DropTermConfig {
            slide_animation_enabled: true,
            hide_on_focus_loss: true,
            ..DropTermConfig::default()
        },
    );
    // Consume the startup toggle on its own pump.
    cx.update(|_window, cx| {
        shell.update(cx, Shell::pump);
    });
    // The state a real show leaves: shown on a handle, the focus
    // latch armed by the map-time GAINED.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.machine.state =
                SurfaceState::Shown(dropterm::core::intent::SurfaceHandle::next());
            shell.machine.focused = true;
            shell.focus_lost = true;
        });
    });
    // The click's first half: the press's activation loss runs
    // the focus-loss hide (`hide_on_focus_loss` on, as the fixture
    // states it) — the surface enters its slide-out, `Hiding`.
    let hidden_by_focus_loss = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hiding(_) | SurfaceState::Hidden
        ),
        "the focus-loss half of the click hides (`hide_on_focus_loss` on, as the fixture states it)"
    );
    assert!(
        !hidden_by_focus_loss.quit,
        "sanity: the focus-loss hide is not a quit"
    );
    // The click's second half: the release's Activate Toggle. It
    // must be swallowed by its own click's focus-loss hide — not
    // re-show the surface the same click just hid.
    tray.send(crate::tray::TrayAction::Toggle)
        .expect("the tray activation queues");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hiding(_) | SurfaceState::Hidden
        ),
        "the tray Toggle after its own focus-loss hide stays hidden — no re-show"
    );
}

#[test]
fn the_tray_actions_map_onto_the_verb_queue() {
    // The tray drain's one mapping (tray Task T3): Toggle rides
    // the same debounced funnel a forwarded toggle rides, Quit the
    // same debounce-bypassing peel — and About maps to no verb: it
    // is the card's open action, queued by the drain itself
    // (about-popup spec, R1; no phantom verb).
    assert_eq!(
        tray_verb(crate::tray::TrayAction::Toggle),
        Some(cli::Action::Toggle)
    );
    assert_eq!(
        tray_verb(crate::tray::TrayAction::Quit),
        Some(cli::Action::Quit)
    );
    assert_eq!(tray_verb(crate::tray::TrayAction::About), None);
}

#[gpui::test]
fn a_tray_quit_quits_through_the_verb_funnel(cx: &mut gpui::TestAppContext) {
    // The tray drain beside the verbs (tray Task T3): the
    // backend's activation reaches the pump on its own channel and
    // dispatches as the verb it maps to — a tray Quit takes the
    // same debounce-bypassing path a forwarded `dropterm quit`
    // does. Persistence stays off here so the quit's write cannot
    // reach the owner's real session file: this scaffold's tab
    // holds no pane, and the capture would save an empty session.
    // T2's redirected test pins the write itself; this pins the
    // drain.
    let (shell, _verbs, tray, cx) = shell_with_verb_wire(cx, window_test_config());
    tray.send(crate::tray::TrayAction::Quit)
        .expect("the tray activation queues");
    let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert!(pumped.quit, "the tray's Quit must reach the quit path");
}

#[gpui::test]
fn a_tray_about_shows_a_hidden_terminal_and_opens_the_card(cx: &mut gpui::TestAppContext) {
    // The About wiring (about-popup spec, R3): a hidden terminal
    // is shown first — the show half every tab-facing verb rides —
    // and the card's open queues behind it, one pump's actions in
    // that order of business. The scaffold's own startup Toggle is
    // retired unread, so the pump reads the About's drain alone.
    let (shell, _verbs, tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    shell.update(cx, |shell, _| shell.pending_startup = None);
    tray.send(crate::tray::TrayAction::About)
        .expect("the tray activation queues");
    let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert!(
        pumped
            .actions
            .iter()
            .any(|action| matches!(action, Action::OpenAbout)),
        "the tray's About arrives as the card's open action"
    );
    assert!(
        pumped.actions.iter().any(|action| matches!(
            action,
            Action::OpenMeasuring { .. } | Action::OpenShaped { .. }
        )),
        "a hidden terminal is shown first — the show's intents ride the same pump"
    );
}

#[gpui::test]
fn with_the_terminal_showing_the_trays_about_opens_the_card_alone(cx: &mut gpui::TestAppContext) {
    // R3's other half: a showing terminal only gains the card —
    // no show intent rides, nothing hides. The scaffold's own
    // startup Toggle is retired unread, and the show half runs
    // through its own fixture, so the pump reads the About alone.
    let (shell, _verbs, tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    shell.update(cx, |shell, _| shell.pending_startup = None);
    show_and_apply(&shell, cx);
    tray.send(crate::tray::TrayAction::About)
        .expect("the tray activation queues");
    let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert!(
        pumped
            .actions
            .iter()
            .any(|action| matches!(action, Action::OpenAbout)),
        "the tray's About arrives as the card's open action"
    );
    assert!(
        pumped
            .actions
            .iter()
            .all(|action| matches!(action, Action::OpenAbout)),
        "a showing terminal gains the card alone"
    );
}

/// The tray's funnel is alive in the cfg a user gets (windows-tray,
/// P3): both of the drain's gates name Windows. Only a source pin can
/// hold it — `cargo test` sets `test`, and the gate admits `test`, so
/// no behavioral test sees a release build's `None`.
#[test]
fn the_tray_funnels_two_gates_name_windows() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let gate = production
        .split("fn tray_verb(")
        .nth(1)
        .and_then(|rest| rest.split("match action {").next())
        .expect("the map and its match");
    assert!(
        gate.contains(r#"target_os = "windows""#),
        "tray_verb's gate names Windows: a release build maps no verb otherwise"
    );
    let gate = production
        .split("actions.push(Action::OpenAbout);")
        .next()
        .and_then(|before| before.rsplit('#').next())
        .expect("the push and its attribute");
    assert!(
        gate.contains(r#"target_os = "windows""#),
        "the About push's gate names Windows: a release build opens no card otherwise"
    );
}

/// The tray's About reaches the card on Windows (windows-tray, the
/// owner's ruling of 2026-12-03): `Action` is the `PopUp` list's
/// there, so that list names `OpenAbout` and its apply has the
/// arm. Pinned as text, because that apply compiles only on mac
/// and Windows and no Linux test can dispatch through it.
#[test]
fn the_trays_about_reaches_the_card_through_the_popup_executor() {
    let vocabulary = include_str!("../executor/popup.rs")
        .split("pub(crate) enum Action {")
        .nth(1)
        .and_then(|rest| rest.split("\n}").next())
        .expect("the PopUp vocabulary");
    assert!(
        vocabulary.contains("OpenAbout,"),
        "the PopUp vocabulary names OpenAbout: no card can be queued on Windows otherwise"
    );
    let apply = include_str!("../app_shell.rs")
        .split("\nmod tests {")
        .next()
        .expect("the production half")
        .split("#[cfg(any(target_os = \"macos\", target_os = \"windows\"))]\nfn apply_action(")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .expect("the PopUp apply");
    assert!(
        apply.contains("Action::OpenAbout =>"),
        "the PopUp apply opens the card: a queued OpenAbout would be a dead letter otherwise"
    );
}

#[gpui::test]
fn the_card_closes_by_its_button_escape_and_a_scrim_press_and_returns_the_keyboard(
    cx: &mut gpui::TestAppContext,
) {
    // R2's three doors over an open Settings (R5): each closes the
    // card, and the keyboard returns to the popup beneath —
    // Settings' own handle here (keyboard rule 3).
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
    );
    settings.update(|_, cx| crate::tray::bind_about_keys(cx));
    for route in ["about-close", "escape", "scrim"] {
        settings.update(|_, cx| shell.update(cx, Shell::open_about));
        settings.run_until_parked();
        assert!(
            settings.debug_bounds("about-card").is_some(),
            "the card renders over Settings"
        );
        match route {
            "about-close" => {
                let at = settings
                    .debug_bounds("about-close")
                    .expect("the close renders")
                    .center();
                settings.simulate_click(at, gpui::Modifiers::default());
            }
            "escape" => settings.simulate_keystrokes("escape"),
            _ => {
                // A point on the scrim, left of the centered card.
                let root = settings
                    .debug_bounds("about-root")
                    .expect("the card renders");
                let at = gpui::point(root.origin.x + gpui::px(40.), root.origin.y + gpui::px(40.));
                settings.simulate_click(at, gpui::Modifiers::default());
            }
        }
        settings.run_until_parked();
        assert!(
            settings.debug_bounds("about-card").is_none(),
            "the card leaves by {route}"
        );
        // The repair's follow-up frame: the slot restored at the
        // close's own frame lands on this one (paint_settings's
        // shape, the wizard pin's precedent).
        settings.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        settings.update(|window, cx| {
            assert!(
                shell.read(cx).settings_capture_focus.is_focused(window),
                "the keyboard returns to Settings after {route}"
            );
        });
    }
}

#[gpui::test]
fn a_hide_and_show_leaves_the_card(cx: &mut gpui::TestAppContext) {
    // R6: the card rides the terminal's switch like every popup —
    // a hide and show finds it as it was left, PAB6's untouched
    // slot.
    let ((shell, verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    let debounce =
        dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE + std::time::Duration::from_millis(10);
    cx.update(|_, cx| shell.update(cx, Shell::open_about));
    for step in ["the show", "the hide", "the show again"] {
        std::thread::sleep(debounce);
        verbs.send(cli::Action::Toggle).expect("the switch queues");
        pump_and_apply(&shell, cx);
        cx.update(|_, cx| {
            assert!(shell.read(cx).about.is_some(), "the card survives {step}");
        });
    }
}

/// The slide-tick tests' handles: the shell, its verb wire, the
/// observer's notify count, and the observer's own subscription
/// (dropped, the observer is gone).
type SlideWire = (
    Entity<Shell>,
    std::sync::mpsc::Sender<cli::Action>,
    std::rc::Rc<std::cell::Cell<u32>>,
    gpui::Subscription,
);

/// A shown surface at rest under the slide, observed: the scaffold
/// of the tests that count a tick's notifies. The slide-in has
/// parked, and the scaffold's plugin host, which reports its
/// thread's birth to the first tick that drains it (a notify), is
/// replaced by a dormant one, so the count is the slide's alone; the
/// tests assert that the ticks sent it no command. The count rides
/// an observer of the shell, because the test rig repaints every
/// view on every draw: a render count cannot tell a requested frame
/// from a forced one.
fn shown_at_rest_under_the_slide(
    cx: &mut gpui::TestAppContext,
) -> (SlideWire, &mut gpui::VisualTestContext) {
    let config = DropTermConfig {
        slide_animation_enabled: true,
        session_persistence_enabled: false,
        ..DropTermConfig::default()
    };
    let ((shell, verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, config, Verdict::LayerShell);
    // The retained output stands the steady-state show up: one
    // shaped window, its root the shell, the slide-in armed.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1280, 720));
        });
    });
    show_and_apply(&shell, cx);
    // The slide-in rests: its clock runs out and a tick's park pass
    // clears it, the way every show leaves the drawer.
    std::thread::sleep(std::time::Duration::from_millis(SLIDE_DURATION_MS + 20));
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_window, cx| {
        let machine = &shell.read(cx).machine;
        assert!(machine.slide.is_none(), "the slide-in parked");
        assert!(
            matches!(machine.state, SurfaceState::Shown(_)),
            "the surface rests shown"
        );
    });
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new());
        });
    });
    let notified = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let watch = cx.update(|_window, cx| {
        let notified = std::rc::Rc::clone(&notified);
        cx.observe(&shell, move |_, _| notified.set(notified.get() + 1))
    });
    ((shell, verbs, notified, watch), cx)
}

/// Whether the shell's plugin host is still dormant: no tick sent
/// it a command, so none of its reports can have notified.
fn host_dormant(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> bool {
    cx.update(|_window, cx| !shell.read(cx).lua_host.spawned())
}

/// A hide the tick decides asks for the frame that mounts its slide
/// (the hotkey's close reading as judder, 2026-12-05): the slide's
/// animation element exists only once `Shell::render` runs with a
/// live slide, and the tick notifies only on the flips its own
/// passes decide. A decided slide nobody asks a frame for runs its
/// clock from the decision while the drawer stands still, then
/// jumps to a mid-slide pose at the next unrelated notify, or never
/// moves before the park pass destroys it. The hide is the case: it
/// returns no intent, so no window action draws it, where the show
/// opens the window that draws it. A tick at rest is the control:
/// it notifies nothing.
#[gpui::test]
fn a_hide_the_tick_decides_asks_for_the_frame_that_mounts_its_slide(cx: &mut gpui::TestAppContext) {
    let ((shell, verbs, notified, _watch), cx) = shown_at_rest_under_the_slide(cx);
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    assert_eq!(notified.get(), 0, "a tick at rest notifies nothing");
    assert!(
        host_dormant(&shell, cx),
        "a tick at rest sends the host nothing"
    );

    verbs.send(cli::Action::Toggle).expect("the hide queues");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_window, cx| {
        let machine = &shell.read(cx).machine;
        assert!(
            matches!(machine.state, SurfaceState::Hiding(_)),
            "the toggle decided the hide"
        );
        let Some(playing) = machine.slide else {
            panic!("the hide armed a slide");
        };
        assert_eq!(
            playing.active.direction,
            slide::Direction::Out,
            "the hide's slide runs out"
        );
    });
    assert_eq!(
        notified.get(),
        1,
        "the tick that decided the hide must ask for the frame that mounts its slide"
    );
    assert!(
        host_dormant(&shell, cx),
        "the hide's tick sends the host nothing"
    );
}

/// The reversal of an out-slide that already ran its course asks
/// for the frame that mounts it too (2026-12-05): its element is
/// done and requests no frame, and no tick has parked the slide, so
/// the tick that decides the re-target is the one ask its mount
/// gets.
#[gpui::test]
fn a_reversal_the_tick_decides_asks_for_the_frame_that_mounts_its_slide(
    cx: &mut gpui::TestAppContext,
) {
    let ((shell, verbs, notified, _watch), cx) = shown_at_rest_under_the_slide(cx);
    verbs.send(cli::Action::Toggle).expect("the hide queues");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    let hide_epoch = cx.update(|_window, cx| {
        let Some(playing) = shell.read(cx).machine.slide else {
            panic!("the hide armed a slide");
        };
        playing.epoch
    });
    // The out-slide runs its course with no tick to park it.
    std::thread::sleep(std::time::Duration::from_millis(SLIDE_DURATION_MS + 20));
    notified.set(0);
    verbs
        .send(cli::Action::Toggle)
        .expect("the reversal queues");
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_window, cx| {
        let machine = &shell.read(cx).machine;
        assert!(
            matches!(machine.state, SurfaceState::Shown(_)),
            "the toggle reversed the hide"
        );
        let Some(playing) = machine.slide else {
            panic!("the reversal re-targeted a slide");
        };
        assert_eq!(
            playing.active.direction,
            slide::Direction::In,
            "the reversal's slide runs in"
        );
        assert!(
            playing.epoch > hide_epoch,
            "the reversal is a new slide instance"
        );
    });
    assert_eq!(
        notified.get(),
        1,
        "the tick that decided the reversal must ask for the frame that mounts its slide"
    );
    assert!(host_dormant(&shell, cx), "the ticks sent the host nothing");
}

#[gpui::test]
fn the_card_stacks_over_settings_and_closes_back_onto_it(cx: &mut gpui::TestAppContext) {
    // R5's stack: the card is the top popup — its scrim spans the
    // window whole over the showing Settings, and its close lands
    // the keyboard back on Settings as it was left.
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
    );
    settings.update(|_, cx| crate::tray::bind_about_keys(cx));
    settings.update(|_, cx| shell.update(cx, Shell::open_about));
    settings.run_until_parked();
    let (size, root) = (
        settings.update(|window, _| window.bounds().size),
        settings
            .debug_bounds("about-root")
            .expect("the card renders over Settings"),
    );
    assert_eq!(root.size, size, "the card's scrim spans the window whole");
    let at = settings
        .debug_bounds("about-close")
        .expect("the close renders")
        .center();
    settings.simulate_click(at, gpui::Modifiers::default());
    settings.run_until_parked();
    assert!(
        settings.debug_bounds("about-card").is_none(),
        "the card leaves"
    );
    // The repair's follow-up frame (the wizard pin's precedent).
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    settings.update(|window, cx| {
        assert!(
            shell.read(cx).settings_capture_focus.is_focused(window),
            "closing returns the keyboard to Settings"
        );
    });
}

/// The shell's own show path (the `show` verb's body), applied the
/// way the tick applies a pump's actions: a fixture that stands the
/// surface up without dispatching a verb, so the toggle debounce
/// such a verb arms is not what a later close has to get past.
fn show_and_apply(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    let actions = cx.update(|_window, cx| {
        let mut actions = Vec::new();
        shell.update(cx, |shell, cx| shell.show_intent(cx, &mut actions));
        actions
    });
    cx.update(|_, cx| {
        for action in actions {
            apply_action(cx, shell, action);
        }
    });
}

/// The config the window tests run under. Session persistence is
/// off so that no test of this family can write a session file: the
/// write path resolves the process-wide `XDG_STATE_HOME` at write
/// time, and a shell whose debounced write came due mid-test would
/// land in whatever directory that variable names then.
fn window_test_config() -> DropTermConfig {
    DropTermConfig {
        session_persistence_enabled: false,
        ..DropTermConfig::default()
    }
}

// --- window mode's close button (gnome-window Task 8) ---

/// Both window-mode verdicts, for the tests that can loop: the
/// pure ones, with no shell to stand up.
const WINDOW_MODES: [Verdict; 2] = [Verdict::PlainWindow, Verdict::X11Window];

/// The close contract under one window-mode verdict: the window
/// manager's close request is refused, so GPUI never destroys the
/// window on its own. The hook queues a hide, the tick dispatches
/// it down the one hide path, and the machine, the published phase
/// (`--is-visible` derives from it), and the executor's registry
/// all read hidden. The daemon outlives its window: the shell
/// shows again afterwards.
fn x_button_hides_the_window_and_the_app_keeps_running(
    cx: &mut gpui::TestAppContext,
    mode: Verdict,
) {
    let ((shell, _verbs, _tray, phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    // No startup verb. As the first pump's own toggle it would arm
    // the debounce the close's hide rides, and it could hide the
    // window by itself; the close request has to be the only input.
    // The retained output is the boot's seed in production: plain
    // mode has no measuring pass, so the show needs it here.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1280, 720));
        });
    });
    show_and_apply(&shell, cx);
    let SurfaceState::Shown(handle) = cx.update(|_window, cx| shell.read(cx).machine.state) else {
        panic!("the plain strategy shows a window");
    };
    let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(handle));
    assert_eq!(
        *phase.lock().expect("the phase lock"),
        SurfacePhase::Shown,
        "the phase publishes the show"
    );

    // The user's X button.
    let closed = gpui::VisualTestContext::from_window(window, cx).simulate_close();
    assert!(
        !closed,
        "the hook refuses the close: the hide path removes the window, never GPUI"
    );
    assert!(
        cx.update(|_window, cx| window.update(cx, |_, _, _| ()).is_ok()),
        "a refused close leaves the window standing"
    );

    pump_and_apply(&shell, cx);

    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hidden
        ),
        "the close's hide runs the machine to hidden"
    );
    assert_eq!(
        *phase.lock().expect("the phase lock"),
        SurfacePhase::Hidden,
        "the served phase flips, so --is-visible answers false"
    );
    assert!(
        cx.update(|_window, cx| window.update(cx, |_, _, _| ()).is_err()),
        "the remove arm destroyed the window"
    );
    assert!(
        !cx.update(|_window, cx| shell.read(cx).executor.is_live(handle)),
        "the executor retires the closed surface's handle"
    );

    // The daemon outlives its window: the next summon shows again.
    show_and_apply(&shell, cx);
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Shown(_)
        ),
        "the shell shows again after the close"
    );
}

#[gpui::test]
fn the_x_button_hides_the_plain_window_and_the_app_keeps_running(cx: &mut gpui::TestAppContext) {
    x_button_hides_the_window_and_the_app_keeps_running(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn the_x_button_hides_the_x11_window_and_the_app_keeps_running(cx: &mut gpui::TestAppContext) {
    x_button_hides_the_window_and_the_app_keeps_running(cx, Verdict::X11Window);
}

#[gpui::test]
fn a_layer_shell_window_carries_no_close_hook(cx: &mut gpui::TestAppContext) {
    // The hook is the plain strategy's alone. A layer surface is
    // never framed, so the open that registers the hook for a
    // plain-mode shell registers nothing here, and a close request
    // on the window queues no hide and moves no state.
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), Verdict::LayerShell);
    // No startup verb: the first pump's own toggle would move the
    // machine whatever the close request does.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.pending_startup = None);
    });
    let handle = dropterm::core::intent::SurfaceHandle::next();
    cx.update(|_, cx| {
        open_shaped_window(
            cx,
            &shell,
            handle,
            gpui::WindowOptions::default(),
            "close-hook probe",
        );
    });
    let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(handle));
    gpui::VisualTestContext::from_window(window, cx).simulate_close();
    assert!(
        cx.update(|_window, cx| shell.read(cx).queued_verbs.is_empty()),
        "a close request on a layer-shell shell's window queues no verb"
    );
    pump_and_apply(&shell, cx);
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hidden
        ),
        "nothing moved: the machine never left hidden"
    );
}

// --- window mode's size memory, the shell's half (gnome-window Task 4) ---

/// The remove arm reads the window's last live size before the
/// removal, and the next show opens at it. The read is also
/// where the config stays out: a border resize changes no
/// percent and no surface input.
fn border_resize_survives_a_hide_and_show(cx: &mut gpui::TestAppContext, mode: Verdict) {
    let ((shell, verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.machine.output_size = Some((1280, 720));
        });
    });
    show_and_apply(&shell, cx);
    let SurfaceState::Shown(first) = cx.update(|_window, cx| shell.read(cx).machine.state) else {
        panic!("the plain strategy shows a window");
    };
    let window = cx.update(|_window, cx| shell.read(cx).executor.window_of(first));
    // The user drags the window manager's border.
    gpui::VisualTestContext::from_window(window, cx)
        .simulate_resize(gpui::Size::new(px(900.), px(500.)));

    verbs.send(cli::Action::Hide).expect("the hide verb queues");
    pump_and_apply(&shell, cx);
    assert!(
        matches!(
            cx.update(|_window, cx| shell.read(cx).machine.state),
            SurfaceState::Hidden
        ),
        "the verb hides the window"
    );

    show_and_apply(&shell, cx);
    let SurfaceState::Shown(second) = cx.update(|_window, cx| shell.read(cx).machine.state) else {
        panic!("the plain strategy shows the window again");
    };
    let reopened = cx.update(|_window, cx| shell.read(cx).executor.window_of(second));
    assert_eq!(
        cx.update(|_window, cx| reopened.update(cx, |_, window, _| window.viewport_size()))
            .expect("the reopened window stands"),
        gpui::Size::new(px(900.), px(500.)),
        "the next show opens at the size the user left"
    );
    let (height_percent, width_percent, geometry) = cx.update(|_window, cx| {
        let shell = shell.read(cx);
        (
            shell.config.height_percent,
            shell.config.width_percent,
            shell.inputs.geometry,
        )
    });
    assert_eq!(
        (height_percent, width_percent),
        (
            dropterm::core::config::DEFAULT_HEIGHT_PERCENT,
            dropterm::core::config::DEFAULT_WIDTH_PERCENT,
        ),
        "a border resize writes nothing to the config"
    );
    assert_eq!(
        geometry,
        dropterm::core::geometry::Geometry::from_config(&DropTermConfig::default()),
        "and nothing to the surface inputs"
    );
}

#[gpui::test]
fn a_border_resize_survives_a_hide_and_show_and_never_reaches_the_config(
    cx: &mut gpui::TestAppContext,
) {
    border_resize_survives_a_hide_and_show(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn a_border_resize_survives_a_hide_and_show_in_the_x11_window(cx: &mut gpui::TestAppContext) {
    border_resize_survives_a_hide_and_show(cx, Verdict::X11Window);
}

#[test]
fn the_plain_inputs_patch_kills_the_slide_and_keeps_the_focus_loss_setting() {
    // `hide_on_focus_loss` applies in window mode as on the
    // drawer: the one patch plain mode makes to the surface inputs
    // kills the slide and nothing else, on either backend.
    for mode in WINDOW_MODES {
        for hide_on_focus_loss in [true, false] {
            let mut inputs = SurfaceInputs::from_config(&DropTermConfig::default());
            inputs.hide_on_focus_loss = hide_on_focus_loss;
            inputs.slide_animation_enabled = true;
            let patched = Shell::plain_mode_inputs(mode, inputs);
            assert!(
                !patched.slide_animation_enabled,
                "{mode:?}: a toplevel cannot slide itself anywhere"
            );
            assert_eq!(patched.hide_on_focus_loss, hide_on_focus_loss);
        }
    }
}

// --- window mode's slide, boot seed, and show (x11-window Task 3) ---
//
// One scaffold per test: each helper below stands one shell up,
// so a test that needs both verdicts is a pair of thin twins.

/// The section's test config with the slide armed explicitly: the
/// slide ships off by default (main's `033d0d2`), and these tests
/// ask what the constructor's patch and an echo do to an armed
/// toggle, so the arming is spelled out rather than inherited.
fn sliding_test_config() -> DropTermConfig {
    DropTermConfig {
        slide_animation_enabled: true,
        ..window_test_config()
    }
}

/// Whether a shell built under `mode` starts with the slide
/// armed. The test config arms it, so the answer is what the
/// constructor's patch decided.
fn fresh_shell_slides(cx: &mut gpui::TestAppContext, mode: Verdict) -> bool {
    assert!(
        SurfaceInputs::from_config(&sliding_test_config()).slide_animation_enabled,
        "the test config arms the slide, so a disarmed shell is the patch's doing"
    );
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, sliding_test_config(), mode);
    cx.update(|_window, cx| shell.read(cx).inputs.slide_animation_enabled)
}

#[gpui::test]
fn a_plain_window_shell_is_built_with_the_slide_off(cx: &mut gpui::TestAppContext) {
    // A toplevel cannot slide itself off-screen: an armed slide
    // would animate content inside a static rectangle.
    assert!(
        !fresh_shell_slides(cx, Verdict::PlainWindow),
        "the constructor disarms the slide"
    );
}

#[gpui::test]
fn an_x11_window_shell_is_built_with_the_slide_off(cx: &mut gpui::TestAppContext) {
    assert!(
        !fresh_shell_slides(cx, Verdict::X11Window),
        "the constructor disarms the slide"
    );
}

/// Whether a shell under `mode` still has the slide after one
/// config echo from a config that arms it. The echo recomputes
/// the surface inputs, so the constructor's patch has to hold a
/// second time there.
fn slide_after_a_config_echo(cx: &mut gpui::TestAppContext, mode: Verdict) -> bool {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, sliding_test_config(), mode);
    let store = ScratchDir::new("slide-config-echo");
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &sliding_test_config(),
    )
    .expect("the fixture writes the armed section");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
            shell.inputs.slide_animation_enabled
        })
    })
}

#[gpui::test]
fn a_config_echo_leaves_the_plain_windows_slide_off(cx: &mut gpui::TestAppContext) {
    assert!(!slide_after_a_config_echo(cx, Verdict::PlainWindow));
}

#[gpui::test]
fn a_config_echo_leaves_the_x11_windows_slide_off(cx: &mut gpui::TestAppContext) {
    assert!(!slide_after_a_config_echo(cx, Verdict::X11Window));
}

#[gpui::test]
fn a_config_echo_leaves_the_layer_shells_slide_armed(cx: &mut gpui::TestAppContext) {
    // The control for the two tests above: the echo does hand the
    // armed slide to a surface that can slide, so their `false`
    // is the window-mode patch and not an echo that did nothing.
    assert!(slide_after_a_config_echo(cx, Verdict::LayerShell));
}

// --- the served placement (gnome-extension Task 3) ---

/// What the served-state mirror's placement cell holds after each
/// of the shell's two publish points: the hand-over of the cell,
/// and a config echo that moves the placement.
#[gpui::test]
fn a_shell_publishes_its_placement_at_the_hand_over_and_at_every_config_echo(
    cx: &mut gpui::TestAppContext,
) {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, sliding_test_config(), Verdict::PlainWindow);
    let served = Arc::new(Mutex::new(Placement {
        edge: Edge::Bottom,
        h_align: dropterm::core::config::HAlign::Right,
        slide_animation: false,
    }));
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.serve_placement(&served));
    });

    // The hand-over publishes the placement the shell booted with,
    // over whatever the cell held before — the slide pinned off by
    // the window-mode shell (owner ruling, 2026-11-29), the
    // configuration opting in explicitly (the slide ships off by
    // default, `033d0d2`).
    assert_eq!(
        *served.lock().expect("served placement lock"),
        Placement {
            slide_animation: false,
            ..Placement::default()
        }
    );

    let moved = DropTermConfig {
        edge: Edge::Bottom,
        h_align: dropterm::core::config::HAlign::Left,
        slide_animation_enabled: false,
        ..window_test_config()
    };
    let store = ScratchDir::new("placement-config-echo");
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &moved,
    )
    .expect("the fixture writes the moved section");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    // The echo publishes the config it just applied.
    assert_eq!(
        *served.lock().expect("served placement lock"),
        Placement::from_config(&moved)
    );
}

/// The served pin is the window mode's, not the property's: a
/// layer-shell shell serves the configuration's toggle as it
/// stands, and both window verdicts serve `false` even when the
/// configuration asks for the slide (owner ruling, 2026-11-29).
/// The configuration opts in explicitly — the slide ships off by
/// default (`033d0d2`), and the point is the config's choice
/// served through.
#[gpui::test]
fn a_window_mode_shell_serves_the_slide_off_and_a_layer_shell_shell_serves_the_config(
    cx: &mut gpui::TestAppContext,
) {
    let config = DropTermConfig {
        slide_animation_enabled: true,
        ..window_test_config()
    };
    for (mode, expected) in [
        (Verdict::LayerShell, true),
        (Verdict::PlainWindow, false),
        (Verdict::X11Window, false),
    ] {
        let ((shell, _verbs, _tray, _phase), cx) =
            shell_with_verb_wire_in_mode(cx, config.clone(), mode);
        let served = Arc::new(Mutex::new(Placement::default()));
        cx.update(|_window, cx| {
            shell.update(cx, |shell, _| shell.serve_placement(&served));
        });
        assert_eq!(
            served
                .lock()
                .expect("served placement lock")
                .slide_animation,
            expected,
            "{mode:?}: the served slide toggle"
        );
    }
}

/// What [`boot_seed`] observed on one shell.
#[derive(Debug, PartialEq, Eq)]
struct BootSeed {
    /// The seed's own result.
    seeded: Result<(), NoDisplay>,
    /// The output the machine retains afterwards.
    retained: Option<(u32, u32)>,
    /// The display the seed could read.
    display: Option<(u32, u32)>,
}

/// The boot's retained-output seed, run on a fresh `mode` shell.
fn boot_seed(cx: &mut gpui::TestAppContext, mode: Verdict) -> BootSeed {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    cx.update(|_window, cx| {
        let display = primary_output(cx);
        let seeded = seed_window_mode_output(cx, &shell, mode);
        let retained = shell.read(cx).machine.output_size;
        BootSeed {
            seeded,
            retained,
            display,
        }
    })
}

fn window_mode_boot_seeds_the_retained_output(cx: &mut gpui::TestAppContext, mode: Verdict) {
    // Window mode has no measuring pass. The boot seeds the
    // machine's retained output from display metadata, and every
    // show after that is the direct open. Without the seed a show
    // asks the executor for a `Measure`, which the plain
    // translation answers with nothing, so no window would open.
    let BootSeed {
        seeded,
        retained,
        display,
    } = boot_seed(cx, mode);
    let display = display.expect("the test session advertises a display");
    assert_eq!(seeded, Ok(()), "{mode:?}: the boot goes on");
    assert_eq!(
        retained,
        Some(display),
        "{mode:?}: the machine retains the display's size"
    );
}

#[gpui::test]
fn a_plain_window_boot_seeds_the_retained_output_from_the_display(cx: &mut gpui::TestAppContext) {
    window_mode_boot_seeds_the_retained_output(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn an_x11_window_boot_seeds_the_retained_output_from_the_display(cx: &mut gpui::TestAppContext) {
    window_mode_boot_seeds_the_retained_output(cx, Verdict::X11Window);
}

#[gpui::test]
fn a_layer_shell_boot_retains_no_output(cx: &mut gpui::TestAppContext) {
    // The layer path never reads display metadata: its measuring
    // pass is the fractional-safe read. The seed leaves it alone
    // and the boot goes on.
    let BootSeed {
        seeded,
        retained,
        display: _,
    } = boot_seed(cx, Verdict::LayerShell);
    assert_eq!(seeded, Ok(()));
    assert_eq!(retained, None);
}

/// A dispatched `show` under one window-mode verdict, from the
/// boot's own seed: the verb alone takes the machine to a shown
/// window. One pump is the whole show: a measuring pass would
/// leave the machine in its `Measuring` state with no window.
fn dispatched_show_opens_a_window_without_a_measuring_pass(
    cx: &mut gpui::TestAppContext,
    mode: Verdict,
) {
    let ((shell, verbs, _tray, phase), cx) =
        shell_with_verb_wire_in_mode(cx, window_test_config(), mode);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| shell.pending_startup = None);
        seed_window_mode_output(cx, &shell, mode).expect("the test session advertises a display");
    });
    verbs.send(cli::Action::Show).expect("the show verb queues");
    pump_and_apply(&shell, cx);

    let state = cx.update(|_window, cx| shell.read(cx).machine.state);
    let SurfaceState::Shown(handle) = state else {
        panic!("{mode:?}: a dispatched show opens the window outright, got {state:?}");
    };
    assert!(
        cx.update(|_window, cx| shell.read(cx).executor.is_live(handle)),
        "{mode:?}: the show's open landed in the executor's registry"
    );
    assert_eq!(
        *phase.lock().expect("the phase lock"),
        SurfacePhase::Shown,
        "{mode:?}: --is-visible derives shown"
    );
}

#[gpui::test]
fn a_dispatched_show_opens_a_plain_window_without_a_measuring_pass(cx: &mut gpui::TestAppContext) {
    dispatched_show_opens_a_window_without_a_measuring_pass(cx, Verdict::PlainWindow);
}

#[gpui::test]
fn a_dispatched_show_opens_an_x11_window_without_a_measuring_pass(cx: &mut gpui::TestAppContext) {
    dispatched_show_opens_a_window_without_a_measuring_pass(cx, Verdict::X11Window);
}

/// The live reload's law (`docs/docs/configuration.md`, "How edits
/// apply"): a section file that does not parse right now changes
/// nothing while the app runs. The last good values stay in
/// effect, the file stays where the editor left it, and nothing
/// is moved aside: the startup read's quarantine is the startup
/// read's alone.
#[gpui::test]
fn a_live_reload_keeps_the_last_good_config_over_a_file_that_does_not_parse(
    cx: &mut gpui::TestAppContext,
) {
    let config = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
    let store = ScratchDir::new("live-reload-broken");
    let section = store.0.join("config.ron");
    std::fs::write(&section, "((").expect("the fixture writes the broken file");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(rail_stands, "the last good values stay in effect");
    let on_disk = std::fs::read_to_string(&section).expect("the file is still there");
    assert_eq!(on_disk, "((", "the file stays where the editor left it");
    assert!(
        !store.0.join("config.ron.bak").exists(),
        "nothing is moved aside while the app runs"
    );
}

/// The same law for a deleted file: nothing changes until the
/// next start, and the reload writes nothing back.
#[gpui::test]
fn a_live_reload_keeps_the_last_good_config_over_a_deleted_file(cx: &mut gpui::TestAppContext) {
    let config = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
    let store = ScratchDir::new("live-reload-deleted");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(rail_stands, "the last good values stay in effect");
    assert!(
        !store.0.join("config.ron").exists(),
        "the reload writes nothing back"
    );
}

/// The other half of the law: the hold ends the moment the file
/// parses again, and the corrected values apply.
#[gpui::test]
fn a_live_reload_applies_the_file_once_it_parses_again(cx: &mut gpui::TestAppContext) {
    let config = DropTermConfig {
        panel_rail_enabled: true,
        ..DropTermConfig::default()
    };
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, config);
    let store = ScratchDir::new("live-reload-corrected");
    let section = store.0.join("config.ron");
    std::fs::write(&section, "((").expect("the fixture writes the broken file");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });
    let held = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(held, "held while the file does not parse");

    dropterm::core::config::store::save_atomic(&section, &DropTermConfig::default())
        .expect("the editor saves a file that parses");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let rail_stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(!rail_stands, "the corrected file's values apply");
}

// --- a rail write lands at once (rail-settings RT2) ---

/// A rail write lands on the running config at once (rail-settings
/// RT2): with no tick pumped and no echo drained, the config the
/// shell reads already carries the write, and the file holds the
/// same value.
#[gpui::test]
fn a_rail_write_lands_on_the_running_config_before_any_echo(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-at-once");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &store.0,
            );
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(
        stands,
        "the running config carries the write with no tick pumped"
    );
    assert!(
        DropTermConfig::load_from(&store.0).panel_rail_enabled,
        "the file holds the same value"
    );
}

/// A landed echo changes nothing (rail-settings RT2): the reload
/// over the same store reads the value the write already landed.
#[gpui::test]
fn a_landed_echo_leaves_a_rail_write_as_it_is(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-landed-echo");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &store.0,
            );
        });
    });
    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(stands, "the write landed first");

    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(stands, "a landed echo changes nothing");
}

/// The hazard the at-once step exists for (rail-settings RT2). The
/// echo's quiet window drops the signal of a write that lands
/// inside it, so without the at-once step the running config would
/// stay behind the file until a later echo landed. With the window
/// standing and the signal pending, the drain returns before any
/// reload, and the running config still carries the write.
#[gpui::test]
fn a_rail_write_reaches_the_running_config_inside_the_echo_s_quiet_window(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-quiet-window");
    // The echo's signal, pending. The scaffold drops its sender,
    // so the pin hands the shell a channel of its own.
    let (config_tx, config_rx) = std::sync::mpsc::channel::<()>();
    config_tx.send(()).expect("the signal queues");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.config_changes = config_rx;
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &store.0,
            );
            shell.config_quiet_until = Some(Instant::now() + Duration::from_hours(1));
            // A reload bumps the window's epoch; the drain must not.
            let epoch = shell.settings.config_epoch;
            shell.drain_config_changes(&mut Vec::new());
            assert_eq!(
                shell.settings.config_epoch, epoch,
                "the quiet window returns before any reload"
            );
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(
        stands,
        "the running config carries the write, though its echo was dropped"
    );
}

/// A failed persist applies nothing (rail-settings RT2): the
/// running config takes a rail write only after the file took it,
/// so a store that cannot hold the file leaves the config as it
/// was.
#[gpui::test]
fn a_rail_write_that_fails_to_persist_applies_nothing(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    let store = ScratchDir::new("rail-write-failed");
    // A store dir that cannot hold a file: a regular file stands
    // where the directory would be.
    let blocked = store.0.join("blocked");
    std::fs::write(&blocked, b"").expect("the blocker file");
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.write_settings_in(
                &dropterm::core::settings::PlannedWrite::PanelRailEnabled(true),
                &blocked,
            );
        });
    });

    let stands = cx.update(|_window, cx| shell.read(cx).config.panel_rail_enabled);
    assert!(
        !stands,
        "a write the file did not take never reaches the running config"
    );
}

/// The order the two pins above stand on, against the source: the
/// write path persists through the store first, and lands a rail
/// write on the running config only after that.
#[test]
fn a_rail_write_persists_before_it_lands_on_the_running_config() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("fn write_settings_in(")
        .expect("the write path beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the write path's closing brace");
    let body = &source[start..end];
    let persisted = body
        .find(".persist(")
        .expect("the write path persists through the store");
    let applied = body
        .find(".apply_live(")
        .expect("a rail write lands on the running config");
    assert!(
        persisted < applied,
        "the file takes the write before the running config does:\n{body}"
    );
    assert_eq!(
        body.matches(".apply_live(").count(),
        1,
        "one landing step, in the one write path:\n{body}"
    );
}

/// The two press methods, against the source the way the accept
/// gesture's pin is (rail-settings RT4): each plans against the
/// live rows before anything else, and writes through
/// `Shell::write_settings` and nothing else. No pin clicks a row,
/// because a click writes through the real store.
#[test]
fn the_rail_presses_plan_against_the_live_rows_and_write_through_write_settings_alone() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    for method in ["fn rail_section_toggle(", "fn rail_section_move("] {
        let start = source
            .find(method)
            .unwrap_or_else(|| panic!("{method} is gone from the shell"));
        let end = start
            + source[start..]
                .find("\n    }\n")
                .unwrap_or_else(|| panic!("{method} has no closing brace"));
        let body = &source[start..end];
        let planned_at = body
            .find("self.rail_setting_rows(seat)")
            .unwrap_or_else(|| panic!("{method} does not plan against the live rows:\n{body}"));
        let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
            panic!("{method} does not write through the one settings write path:\n{body}")
        });
        assert!(
            planned_at < first_write,
            "{method}: the plan against the live rows comes before any write:\n{body}"
        );
        assert_eq!(
            body.matches("self.write_settings(").count(),
            1,
            "{method}: one write, and no second:\n{body}"
        );
        for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
            assert!(
                !body.contains(other),
                "{method} must write through `Shell::write_settings` alone; found {other}:\n{body}"
            );
        }
    }
}

/// A rail's list press writes the rail it planned for (left-rail
/// spec), against the source: both presses hand the seat to one
/// write builder, and name neither list's variant themselves, so a
/// left press can never write the right list, nor the reverse.
#[test]
fn the_rail_presses_write_the_rail_they_plan_for() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    for method in ["fn rail_section_toggle(", "fn rail_section_move("] {
        let start = source
            .find(method)
            .unwrap_or_else(|| panic!("{method} is gone from the shell"));
        let end = start
            + source[start..]
                .find("\n    }\n")
                .unwrap_or_else(|| panic!("{method} has no closing brace"));
        let body = &source[start..end];
        assert!(
            body.contains("rail_sections_write(seat, "),
            "{method} does not write through the seat's own builder:\n{body}"
        );
        for named in [
            "PlannedWrite::PanelRailSections",
            "PlannedWrite::LeftRailSections",
        ] {
            assert!(
                !body.contains(named),
                "{method} names a rail's list variant itself, bypassing the seat: {named}"
            );
        }
    }
}

/// The write builder answers each rail its own key (left-rail
/// spec): the left seat's write is `LeftRailSections`, the right
/// seat's `PanelRailSections`.
#[test]
fn a_rail_list_press_writes_its_own_rail_s_key() {
    let list = vec!["notes".to_owned()];
    assert_eq!(
        Shell::rail_sections_write(PanelSeat::LeftRail, list.clone()),
        dropterm::core::settings::PlannedWrite::LeftRailSections(list.clone())
    );
    assert_eq!(
        Shell::rail_sections_write(PanelSeat::RightRail, list.clone()),
        dropterm::core::settings::PlannedWrite::PanelRailSections(list)
    );
}

/// The side panel's toggle verb (rail-settings RT5), against the
/// source: the verb handoff routes the action to one funnel, and the
/// funnel reads the live gate before it writes through
/// `Shell::write_settings` and nothing else. No pin picks the row or
/// presses the chord, because both write through the real store.
#[test]
fn the_side_panel_toggle_verb_reads_the_live_gate_and_writes_through_write_settings_alone() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("pub(crate) fn shell_verb(")
        .expect("the verb handoff beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the handoff's closing brace");
    let handoff = &source[start..end];
    assert!(
        handoff.contains("TermAction::TogglePanelRail =>")
            && handoff.contains("self.toggle_panel_rail(cx)"),
        "the handoff routes the side panel's toggle to its funnel:\n{handoff}"
    );

    let start = source
        .find("fn toggle_panel_rail(")
        .expect("the funnel beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the funnel's closing brace");
    let body = &source[start..end];
    let gate_at = body
        .find("self.config.panel_rail_enabled")
        .unwrap_or_else(|| panic!("the funnel does not read the live gate:\n{body}"));
    let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
        panic!("the funnel does not write through the one settings write path:\n{body}")
    });
    assert!(
        gate_at < first_write,
        "the live gate is read before the write:\n{body}"
    );
    assert_eq!(
        body.matches("self.write_settings(").count(),
        1,
        "one write, and no second:\n{body}"
    );
    for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
        assert!(
            !body.contains(other),
            "the funnel must write through `Shell::write_settings` alone; found {other}:\n{body}"
        );
    }
}

/// The left side panel's toggle verb (left-rail spec), against the
/// source: the verb handoff routes the action to its funnel, which
/// the funnel's own pin ties to the live gate and the one write
/// path. `shell_verb`'s catch-all swallows an action without an
/// arm, so the arm is pinned. No pin presses the chord or picks
/// the row, because both write through the real store.
#[test]
fn the_left_side_panel_toggle_verb_routes_to_its_funnel() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("pub(crate) fn shell_verb(")
        .expect("the verb handoff beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the handoff's closing brace");
    let handoff = &source[start..end];
    assert!(
        handoff.contains("TermAction::ToggleLeftRail =>")
            && handoff.contains("self.toggle_left_rail_setting(cx)"),
        "the handoff routes the left side panel's toggle to its funnel:\n{handoff}"
    );
}

#[test]
fn exit_after_parses_positive_milliseconds_only() {
    use std::time::Duration;
    assert_eq!(
        exit_after_from_env(Some("4000")),
        Some(Duration::from_secs(4))
    );
    assert_eq!(
        exit_after_from_env(Some("  4000\t")),
        Some(Duration::from_secs(4))
    );
    // Unset, empty, non-numeric, and non-positive all mean "run
    // like a real app" — zero especially, so a stray `=0` can't
    // quit at boot.
    assert_eq!(exit_after_from_env(None), None);
    assert_eq!(exit_after_from_env(Some("")), None);
    assert_eq!(exit_after_from_env(Some("soon")), None);
    assert_eq!(exit_after_from_env(Some("0")), None);
    assert_eq!(exit_after_from_env(Some("-5")), None);
}

#[test]
fn the_machine_states_map_onto_the_served_phases() {
    use dropterm::core::intent::SurfaceHandle;
    assert_eq!(phase_of(&SurfaceState::Hidden), SurfacePhase::Hidden);
    assert_eq!(
        phase_of(&SurfaceState::Measuring(SurfaceHandle::next())),
        SurfacePhase::Measuring
    );
    assert_eq!(
        phase_of(&SurfaceState::Shown(SurfaceHandle::next())),
        SurfacePhase::Shown
    );
    assert_eq!(
        phase_of(&SurfaceState::Hiding(SurfaceHandle::next())),
        SurfacePhase::Hiding
    );
}

#[test]
fn drag_walk_positions_parse_strictly() {
    // The walk's affordance: a comma-separated list of absolute
    // window-y pointer positions. Every entry must parse — a
    // malformed list boots no drag walk at all (visibly wrong in
    // a walk log, never silently half-armed).
    assert_eq!(drag_walk_positions(None), None);
    assert_eq!(drag_walk_positions(Some("")), None);
    assert_eq!(drag_walk_positions(Some("   ")), None);
    assert_eq!(drag_walk_positions(Some("216")), Some(vec![216.]));
    assert_eq!(
        drag_walk_positions(Some("216, 240,270 , 305")),
        Some(vec![216., 240., 270., 305.])
    );
    assert_eq!(drag_walk_positions(Some("216,soon,270")), None);
}

#[test]
fn tab_walk_count_defaults_to_one_and_clamps() {
    // The real app's drawer boots one tab; the walk arm adds rows
    // only when it parses, and a runaway count clamps.
    assert_eq!(tab_walk_count(None), 1);
    assert_eq!(tab_walk_count(Some("")), 1);
    assert_eq!(tab_walk_count(Some("soon")), 1);
    assert_eq!(tab_walk_count(Some("0")), 1);
    assert_eq!(tab_walk_count(Some("-3")), 1);
    assert_eq!(tab_walk_count(Some(" 4 ")), 4);
    assert_eq!(tab_walk_count(Some("99")), 16);
}

#[test]
fn theme_identity_tracks_the_scheme_and_mode_not_geometry() {
    use dropterm::core::config::ThemePreference;

    // The reads run under the seam: parallel seam tests force the
    // shared cell for their own bodies, and an unseamed read here
    // would see whichever mode a neighbor holds (the identity
    // comparisons below need every read to agree).
    dropterm::core::system_mode::with_system_mode(true, || {
        let base = DropTermConfig::default();
        let base_id = theme_identity(&resolve_theme(&base, &[]));
        assert_eq!(theme_identity(&resolve_theme(&base, &[])), base_id);

        // A geometry-only edit never re-themes.
        let geometry_only = DropTermConfig {
            height_percent: 70,
            ..DropTermConfig::default()
        };
        assert_eq!(theme_identity(&resolve_theme(&geometry_only, &[])), base_id);

        // A scheme-name edit does.
        let scheme = DropTermConfig {
            color_scheme_dark: "Dracula".to_string(),
            ..DropTermConfig::default()
        };
        assert_ne!(theme_identity(&resolve_theme(&scheme, &[])), base_id);

        // A preference flip changes the mode (System follows the
        // OS mode cell; Light resolves light).
        let pref = DropTermConfig {
            theme_preference: ThemePreference::Light,
            ..DropTermConfig::default()
        };
        assert_ne!(theme_identity(&resolve_theme(&pref, &[])), base_id);
    });
}

#[test]
fn resolve_theme_follows_the_system_mode_cell() {
    // theme-defaults td-2: `System` reads the real OS mode — the
    // cell the portal watch feeds — through the same
    // `effective_is_dark` seam, so a light OS resolves the GitHub
    // Light default and a dark OS the dark one. No literal dark
    // survives at the site.
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
    let config = DropTermConfig::default();
    let light =
        dropterm::core::system_mode::with_system_mode(false, || resolve_theme(&config, &[]));
    assert!(!light.dark);
    assert_eq!(light.name, "GitHub Light");
    assert_eq!(
        light.colors[NamedColor::Background],
        Some(Rgb {
            r: 0xFF,
            g: 0xFF,
            b: 0xFF
        })
    );
    let dark = dropterm::core::system_mode::with_system_mode(true, || resolve_theme(&config, &[]));
    assert!(dark.dark);
    assert_eq!(dark.name, "GitHub Dark");
    assert_eq!(
        dark.colors[NamedColor::Background],
        Some(Rgb {
            r: 0x0D,
            g: 0x11,
            b: 0x17
        })
    );
}

#[test]
fn a_system_mode_flip_changes_the_identity_a_geometry_edit_does_not() {
    // The revision-bump funnel's decision (the pump stages a
    // re-theme through the identity gate): the *same* config
    // resolves a different identity under each OS mode, while a
    // geometry-only edit under one mode still resolves the same
    // identity — the echo-absorbing gate the flip rides.
    let config = DropTermConfig::default();
    let dark_id = dropterm::core::system_mode::with_system_mode(true, || {
        theme_identity(&resolve_theme(&config, &[]))
    });
    let light_id = dropterm::core::system_mode::with_system_mode(false, || {
        theme_identity(&resolve_theme(&config, &[]))
    });
    assert_ne!(dark_id, light_id);
    let geometry_only = DropTermConfig {
        height_percent: 70,
        ..DropTermConfig::default()
    };
    let geometry_id = dropterm::core::system_mode::with_system_mode(true, || {
        theme_identity(&resolve_theme(&geometry_only, &[]))
    });
    assert_eq!(geometry_id, dark_id);
}

#[test]
fn resolved_theme_colors_agree_with_the_panes_boot_colors() {
    use alacritty_terminal::vte::ansi::NamedColor;

    // One resolution chain: the theme the Kit applies and the
    // colors the pane paints must come from the same glue
    // decisions, or the chrome and the terminal drift apart on a
    // live edit.
    let config = DropTermConfig::default();
    // Both resolutions under one seam hold: parallel seam tests
    // force the shared cell, and two unseamed reads could land on
    // different modes and disagree for no chain reason.
    let (resolved, boot) = dropterm::core::system_mode::with_system_mode(true, || {
        (
            resolve_theme(&config, &[]).colors,
            view::boot_colors(&config, &[]),
        )
    });
    for nc in [
        NamedColor::Background,
        NamedColor::Foreground,
        NamedColor::BrightBlack,
        NamedColor::Blue,
        NamedColor::BrightBlue,
        NamedColor::Red,
        NamedColor::Green,
        NamedColor::Yellow,
        NamedColor::Cyan,
    ] {
        assert_eq!(resolved[nc], boot[nc], "{nc:?} must agree — one chain");
    }
}

#[test]
fn theme_identity_carries_the_resolved_colors() {
    // The theme-files seam's live path: a user scheme file edited
    // in place — or deleted, falling back to the GitHub pair —
    // keeps its stored name and mode. The identity must carry the
    // resolved colors or the stage/apply machine would swallow
    // the change (name-and-mode equality, no re-theme).
    //
    // The fixture rides the loader's own public path (the twin's
    // palette type stays crate-private to the lib): one `Evening`
    // file written into a scratch dir, `load_dir` read back.
    fn evening_scheme(background: &str) -> dropterm::core::theme_files::UserScheme {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "dropterm-f2-identity-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        std::fs::write(
            dir.join("Evening.ron"),
            format!("(foreground: \"#e6edf3\", background: \"{background}\")"),
        )
        .expect("write fixture scheme");
        let schemes = dropterm::core::theme_files::load_dir(&dir);
        std::fs::remove_dir_all(&dir).ok();
        schemes
            .into_iter()
            .next()
            .expect("the fixture scheme loads")
    }
    let config = DropTermConfig {
        color_scheme_dark: "Evening".to_string(),
        ..DropTermConfig::default()
    };
    let worn = theme_identity(&resolve_theme(&config, &[evening_scheme("#1a1b26")]));
    let edited = theme_identity(&resolve_theme(&config, &[evening_scheme("#2a2b3c")]));
    let deleted = theme_identity(&resolve_theme(&config, &[]));
    assert_ne!(worn, edited, "an in-place scheme edit must re-theme");
    assert_ne!(worn, deleted, "a deleted scheme's fallback must re-theme");
}

/// One pump whose returned window actions apply at the tick's
/// App-level point — the test-side twin of the production tick's
/// apply loop, so intent execution sees the live-surface
/// registry it guards.
fn pump_and_apply(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    let actions = pumped.actions;
    cx.update(|_, cx| {
        for action in actions {
            apply_action(cx, shell, action);
        }
    });
}

/// The chord's door opens Settings and the surface never moves
/// (settings-popup spec, R1, R4), in both `hide_on_focus_loss`
/// modes: the verb lands in the open, no hide rides the wire, the
/// measuring surface stands, and the close sends no show. The
/// window-era test this replaces queued a hide at the open and a
/// return at the close; neither exists for a popup.
#[gpui::test]
fn the_chord_opens_settings_and_the_surface_never_moves(cx: &mut gpui::TestAppContext) {
    let (shell, _verbs, _tray, cx) = shell_with_verb_wire(cx, DropTermConfig::default());
    // The startup show: a real measuring window, adopted into the
    // executor's registry.
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the scaffold's surface stands measuring before the verb"
        );
    });
    for hide_on_focus_loss in [true, false] {
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.config.hide_on_focus_loss = hide_on_focus_loss;
                shell.settings.open = false;
                cx.notify();
            });
        });
        // The verb rides the deferral, exactly the production
        // chord's path.
        cx.update(|window, cx| {
            let shell = shell.clone();
            shell.update(cx, |shell, cx| {
                shell.shell_verb(
                    &crate::terminal::input::TermAction::Settings,
                    TabId(0),
                    window,
                    cx,
                );
            });
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings.open, "the verb opened settings");
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Appearance,
                "the verb opens at the default page"
            );
            assert!(
                read.pane_signals.try_recv().is_err(),
                "no hide rode the wire"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the surface still stands"
            );
        });
        cx.update(|_, cx| shell.update(cx, Shell::close_settings));
        cx.update(|_window, cx| shell.update(cx, Shell::pump));
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(!read.settings.open, "the close reset the open flag");
            assert!(
                read.pane_signals.try_recv().is_err(),
                "no show rode the wire"
            );
            assert!(
                matches!(read.machine.state, SurfaceState::Measuring(_)),
                "the surface never moved"
            );
        });
    }
}

/// Host `shell` in a test window under the Kit Root, the app's own
/// hosting, with Settings open on `page` (settings-popup spec,
/// PSP11): the rig every settings, search, nav, and escape test
/// reads through. At the old window's size, so the layouts the
/// tests knew stand.
fn settings_rig_over(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> gpui::VisualTestContext {
    settings_rig_sized(shell, cx, page, 960., 720.)
}

/// [`settings_rig_over`] in a window of the given size, for the
/// layout pins: the width picks the page list's shape, and the
/// height decides whether the content scrolls.
fn settings_rig_sized(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
    width: f32,
    height: f32,
) -> gpui::VisualTestContext {
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(width), gpui::px(height)),
                })),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| KitRoot::new(shell.clone(), window, cx).bg(gpui::transparent_black()))
            },
        )
        .expect("the window opens")
    });
    let mut settings = gpui::VisualTestContext::from_window(window.into(), cx);
    settings.update(|_, cx| Shell::open_settings(shell, page, cx));
    settings.run_until_parked();
    settings
}

/// A live pane under the signal-wire shell's one tab, through
/// [`boot_a_live_pane`]: the seat's keyboard rig, with the pane's
/// engine returned too, for reading what reached it.
fn settings_rig_with_a_pane(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> (
    Entity<Shell>,
    gpui::Entity<view::TerminalPane>,
    std::sync::Arc<Mutex<dropterm::core::terminal::Terminal>>,
    gpui::VisualTestContext,
) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (live_pane, terminal) = boot_a_live_pane(&shell, cx);
    let settings = settings_rig_over(&shell, cx, page);
    (shell, live_pane, terminal, settings)
}

/// One painted frame, as a repaint after a focus change would be.
fn paint_settings(settings: &mut gpui::VisualTestContext) {
    settings.run_until_parked();
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// A departed-handle repair slot under test: its name, and how a
/// test arms it.
type RepairSlot = (&'static str, fn(&mut Shell, gpui::FocusHandle));

/// One frame and no more: a single draw, with the draws a parked
/// loop would add left out. What the render leaves behind is what
/// that frame shows, and a later render cannot repair it first.
fn draw_one_frame(settings: &mut gpui::VisualTestContext) {
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// Whether `handle` holds the keyboard in the popup's window.
fn holds_the_keyboard(settings: &mut gpui::VisualTestContext, handle: &gpui::FocusHandle) -> bool {
    settings.update(|window, _| handle.is_focused(window))
}

/// Paint frames until the pane's rows carry `text`, a few seconds
/// at most; a timeout names the rows, so a keystroke that never
/// landed cannot pass for one that did.
fn pane_shows(
    settings: &mut gpui::VisualTestContext,
    terminal: &Mutex<dropterm::core::terminal::Terminal>,
    text: &str,
) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        paint_settings(settings);
        if terminal
            .lock()
            .expect("engine lock")
            .visible_rows()
            .iter()
            .any(|row| row.contains(text))
        {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Open takes the keyboard (settings-popup spec, keyboard rule 1):
/// with a live pane under the popup, the popup's handle is the
/// one focused once the first frame has painted.
#[gpui::test]
fn the_popup_takes_the_keyboard_on_its_first_paint(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "the popup's handle holds the keyboard"
    );
    assert!(
        !holds_the_keyboard(&mut settings, &pane_focus),
        "and the pane's does not"
    );
}

/// A showing popup keeps the keyboard (keyboard rule 2): a pane
/// focused by hand loses it on the next render, and the popup's
/// own inputs are left alone.
#[gpui::test]
fn the_popup_takes_the_keyboard_back_from_a_pane_every_render(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|window, cx| {
        pane_focus.focus(window, cx);
        assert!(
            pane_focus.is_focused(window),
            "arranged: the pane holds the keyboard by hand"
        );
    });
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "the next render gives the popup the keyboard back"
    );
    // The claim's other half: the popup's own inputs are no pane's
    // handle, so the search box, focused by hand, keeps the
    // keyboard across a render.
    let box_focus = settings.update(|_, cx| {
        shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx)
            .search_box_focus(cx)
    });
    settings.update(|window, cx| {
        box_focus.focus(window, cx);
        assert!(
            box_focus.is_focused(window),
            "arranged: the search box holds the keyboard by hand"
        );
    });
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &box_focus),
        "the popup's own input keeps the keyboard across a render"
    );
}

/// Keyboard rule 2 against the repairs (settings-popup spec): a
/// departed handle's repair — the rename input's slot, a respawned
/// pane's, the palette's list — hands the keyboard to its target
/// in the shell's render, after the popup's own claim. While a
/// popup shows that target is the popup, never the active pane
/// beneath it: with the popup painted, a repair firing in a render
/// leaves the keyboard on the popup in that same frame. A repair
/// that landed on the pane would hold it there until the next
/// render's claim, one frame of typing into the terminal under the
/// popup.
#[gpui::test]
fn a_departed_handle_s_repair_keeps_the_keyboard_on_a_showing_popup(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    let slots: [RepairSlot; 3] = [
        ("the rename input's slot", |shell, handle| {
            shell.rename_focus_repair = Some(handle);
        }),
        ("the respawned pane's slot", |shell, handle| {
            shell.respawn_focus_repair = Some(handle);
        }),
        ("the palette's slot", |shell, handle| {
            shell.palette_focus_repair = Some(handle);
        }),
    ];
    for (slot, arm) in slots {
        // A handle whose element is gone, as every departed one is.
        // Arming the slot marks the window dirty, and the test
        // context paints a dirty window at the end of the update:
        // that paint is the frame under test, and the read below
        // runs inside the next update, before its own paint.
        let departed = settings.update(|window, cx| {
            let departed = cx.focus_handle();
            shell.update(cx, |shell, cx| {
                arm(shell, departed.clone());
                cx.notify();
            });
            departed.focus(window, cx);
            assert!(
                departed.is_focused(window),
                "arranged: the departed handle holds the keyboard"
            );
            departed
        });
        assert!(
            holds_the_keyboard(&mut settings, &popup),
            "{slot}: the repair left the keyboard on the popup in that frame"
        );
        assert!(
            !holds_the_keyboard(&mut settings, &pane_focus),
            "{slot}: the pane beneath never held it"
        );
        assert!(
            !holds_the_keyboard(&mut settings, &departed),
            "{slot}: the slot is spent"
        );
    }
}

/// Close returns the keyboard (keyboard rule 3): Escape with
/// nothing to peel closes Settings, drops every draft and per-open
/// page state, and the active pane's handle is focused again.
#[gpui::test]
fn escape_closes_settings_and_returns_the_keyboard_to_the_pane(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Profiles);
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|_, cx| leave_drafts_behind(&shell, cx));
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    paint_settings(&mut settings);
    settings.update(|_, cx| assert_the_open_state_dropped(&shell, cx));
    assert!(
        holds_the_keyboard(&mut settings, &pane_focus),
        "the keyboard returned to the pane"
    );
}

/// The chord from inside closes it (R6): `Ctrl+Shift+I`, typed
/// while the popup holds the keyboard, closes Settings, drops
/// every draft and per-open page state, and the keyboard sits on
/// the active pane again.
#[gpui::test]
fn the_chord_inside_settings_closes_it(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Profiles);
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|_, cx| leave_drafts_behind(&shell, cx));
    settings.simulate_keystrokes("ctrl-shift-i");
    paint_settings(&mut settings);
    settings.update(|_, cx| assert_the_open_state_dropped(&shell, cx));
    assert!(
        holds_the_keyboard(&mut settings, &pane_focus),
        "the keyboard returned to the pane"
    );
}

/// Escape peels one layer at a time (R6), with real key events and
/// the app's own binding of Escape on the popup's context in
/// place: with a keybind capture armed it ends the capture and
/// Settings stands; pressed again, with nothing left to peel, it
/// closes Settings.
#[gpui::test]
fn escape_ends_an_armed_capture_before_it_closes_settings(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Keybindings);
    settings.update(|_, cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            crate::app_shell::DismissSettings,
            Some("settings-window"),
        )]);
    });
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("zoom_in".to_string(), window, cx);
        });
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).settings.keybind_capture.is_some(),
            "arranged: a capture is armed"
        );
    });
    settings.simulate_keystrokes("escape");
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(
            read.settings.keybind_capture.is_none(),
            "the Escape ended the capture"
        );
        assert!(read.settings.open, "and left Settings open");
    });
    // The control: with nothing left to peel, the same key closes.
    settings.simulate_keystrokes("escape");
    settings.update(|_, cx| {
        assert!(
            !shell.read(cx).settings.open,
            "the second Escape closed Settings"
        );
    });
}

/// While Settings shows no keystroke reaches the pane (the seat's
/// mount rule): typed over the popup, the letters never show in
/// the pane's rows; typed once the popup is gone, they do, which
/// is the control that makes the first half mean something.
#[gpui::test]
fn a_keystroke_over_the_popup_never_reaches_the_pane(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    for key in ["q", "z"] {
        settings.simulate_keystrokes(key);
    }
    for _ in 0..20 {
        paint_settings(&mut settings);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(
        !terminal
            .lock()
            .expect("engine lock")
            .visible_rows()
            .iter()
            .any(|row| row.contains("qz")),
        "the keystrokes reached the pane under the popup:\n{:?}",
        terminal.lock().expect("engine lock").visible_rows()
    );
    settings.update(|_, cx| shell.update(cx, Shell::close_settings));
    paint_settings(&mut settings);
    for key in ["l", "t"] {
        settings.simulate_keystrokes(key);
    }
    assert!(
        pane_shows(&mut settings, &terminal, "lt"),
        "the control: with the popup gone the keystrokes land"
    );
}

/// A finished keybind capture leaves the keyboard on Settings
/// (the window-era rule, in place): the capture's end itself hands
/// it to the popup's handle, not to the pane beneath. Read before
/// any render: the popup's own claim would move a pane's keyboard
/// to the popup in the next render and hide a hand-back that went
/// wrong.
#[gpui::test]
fn a_finished_capture_returns_the_keyboard_to_settings(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Keybindings);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("zoom_in".to_string(), window, cx);
        });
    });
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.keybind_capture_end(window, cx));
        assert!(
            popup.is_focused(window),
            "the capture's end hands the keyboard to Settings, no render between"
        );
        assert!(
            !pane_focus.is_focused(window),
            "and not to the pane beneath"
        );
    });
    paint_settings(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "and the next render leaves it there"
    );
}

/// [`settings_rig_over`] on the signal-wire shell: the shell and
/// its window, Settings open on `page`.
fn settings_rig(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> (Entity<Shell>, gpui::VisualTestContext) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let settings = settings_rig_over(&shell, cx, page);
    (shell, settings)
}

/// While Settings shows the palette chord does nothing (settings-
/// popup spec, one thing over the terminal): the verb is
/// swallowed, as it is under a close confirmation.
#[gpui::test]
fn the_palette_chord_does_nothing_while_settings_shows(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.toggle_palette(window, cx));
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).palette.is_none(),
            "the palette opened over Settings"
        );
        assert!(shell.read(cx).settings.open, "and Settings stands");
    });
}

/// Opening Settings closes the palette first: one thing over the
/// terminal at a time. And once the frames of the open have
/// settled the popup's handle holds the keyboard, never the pane:
/// the palette's list handle still held it when the open landed,
/// and the repair it left behind runs in the first render after.
/// Which frame of the open moved it is not readable here (the test
/// context paints a dirty window to the end of every update); the
/// frame-by-frame claim is the departed-handle repair's pin.
#[gpui::test]
fn opening_settings_closes_the_palette(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let popup = settings.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.close_settings(cx);
            shell.toggle_palette(window, cx);
        });
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).palette.is_some(),
            "arranged: the palette stands over the terminal"
        );
    });
    settings.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    settings.update(|_, cx| {
        assert!(
            shell.read(cx).palette.is_none(),
            "opening Settings closed the palette"
        );
        assert!(shell.read(cx).settings.open, "and Settings stands");
    });
    draw_one_frame(&mut settings);
    assert!(
        holds_the_keyboard(&mut settings, &popup),
        "one frame after the open the popup's handle holds the keyboard"
    );
    assert!(
        !holds_the_keyboard(&mut settings, &pane_focus),
        "and the pane beneath does not"
    );
}

/// A trigger does nothing while a tab's close confirmation is up
/// (R6). The modal holds the keyboard and its scrim covers the
/// gear, but a palette already open when a remote close arms the
/// modal still reaches the one door: with a close pending, the
/// door is swallowed, opened and already open alike.
#[gpui::test]
fn a_trigger_does_nothing_under_a_close_confirmation(cx: &mut gpui::TestAppContext) {
    use dropterm::core::settings::SettingsPage;
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, SettingsPage::Appearance);
    let tab = settings.update(|_, cx| shell.read(cx).tabs.records()[0].id);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.close_settings(cx);
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Profiles, cx));
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(
            read.pending_close.is_some(),
            "arranged: the confirmation stands"
        );
        assert!(!read.settings.open, "the trigger did not open Settings");
        assert!(read.settings_view.is_none(), "and no view stands");
    });
    // Already open, with a confirmation armed under it: a trigger
    // switches nothing.
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = None;
            cx.notify();
        });
    });
    paint_settings(&mut settings);
    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Profiles, cx));
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    settings.update(|_, cx| Shell::open_settings(&shell, SettingsPage::Keybindings, cx));
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.open, "Settings stands as it was");
        assert_eq!(
            read.settings.page,
            SettingsPage::Profiles,
            "and the trigger under the confirmation switched nothing"
        );
    });
}

/// While Settings shows the images panel does not open (one thing
/// over the terminal): its one door is swallowed like the palette's.
#[gpui::test]
fn the_images_panel_does_not_open_under_settings(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    settings.update(|_, cx| {
        shell.update(cx, Shell::open_images_panel);
    });
    settings.update(|_, cx| {
        assert!(
            !shell.read(cx).images_panel.is_open(),
            "the images panel opened under Settings"
        );
    });
}

/// The popup's root stops the mouse (one thing over the terminal,
/// the band menu's half): the menu hangs on the band's own right
/// press, with no shell door to guard, so what keeps it shut is
/// the popup covering the band and occluding it. Pinned on the
/// root's own chain, since no selector reads the Kit's menu,
/// beside the overlays that already occlude. The scan is bounded
/// by the root's first child and by its length: an anchor that
/// stops matching would read on through the file and pass on any
/// `occlude()` further down.
#[test]
fn the_popup_root_occludes_the_terminal_beneath_it() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
        .expect("the settings source beside the crate root");
    let root = source
        .split(".debug_selector(|| \"settings-popup-root\".to_owned())")
        .nth(1)
        .expect("the popup's root stands")
        .split(".child(self.header(")
        .next()
        .expect("the root's chain down to its first child");
    assert!(
        root.lines().count() <= 60,
        "the scan lost the root's chain and reads past it ({} lines):\n{root}",
        root.lines().count()
    );
    assert!(
        root.contains(".occlude()"),
        "the popup's root must occlude the terminal beneath it:\n{root}"
    );
}

/// The show reset spares the popups (settings-popup spec, R4):
/// `reset_show_watch` runs at every open and swap that brings the
/// show surface back. The palette and the dialog die with the
/// surface by their own specs; the Settings popup's state — its
/// open flag, page, query, drafts, and profile draft — rides in
/// the shell and is not touched. Only its view is dropped, to be
/// built again in the shown window. A tripwire on the source, the
/// `the_nav_click_writes_nothing` shape.
#[test]
fn the_show_reset_spares_the_popups() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell's source beside the crate root");
    let start = source
        .find("fn reset_show_watch(")
        .expect("the show reset beside its doc");
    let body = &source[start
        ..source[start..]
            .find("\n}\n")
            .map(|at| start + at)
            .expect("the function's close")];
    for state in [
        "settings.open",
        "settings.page",
        "settings.search",
        "settings.buffer",
        "profile_draft",
        "keybind_capture",
        "keybind_search",
        "pending_reverts",
    ] {
        assert!(
            !body.contains(state),
            "the show reset must leave the popup's state alone, and names `{state}`:\n{body}"
        );
    }
}

/// A close confirmation stacks above Settings: with a close
/// pending, its card lays over the popup's bounds, and it holds
/// the keyboard, which the popup's claim leaves alone.
#[gpui::test]
fn a_close_confirmation_stacks_above_settings(cx: &mut gpui::TestAppContext) {
    let (shell, _pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let tab = settings.update(|_, cx| shell.read(cx).tabs.records()[0].id);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.pending_close = Some(tab);
            cx.notify();
        });
    });
    paint_settings(&mut settings);
    let popup = settings
        .debug_bounds("settings-popup-root")
        .expect("the popup's root laid");
    let card = settings
        .debug_bounds("close-confirm-card")
        .expect("the close confirmation's card laid");
    assert!(
        popup.contains(&card.center()),
        "the card lays over the popup: {card:?} in {popup:?}"
    );
    let modal = settings.update(|_, cx| shell.read(cx).modal_focus.clone());
    assert!(
        holds_the_keyboard(&mut settings, &modal),
        "the card holds the keyboard, the popup's claim notwithstanding"
    );
}

/// A hide and a show leave Settings as it was (settings-popup spec,
/// R4): the hotkey hides the whole terminal, popup and all, and
/// the next show returns it on its page with its query, a buffered
/// draft, and a profile draft standing. The scaffold boots hidden,
/// so the walk is show, hide, show, and it ends at the state: the
/// shown window's popup is the first two tasks' pins and the
/// owner's SPP-w3.
#[gpui::test]
fn a_hide_and_show_leaves_settings_open_on_its_page(cx: &mut gpui::TestAppContext) {
    let ((shell, verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    let debounce =
        dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE + std::time::Duration::from_millis(10);
    cx.update(|_, cx| {
        Shell::open_settings(&shell, dropterm::core::settings::SettingsPage::Profiles, cx);
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
            shell.settings.search = "font".to_string();
            shell.settings.buffer.set_text(
                dropterm::core::settings::TextField::Shell,
                "/bin/tcsh".to_string(),
            );
            cx.notify();
        });
    });
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the scaffold's surface stands hidden before the walk"
        );
    });
    let unchanged = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let read = shell.read(cx);
            assert!(read.settings.open, "Settings stays open");
            assert_eq!(
                read.settings.page,
                dropterm::core::settings::SettingsPage::Profiles,
                "on its page"
            );
            assert_eq!(read.settings.search, "font", "with its query standing");
            assert_eq!(
                read.settings
                    .buffer
                    .text(dropterm::core::settings::TextField::Shell, &read.config),
                "/bin/tcsh",
                "with its buffered draft standing"
            );
            assert!(
                read.settings.profile_draft.is_some(),
                "with its profile draft standing"
            );
        });
    };
    // The hotkey: the show, the terminal with Settings on it.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the show queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal"
        );
    });
    unchanged(cx);
    // The hotkey again: the hide, the surface gone, Settings
    // staying as it is.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the hide queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the hotkey hid the terminal"
        );
    });
    unchanged(cx);
    // And once more: the show. Headless it stops at the measuring
    // window, whose root is the probe and not the shell, so the
    // popup's view and keyboard in the shown window are the first
    // two tasks' pins and the owner's SPP-w3.
    std::thread::sleep(debounce);
    verbs
        .send(cli::Action::Toggle)
        .expect("the second show queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal again"
        );
    });
    unchanged(cx);
}

/// What a user leaves behind in a popup, typed rather than set:
/// the query "shell" in the search box (it keeps the Terminal page
/// and its shell row on screen), a draft typed into the shell field
/// over its value (the field keeps the keyboard from here on, since
/// a blur commits), and a standing profile draft on the Profiles
/// page. Returns the field's focus handle, what the field shows,
/// and the shell the config stores.
fn type_a_query_a_field_draft_and_a_profile_draft(
    hidden: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
) -> (gpui::FocusHandle, String, String) {
    use dropterm::core::settings::{ProfileDraft, SettingsBuffer, SettingsPage, TextField};
    let box_focus = hidden.update(|_, cx| {
        shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx)
            .search_box_focus(cx)
    });
    hidden.update(|window, cx| box_focus.focus(window, cx));
    paint_settings(hidden);
    hidden.simulate_input("shell");
    paint_settings(hidden);
    let (field, stored) = hidden.update(|_, cx| {
        let read = shell.read(cx);
        (
            read.settings_view
                .as_ref()
                .expect("the view stands")
                .read(cx)
                .field_focus(TextField::Shell, cx),
            SettingsBuffer::default().text(TextField::Shell, &read.config),
        )
    });
    hidden.update(|window, cx| field.focus(window, cx));
    paint_settings(hidden);
    hidden.simulate_keystrokes("ctrl-a");
    hidden.simulate_input("/bin/sh");
    paint_settings(hidden);
    hidden.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.set_settings_page(SettingsPage::Profiles, cx);
            shell.settings.profile_draft = Some(ProfileDraft::add());
            cx.notify();
        });
    });
    paint_settings(hidden);
    let shows = hidden.update(|_, cx| {
        shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands")
            .read(cx)
            .field_text(TextField::Shell, cx)
            .expect("the shell field stands")
    });
    (field, shows, stored)
}

/// A hide and a show give the popup a new view (settings-popup
/// spec, R4; criterion 5). The Kit binds a control's focus and
/// blur listeners to the window that built it, so a view carried
/// into the shown window keeps them on a dead one: its inputs never
/// report focus or blur again, so a field's blur commit never
/// lands, and an open dropdown no longer closes on blur. The show
/// reset drops the view, the rail's inputs' rule, and the shown
/// window's first frame builds its own from the shell's ledger.
/// What a user left is typed here; the popup comes back with all
/// of it in place.
#[gpui::test]
fn a_hide_and_show_builds_the_shown_window_its_own_view_and_it_comes_back_as_left(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::{SettingsBuffer, SettingsPage, TextField};
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let mut hidden = settings_rig_over(&shell, cx, SettingsPage::Terminal);
    let (field, typed, stored) =
        type_a_query_a_field_draft_and_a_profile_draft(&mut hidden, &shell);
    // As left: the hidden window's view, and what it showed.
    let (first_view, field_shows) = hidden.update(|window, cx| {
        assert!(
            field.is_focused(window),
            "arranged: the field keeps the keyboard, so its draft is uncommitted"
        );
        let read = shell.read(cx);
        assert_eq!(read.settings.search, "shell", "arranged: the query stands");
        let view = read.settings_view.as_ref().expect("the view stands");
        assert_eq!(
            view.read(cx).search_box_text(cx),
            "shell",
            "arranged: the box reads the query"
        );
        let field_shows = view.read(cx).field_text(TextField::Shell, cx);
        assert_eq!(
            typed, "/bin/sh",
            "arranged: the field holds the typed draft"
        );
        (view.entity_id(), field_shows)
    });
    // The hide's destroy is the machine's own and is not modelled
    // here. The show runs the reset every open runs, and the shown
    // window's first frame is where the view must be built anew.
    cx.update(|cx| reset_show_watch(cx, &shell));
    let mut shown = settings_rig_over(&shell, cx, SettingsPage::Profiles);
    paint_settings(&mut shown);
    shown.update(|_, cx| {
        let read = shell.read(cx);
        let view = read
            .settings_view
            .as_ref()
            .expect("the shown window built a view");
        assert_ne!(
            view.entity_id(),
            first_view,
            "a new view stands, built in the shown window"
        );
        assert_eq!(read.settings.page, SettingsPage::Profiles, "on its page");
        assert_eq!(read.settings.search, "shell", "the query stands");
        assert_eq!(
            view.read(cx).search_box_text(cx),
            "shell",
            "and its box reads it"
        );
        assert_eq!(
            view.read(cx).field_text(TextField::Shell, cx),
            field_shows,
            "the field holds its draft as it was left"
        );
        assert_eq!(
            read.settings.buffer.text(TextField::Shell, &read.config),
            typed,
            "the draft is still buffered, not committed"
        );
        assert_eq!(
            SettingsBuffer::default().text(TextField::Shell, &read.config),
            stored,
            "and the config was not written"
        );
        assert!(
            read.settings.profile_draft.is_some(),
            "with the profile draft standing"
        );
    });
}

/// A shell hosted in a window of the given size with Settings
/// open on `page`, painted once: the layout pins' rig.
fn sized_settings_rig(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
    width: f32,
    height: f32,
) -> (Entity<Shell>, gpui::VisualTestContext) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    let mut settings = settings_rig_sized(&shell, cx, page, width, height);
    paint_settings(&mut settings);
    (shell, settings)
}

/// Below the dropdown threshold the page list is a dropdown and
/// the search box sits in the header (settings-popup spec, R2):
/// the column lays nothing.
#[gpui::test]
fn below_the_threshold_the_pages_are_a_dropdown_and_the_search_sits_in_the_header(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        600.,
        720.,
    );
    assert!(
        settings.debug_bounds("settings-popup-nav").is_some(),
        "the dropdown lays in the header"
    );
    assert!(
        settings.debug_bounds("settings-nav").is_none(),
        "the page column lays nothing"
    );
    let header = settings
        .debug_bounds("settings-popup-header")
        .expect("the header laid");
    let search = settings
        .debug_bounds("settings-search")
        .expect("the search box laid");
    assert!(
        header.contains(&search.center()),
        "the search box sits in the header: {search:?} in {header:?}"
    );
    settings.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.nav,
            dropterm::core::popup::NavMode::Dropdown,
            "the shell read the width into the layout"
        );
    });
}

/// At the dropdown threshold and above the page column shows
/// (R2): the column lays at the threshold and far above it, and
/// no dropdown does.
#[gpui::test]
fn at_the_threshold_and_above_the_column_shows(cx: &mut gpui::TestAppContext) {
    for width in [752., 1280.] {
        let (shell, mut settings) = sized_settings_rig(
            cx,
            dropterm::core::settings::SettingsPage::Appearance,
            width,
            720.,
        );
        assert!(
            settings.debug_bounds("settings-nav").is_some(),
            "at {width} px the page column lays"
        );
        assert!(
            settings.debug_bounds("settings-popup-nav").is_none(),
            "at {width} px no dropdown lays"
        );
        settings.update(|_, cx| {
            assert_eq!(
                shell.read(cx).settings.nav,
                dropterm::core::popup::NavMode::Column
            );
        });
        close_probe(settings);
    }
}

/// The dropdown lists every page in order and switches the page
/// without writing (R2): its items are the page titles in page
/// order, a confirm lands in the page swap, and that swap's door
/// is the nav's own, which never writes.
#[gpui::test]
fn the_dropdown_lists_every_page_in_order_and_switches_the_page_without_writing(
    cx: &mut gpui::TestAppContext,
) {
    let (shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        600.,
        720.,
    );
    let expected: Vec<gpui::SharedString> = dropterm::core::settings::SettingsPage::ALL
        .iter()
        .map(|page| dropterm::core::settings::page_title(*page).into())
        .collect();
    settings.update(|_, cx| {
        assert_eq!(
            crate::settings::page_options(None),
            expected,
            "every page, in page order"
        );
        let view = shell
            .read(cx)
            .settings_view
            .clone()
            .expect("the view stands");
        let select = view.read(cx).page_select();
        select.update(cx, |_, cx| {
            cx.emit(gpui_component::select::SelectEvent::Confirm(Some(
                dropterm::core::settings::page_title(
                    dropterm::core::settings::SettingsPage::Keybindings,
                )
                .into(),
            )));
        });
    });
    // The confirm reaches the subscriber once the update returns.
    settings.run_until_parked();
    settings.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "the confirm switched the page"
        );
    });
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
        .expect("the settings source beside the crate root");
    let handler = source
        .split("fn page_pick(")
        .nth(1)
        .expect("the page pick stands")
        .split("\n    }\n")
        .next()
        .expect("the pick's body");
    assert!(
        handler.contains("set_settings_page") && !handler.contains("write_settings"),
        "the pick is the nav's own door and writes nothing:\n{handler}"
    );
}

/// Under a query the dropdown lists the matching pages only (R2),
/// as the column does: the pure list, and the view's own dropdown
/// under a painted frame, with the page the query shows selected.
#[gpui::test]
fn under_a_query_the_dropdown_lists_the_matching_pages(cx: &mut gpui::TestAppContext) {
    use dropterm::core::settings::SettingsPage;
    let rows = dropterm::core::settings::search_rows(&DropTermConfig::default());
    let filter = dropterm::core::settings::search_filter(
        &rows,
        "scrollback lines",
        SettingsPage::Appearance,
    );
    let options = crate::settings::page_options(Some(&filter));
    let title = |page| dropterm::core::settings::page_title(page).to_string();
    assert!(
        options
            .iter()
            .any(|option| *option == title(SettingsPage::Terminal)),
        "the page with a match is listed: {options:?}"
    );
    assert!(
        !options
            .iter()
            .any(|option| *option == title(SettingsPage::Keybindings)),
        "a page without one is not: {options:?}"
    );
    assert!(
        options.len() < SettingsPage::ALL.len(),
        "the list narrowed: {options:?}"
    );
    // The view's dropdown, in the narrow layout, once painted: it
    // holds that list, and the page the query shows is selected.
    assert!(
        filter.pages.contains(&filter.show),
        "arranged: the shown page is one of the listed: {:?}",
        filter.pages
    );
    let (shell, mut settings) = sized_settings_rig(cx, SettingsPage::Appearance, 600., 720.);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("scrollback lines".to_string(), cx);
        });
    });
    draw_one_frame(&mut settings);
    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands");
        let state = view.read(cx).page_select();
        assert_eq!(
            state.read(cx).selected_value().cloned(),
            Some(title(filter.show).into()),
            "the dropdown selects the page the query shows"
        );
        assert!(
            state.read(cx).selected_index(cx).is_some(),
            "and its list holds a selection"
        );
    });
}

/// The narrow dropdown under a query no page matches (R2): its
/// list is empty and nothing is selected, and that is a settled
/// state. The dropdown is rewritten when its items or the open
/// page move and not otherwise, so the popup does not redraw
/// itself every frame while the user types a prefix nothing
/// matches.
#[gpui::test]
fn a_narrow_dropdown_under_a_query_no_page_matches_is_not_rewritten_every_frame(
    cx: &mut gpui::TestAppContext,
) {
    use dropterm::core::settings::SettingsPage;
    let rows = dropterm::core::settings::search_rows(&DropTermConfig::default());
    let filter = dropterm::core::settings::search_filter(&rows, "zzqq", SettingsPage::Appearance);
    assert!(
        crate::settings::page_options(Some(&filter)).is_empty(),
        "arranged: the query matches no page"
    );
    let (shell, mut settings) = sized_settings_rig(cx, SettingsPage::Appearance, 600., 720.);
    settings.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("zzqq".to_string(), cx);
        });
    });
    // The frame that applies the query; the rewrites are counted
    // from the next one.
    draw_one_frame(&mut settings);
    let rewrites = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let _watch = settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .clone()
            .expect("the view stands");
        let rewrites = rewrites.clone();
        cx.observe(&view.read(cx).page_select(), move |_, _| {
            rewrites.set(rewrites.get() + 1);
        })
    });
    draw_one_frame(&mut settings);
    draw_one_frame(&mut settings);
    settings.update(|_, cx| {
        let view = shell
            .read(cx)
            .settings_view
            .as_ref()
            .expect("the view stands");
        let state = view.read(cx).page_select();
        assert!(
            state.read(cx).selected_value().is_none(),
            "arranged: nothing is selected under a query no page matches"
        );
    });
    assert_eq!(
        rewrites.get(),
        0,
        "two frames under a query no page matches rewrote the dropdown"
    );
}

/// At a short height the header stays and the content scrolls
/// (R2): the close button sits inside the window, and a row from
/// the middle of a long page, inside the window at the full height,
/// lays below the window's edge at the short one. The scroll mask
/// clips it there; where it lays is what a scrolling pane means.
#[gpui::test]
fn at_a_short_height_the_header_stays_and_the_content_scrolls(cx: &mut gpui::TestAppContext) {
    let page = dropterm::core::settings::SettingsPage::Keybindings;
    // Early rows of the Keybindings page, nearest the top first.
    let early_rows = [
        "settings-keybind-row-select_all",
        "settings-keybind-row-copy",
        "settings-keybind-row-copy_primary",
        "settings-keybind-row-paste",
        "settings-keybind-row-paste_primary",
        "settings-keybind-row-new_tab",
        "settings-keybind-row-new_tab_home",
        "settings-keybind-row-duplicate_tab",
        "settings-keybind-row-close_tab",
        "settings-keybind-row-rename_tab",
    ];
    let short_height = gpui::px(384.);
    let (_shell, mut tall) = sized_settings_rig(cx, page, 960., 720.);
    let tall_bottom = tall.update(|window, _| window.bounds()).bottom();
    // The lowest early row inside the full window.
    let (mid_row, in_tall) = early_rows
        .iter()
        .filter_map(|hook| tall.debug_bounds(hook).map(|laid| (*hook, laid)))
        .filter(|(_, laid)| laid.top() < tall_bottom)
        .max_by(|a, b| a.1.top().as_f32().total_cmp(&b.1.top().as_f32()))
        .expect("arranged: an early row lays inside the full window");
    assert!(
        in_tall.top() >= short_height,
        "arranged: the row sits below the short window's edge: {in_tall:?}",
    );
    close_probe(tall);
    let (_shell, mut short) = sized_settings_rig(cx, page, 960., 384.);
    let bounds = short.update(|window, _| window.bounds());
    let close = short
        .debug_bounds("settings-popup-close")
        .expect("the close button laid");
    assert!(
        bounds.contains(&close.center()),
        "the header's close button sits inside the short window"
    );
    let in_short = short
        .debug_bounds(mid_row)
        .expect("at the short height the row still lays out");
    assert!(
        in_short.top() >= bounds.bottom(),
        "the row lays below the short window's edge, so the content scrolls: {in_short:?} under {:?}",
        bounds.bottom()
    );
    // The scroll itself: a wheel over the content moves the row up
    // by exactly the scroll, into view under the header, and the
    // header's close button does not move by a pixel. A layout
    // that scrolled its header away, or clipped its content without
    // scrolling, fails here.
    let over_content = gpui::point(
        bounds.right() - gpui::px(80.),
        (close.bottom() + bounds.bottom()) / 2.,
    );
    let scroll = in_short.top() - bounds.top() - gpui::px(200.);
    short.simulate_event(gpui::ScrollEvent {
        position: over_content,
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), -scroll)),
        ..Default::default()
    });
    paint_settings(&mut short);
    let scrolled = short
        .debug_bounds(mid_row)
        .expect("the row still lays out once scrolled");
    assert_eq!(
        in_short.top() - scrolled.top(),
        scroll,
        "the row moved up by the scroll: {in_short:?} then {scrolled:?}"
    );
    assert!(
        scrolled.top() >= close.bottom() && scrolled.bottom() <= bounds.bottom(),
        "and it is in view now, under the header: {scrolled:?} under {:?}, above {:?}",
        close.bottom(),
        bounds.bottom()
    );
    assert_eq!(
        short.debug_bounds("settings-popup-close"),
        Some(close),
        "the header's close button did not move"
    );
}

/// The narrow header keeps its close button (R6) at the narrowest
/// the terminal gets: 30% of the output's width, the config's
/// floor, which is 384 px on a 1280 px screen. The search box and
/// the dropdown give way before the button does: all three lay
/// inside the window, the button whole at the header's right end.
#[gpui::test]
fn at_the_terminal_s_narrowest_the_header_keeps_its_close_button(cx: &mut gpui::TestAppContext) {
    let (_shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        384.,
        384.,
    );
    let bounds = settings.update(|window, _| window.bounds());
    let header = settings
        .debug_bounds("settings-popup-header")
        .expect("the header laid");
    for part in [
        "settings-search",
        "settings-popup-nav",
        "settings-popup-close",
    ] {
        let laid = settings.debug_bounds(part).expect("the header's part laid");
        assert!(
            header.contains(&gpui::point(laid.left(), laid.top()))
                && header.contains(&gpui::point(laid.right(), laid.bottom())),
            "{part} lays whole inside the header: {laid:?} in {header:?} (window {bounds:?})"
        );
    }
    let close = settings
        .debug_bounds("settings-popup-close")
        .expect("the close button laid");
    assert!(
        close.right() <= header.right() && close.size.width >= gpui::px(16.),
        "the close button lays whole at the header's right end: {close:?} in {header:?}"
    );
}

/// The popup paints an opaque background (R6): a quad covers the
/// window at alpha 1, whatever the terminal's `opacity` says.
#[gpui::test]
fn the_popup_paints_an_opaque_background(cx: &mut gpui::TestAppContext) {
    let (_shell, mut settings) = sized_settings_rig(
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
        960.,
        720.,
    );
    settings.update(|window, _| {
        let bounds = window.bounds();
        let quads = window.painted_quads();
        let scale = window.scale_factor();
        let logical = |px: gpui::ScaledPixels| px.as_f32() / scale;
        let to_f32 = |px: gpui::Pixels| px.as_f32();
        let (left, top, width, height) = (
            to_f32(bounds.origin.x),
            to_f32(bounds.origin.y),
            to_f32(bounds.size.width),
            to_f32(bounds.size.height),
        );
        let covers = quads.iter().any(|quad| {
            let laid = quad.bounds;
            let right = logical(laid.origin.x + laid.size.width);
            let bottom = logical(laid.origin.y + laid.size.height);
            logical(laid.origin.x) <= left
                && logical(laid.origin.y) <= top
                && right >= left + width
                && bottom >= top + height
                && quad
                    .background
                    .as_solid()
                    .is_some_and(|color| color.a == 1.0)
        });
        assert!(
            covers,
            "no opaque quad covers the window ({} quads)",
            quads.len()
        );
    });
}
/// A trigger opens Settings over the terminal and sends no hide
/// (settings-popup spec, R1, R4): the flag and the page set, one
/// view standing, nothing on the pane-signal wire, the popup's
/// root spanning the window, and the header's close button laid.
#[gpui::test]
fn a_trigger_opens_settings_over_the_terminal_and_sends_no_hide(cx: &mut gpui::TestAppContext) {
    let (shell, mut settings) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.open, "the open flag set");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "on the requested page"
        );
        assert!(read.settings_view.is_some(), "the view stands");
        assert!(
            read.pane_signals.try_recv().is_err(),
            "the wire holds no hide or show"
        );
    });
    let bounds = settings.update(|window, _| window.bounds());
    assert_eq!(
        settings.debug_bounds("settings-popup-root"),
        Some(bounds),
        "the popup's root spans the window"
    );
    let header = settings
        .debug_bounds("settings-popup-header")
        .expect("the header laid");
    for part in ["settings-popup-title", "settings-popup-close"] {
        let laid = settings.debug_bounds(part).expect("the header's part laid");
        assert!(header.contains(&laid.center()), "{part} sits in the header");
    }
}

/// The per-open state a user leaves behind that no close route
/// peels: a buffered text draft, the keybind page's search and its
/// conflict, the query's origin and pick, a pending revert, a
/// profile selection.
fn leave_drafts_behind(shell: &Entity<Shell>, cx: &mut App) {
    use dropterm::core::settings::{SettingsPage, TextField};
    shell.update(cx, |shell, cx| {
        shell
            .settings
            .buffer
            .set_text(TextField::Shell, "/bin/tcsh".to_string());
        shell.settings.keybind_search = "zoom".to_string();
        shell.settings.keybind_conflict = Some(("a".to_string(), "b".to_string()));
        shell.settings.search_origin = SettingsPage::Keybindings;
        shell.settings.search_picked = Some(SettingsPage::Profiles);
        shell
            .settings
            .pending_reverts
            .push((TextField::Shell, "/bin/zsh".to_string()));
        shell.settings.profile_selection = Some(0);
        cx.notify();
    });
}

/// A standing profile draft and its armed delete: the layers Escape
/// and the chord peel before a close, so only the close button
/// closes over them.
fn leave_a_profile_draft_standing(shell: &Entity<Shell>, cx: &mut App) {
    shell.update(cx, |shell, cx| {
        shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        shell.settings.profile_delete_armed = Some(0);
        cx.notify();
    });
}

/// Every draft and per-open page state dropped, and no entity
/// standing: the reset every close route lands in, the one the old
/// window's close ran.
fn assert_the_open_state_dropped(shell: &Entity<Shell>, cx: &mut App) {
    use dropterm::core::settings::{SettingsPage, TextField};
    let read = shell.read(cx);
    assert!(!read.settings.open, "the open flag dropped");
    assert!(read.settings_view.is_none(), "no entity stands");
    let config = read.config.clone();
    assert!(
        read.settings
            .buffer
            .text(TextField::Shell, &config)
            .is_empty(),
        "the drafts buffer cleared"
    );
    assert!(
        read.settings.keybind_search.is_empty(),
        "the keybind search cleared"
    );
    assert!(
        read.settings.keybind_capture.is_none(),
        "the capture dropped"
    );
    assert!(
        read.settings.keybind_conflict.is_none(),
        "the conflict dropped"
    );
    assert!(read.settings.search.is_empty(), "the query cleared");
    assert_eq!(
        read.settings.search_origin,
        SettingsPage::Appearance,
        "the query's origin reset"
    );
    assert!(
        read.settings.search_picked.is_none(),
        "the query's pick dropped"
    );
    assert!(
        read.settings.pending_reverts.is_empty(),
        "the pending reverts dropped"
    );
    assert!(
        read.settings.profile_selection.is_none(),
        "the profile selection dropped"
    );
    assert!(
        read.settings.profile_draft.is_none(),
        "the profile draft dropped"
    );
    assert!(
        read.settings.profile_delete_armed.is_none(),
        "the armed delete dropped"
    );
}

/// The close button closes and resets the open state (settings-
/// popup spec, R1, criterion 3): every draft and per-open page
/// state the old window's close dropped drops again, the standing
/// profile draft among them, no entity stands, no hide goes down
/// the pane wire, and the keyboard sits on the active pane.
#[gpui::test]
fn the_close_button_closes_and_resets_the_open_state(cx: &mut gpui::TestAppContext) {
    let (shell, pane, _terminal, mut settings) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Profiles);
    let pane_focus = settings.update(|_, cx| pane.read(cx).focus_handle().clone());
    settings.update(|_, cx| {
        leave_drafts_behind(&shell, cx);
        leave_a_profile_draft_standing(&shell, cx);
    });
    paint_settings(&mut settings);
    click_selector(&mut settings, "settings-popup-close");
    settings.update(|_, cx| {
        assert_the_open_state_dropped(&shell, cx);
        while let Ok(signal) = shell.read(cx).pane_signals.try_recv() {
            assert!(
                !matches!(signal, view::PaneSignal::Hide),
                "no hide went down the pane wire"
            );
        }
    });
    assert!(
        holds_the_keyboard(&mut settings, &pane_focus),
        "the keyboard returned to the pane"
    );
}

/// A trigger while Settings is open switches the page and writes
/// nothing (settings-popup spec, R1): the same view stands, and
/// the door's body names no write and no send.
#[gpui::test]
fn a_trigger_while_open_switches_the_page(cx: &mut gpui::TestAppContext) {
    let (shell, mut settings) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    let first = settings.update(|_, cx| shell.read(cx).settings_view.clone());
    settings.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Keybindings,
            cx,
        );
    });
    settings.run_until_parked();
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.open, "still open");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "the page switched"
        );
        assert_eq!(read.settings_view, first, "the same view, no second one");
        assert!(
            read.pane_signals.try_recv().is_err(),
            "and nothing went down the wire"
        );
    });
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let door = production
        .split("pub(crate) fn open_settings(")
        .nth(1)
        .expect("the door stands")
        .split("\n    }\n")
        .next()
        .expect("the door's body");
    for named in [
        "write_settings(",
        ".persist(",
        "store::save",
        "queue_verb(",
        "signals_tx.send",
        "open_window(",
    ] {
        assert!(
            !door.contains(named),
            "the door names no write, no send, and no window; found {named}"
        );
    }
}

/// A chip wears the rule its class names (panel-bands decision
/// 13): the builtin `chip.attention` rule reaches the failed
/// command's chip through the palette's `attention` token, a
/// plugin's `chip.remote` rule reaches its own chip alone, and a
/// chip with no class keeps the plain foreground.
#[test]
fn a_chip_wears_the_rule_its_class_names() {
    use alacritty_terminal::term::color::Colors;
    use alacritty_terminal::vte::ansi::{NamedColor, Rgb};
    use dropterm::core::slots::PanelChip;
    use dropterm::core::style_engine::{
        Rule, RuleOrigin, StyleSet, parse_declarations, parse_selector,
    };
    let mut engine = StyleSet::default();
    engine.set_builtin(crate::dialog_slot::builtin_rules());
    let parsed = parse_declarations(&serde_json::json!({ "color": "green" }));
    assert!(parsed.drops.is_empty(), "{:?}", parsed.drops);
    engine.replace_manifest(vec![Rule {
        origin: RuleOrigin::Manifest {
            plugin: "tabber".to_owned(),
        },
        selector: parse_selector("chip.remote").expect("parses"),
        declarations: parsed.declarations,
    }]);
    let mut colors = Colors::default();
    colors[NamedColor::Red] = Some(Rgb {
        r: 200,
        g: 40,
        b: 40,
    });
    colors[NamedColor::Green] = Some(Rgb {
        r: 40,
        g: 200,
        b: 40,
    });
    let fg = tab_bar::hsla(245, 245, 245);
    let palette = crate::band::ScriptPalette::resolve(&colors, fg, tab_bar::hsla(10, 10, 10));
    let chip = |class: Option<&str>| PanelChip {
        chip: "c".to_owned(),
        text: Some("x".to_owned()),
        spans: None,
        badge: None,
        tip: None,
        class: class.map(str::to_owned),
        copy: None,
        action: None,
    };
    let failed = chip_vm(
        ChipSeat::View("v".to_owned()),
        &chip(Some("attention")),
        &engine,
        &palette,
        fg,
    );
    assert_eq!(
        failed.runs[0].color,
        tab_bar::hsla(200, 40, 40),
        "the builtin rule's token resolves to the scheme's bright-or-plain red"
    );
    let remote = chip_vm(
        ChipSeat::View("v".to_owned()),
        &chip(Some("remote")),
        &engine,
        &palette,
        fg,
    );
    assert_eq!(
        remote.runs[0].color,
        tab_bar::hsla(40, 200, 40),
        "the plugin's rule reaches its own chip"
    );
    let plain = chip_vm(
        ChipSeat::View("v".to_owned()),
        &chip(None),
        &engine,
        &palette,
        fg,
    );
    assert_eq!(
        plain.runs[0].color, fg,
        "a chip with no class keeps the look"
    );
}

/// The nav's page hooks (settings-window SW5): lowercase,
/// hyphenated — the static forms the debug-bounds lookups take,
/// one per page in page order.
const NAV_PAGE_HOOKS: [&str; 11] = [
    "settings-nav-appearance",
    "settings-nav-window",
    "settings-nav-tabs",
    "settings-nav-side-panel",
    "settings-nav-dropdown",
    "settings-nav-terminal",
    "settings-nav-auto-complete",
    "settings-nav-general",
    "settings-nav-profiles",
    "settings-nav-keybindings",
    "settings-nav-plugins",
];

#[gpui::test]
fn settings_lists_eleven_pages_under_three_headers(cx: &mut gpui::TestAppContext) {
    // The Obsidian shape's nav (settings-window SW5): eleven page
    // rows under three headers, the open page marked, and no
    // Status bar row (panel-bands PB17: the chips band answers to
    // no key). Every hook resolves to real bounds in the settings
    // window's own frame — the render proof the headless tests
    // can actually take.
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
    );
    for hook in NAV_PAGE_HOOKS {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} rendered no row"
        );
    }
    assert!(
        settings.debug_bounds("settings-nav-status-bar").is_none(),
        "the old band's page renders no row"
    );
    for header in [
        "settings-nav-header-terminal",
        "settings-nav-header-profiles-keys",
        "settings-nav-header-plugins",
    ] {
        assert!(
            settings.debug_bounds(header).is_some(),
            "{header} rendered no group header"
        );
    }
    // The open page carries the active hook; the bounds sit inside
    // its own row's.
    let active = settings
        .debug_bounds("settings-nav-active")
        .expect("the open page is marked");
    let row = settings
        .debug_bounds("settings-nav-appearance")
        .expect("the appearance row");
    assert!(
        row.contains(&active.center()),
        "the active mark sits on the open page's row"
    );
}

/// The Side panel page's first card (rail-settings spec): the
/// rail's switch, painted in the window at its own page. The page
/// is a plain body like the Plugins page, so the proof the
/// headless tests can take is the card's bounds in the frame.
#[gpui::test]
fn the_side_panel_page_paints_the_rail_switch(cx: &mut gpui::TestAppContext) {
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let mut page = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::SidePanel,
    );
    draw_a_frame(&mut page);
    page.debug_bounds("settings-rail-switch")
        .expect("the rail's switch card painted");
}

/// The Side panel page's switch cards inset their row (rail-settings
/// spec): the label, its description, and the control clear the
/// card's border by the group pages' own row padding, as the
/// sections' card's rows do. The regression: the switch row sat
/// flush against the card's border, its words touching the line.
#[gpui::test]
fn the_side_panel_page_s_switch_cards_inset_their_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut page = side_panel_page_over(&shell, cx);
    for (card_hook, toggle_hook) in [
        ("settings-rail-switch", "settings-toggle-panel_rail_enabled"),
        (
            "settings-left-rail-switch",
            "settings-toggle-left_rail_enabled",
        ),
    ] {
        let card = page
            .debug_bounds(card_hook)
            .unwrap_or_else(|| panic!("{card_hook} painted no card"));
        let toggle = page
            .debug_bounds(toggle_hook)
            .unwrap_or_else(|| panic!("{toggle_hook} painted no switch"));
        let right_inset = card.origin.x + card.size.width - (toggle.origin.x + toggle.size.width);
        let bottom_inset =
            card.origin.y + card.size.height - (toggle.origin.y + toggle.size.height);
        assert!(
            right_inset >= gpui::px(16.0),
            "{card_hook}'s switch clears the card's right border by the row's px_4, got {right_inset}"
        );
        assert!(
            bottom_inset >= gpui::px(12.0),
            "{card_hook}'s switch clears the card's bottom border by the row's py_3, got {bottom_inset}"
        );
    }
}

/// The Side panel page carries the left rail's switch below the
/// right's cards (left-rail spec): its own switch card stands after
/// the right rail's switch and its section list, with the left gate
/// on and with it off. The page reads the shell every frame, so
/// the card stands whatever the config says; the switch's own
/// state is `toggle_state`'s pin.
#[gpui::test]
fn the_side_panel_page_paints_the_left_rail_switch_below_the_right_s(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    let mut page = side_panel_page_over(&shell, cx);
    let order = [
        "settings-rail-switch",
        "settings-rail-list",
        "settings-left-rail-switch",
    ];
    assert_stacked_in_order(
        &mut page,
        &order,
        "the left rail's switch below the right rail's two cards",
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    draw_a_frame(&mut page);
    assert_stacked_in_order(
        &mut page,
        &order,
        "and with the left gate off, on the next frame",
    );
}

/// The left side panel's toggle funnel (left-rail spec), against
/// the source: it reads the live gate before it writes through
/// `Shell::write_settings` and nothing else. No pin presses the
/// chord or picks the row, because both write through the real
/// store; the verb's handoff arm is the palette entry's task.
#[test]
fn the_left_rail_toggle_funnel_reads_the_live_gate_and_writes_through_write_settings_alone() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("fn toggle_left_rail_setting(")
        .expect("the funnel beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the funnel's closing brace");
    let body = &source[start..end];
    let gate_at = body
        .find("self.config.left_rail_enabled")
        .unwrap_or_else(|| panic!("the funnel does not read the live gate:\n{body}"));
    let first_write = body.find("self.write_settings(").unwrap_or_else(|| {
        panic!("the funnel does not write through the one settings write path:\n{body}")
    });
    assert!(
        gate_at < first_write,
        "the live gate is read before the write:\n{body}"
    );
    assert_eq!(
        body.matches("self.write_settings(").count(),
        1,
        "one write, and no second:\n{body}"
    );
    for other in ["store_dir", ".persist(", "write_profile", "store::save"] {
        assert!(
            !body.contains(other),
            "the funnel must write through `Shell::write_settings` alone; found {other}:\n{body}"
        );
    }
}

/// The Side panel page of Settings over `shell`, drawn once: the
/// rail rows' render pins.
fn side_panel_page_over(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let mut page = settings_rig_over(shell, cx, dropterm::core::settings::SettingsPage::SidePanel);
    draw_a_frame(&mut page);
    page
}

/// The hooks' rows stand top to bottom: each starts at or below
/// the end of the one before it.
fn assert_stacked_in_order(
    page: &mut gpui::VisualTestContext,
    hooks: &[&'static str],
    because: &str,
) {
    let mut end = None;
    for hook in hooks {
        let bounds = page
            .debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered nothing: {because}"));
        if let Some(end) = end {
            assert!(
                bounds.origin.y >= end,
                "{hook} stands above the row before it: {because}"
            );
        }
        end = Some(bounds.origin.y + bounds.size.height);
    }
}

// --- the page's second list (left-rail spec) ---

/// The page carries the left rail's list below the right's cards
/// and the left switch (left-rail spec): its card and its row
/// stand in page order, under the left rail's own hooks, each row
/// with its move pair. An unset left list ticks and loads its row.
#[gpui::test]
fn the_side_panel_page_lists_the_left_rail_s_rows_below_the_right_s(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut page = side_panel_page_over(&shell, cx);
    page.debug_bounds("settings-left-rail-list")
        .expect("the left list card");
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-list",
            "settings-left-rail-switch",
            "settings-left-rail-row-notes",
        ],
        "the left switch and its list below the right's cards, a row for the left view",
    );
    for hook in [
        "settings-left-rail-up-notes",
        "settings-left-rail-down-notes",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered no button"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-left-rail-empty",
            "settings-left-rail-unticked-notes",
            "settings-left-rail-not-loaded-notes",
        ],
        "an unset left list ticks and loads its row",
    );
}

/// A set left list marks its rows as the right's does (left-rail
/// spec): a listed id nothing stands behind is not loaded, and the
/// left view the list leaves out is unticked. Each mark stands on
/// its own kind of row alone, and the right's rows wear neither.
#[gpui::test]
fn a_set_left_list_marks_its_unticked_and_not_loaded_rows(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = Some(section_list(&["ghost"]));
        });
    });
    let mut page = side_panel_page_over(&shell, cx);
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-left-rail-row-ghost",
            "settings-left-rail-row-notes",
        ],
        "the list's order, then the unlisted left view in the rail's own order",
    );
    for hook in [
        "settings-left-rail-not-loaded-ghost",
        "settings-left-rail-unticked-notes",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered no mark"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-left-rail-empty",
            "settings-left-rail-unticked-ghost",
            "settings-left-rail-not-loaded-notes",
            "settings-rail-unticked-tasks",
            "settings-rail-not-loaded-ghost",
        ],
        "each mark on its own row alone, and none on the right's rows",
    );
}

/// Nothing to list on the left (left-rail spec): the page says so
/// in one muted line under the left switch, and lays no left card.
#[gpui::test]
fn the_side_panel_page_says_so_when_no_left_section_stands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let mut page = side_panel_page_over(&shell, cx);
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-switch",
            "settings-rail-list",
            "settings-left-rail-switch",
            "settings-left-rail-empty",
        ],
        "the left's empty line under its switch, the right's cards untouched above",
    );
    assert_no_hook(
        &mut page,
        &["settings-left-rail-list"],
        "no left card without a row",
    );
}

/// The shell's one read for the page (rail-settings RT3): the
/// running list, the registry's views, and the open channels. With
/// the list unset every standing section is a row in today's
/// order, ticked.
#[gpui::test]
fn the_shell_lists_the_rail_s_sections_for_the_side_panel_page(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let rows = cx.update(|cx| shell.read(cx).rail_setting_rows(PanelSeat::RightRail));
    assert_eq!(
        rows.iter()
            .map(|row| (row.address.as_str(), row.label.as_str()))
            .collect::<Vec<_>>(),
        [
            ("tasks", "Tasks"),
            ("toolkit/build", "build"),
            ("toolkit/zz-sentinel", "zz-sentinel"),
        ],
        "today's order: the view, then the channels in creation order, the fixture's sentinel last"
    );
    assert!(
        rows.iter().all(|row| row.ticked && row.loaded),
        "an unset list ticks every standing section"
    );
}

/// The shell's per-rail read for the page (left-rail spec, RT3's
/// shape): the left rail's rows list the left view alone, by its
/// title; the right's list its view and its channels. A rail's
/// rows never cross to the other's list.
#[gpui::test]
fn the_shell_lists_each_rail_s_sections_for_its_own_list(cx: &mut gpui::TestAppContext) {
    fn pairs(rows: &[RailSettingRow]) -> Vec<(&str, &str)> {
        rows.iter()
            .map(|row| (row.address.as_str(), row.label.as_str()))
            .collect()
    }
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let (left, right) = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.rail_setting_rows(PanelSeat::LeftRail),
            shell.rail_setting_rows(PanelSeat::RightRail),
        )
    });
    assert_eq!(pairs(&left), [("notes", "Notes")], "the left rail's row");
    assert_eq!(
        pairs(&right),
        [
            ("tasks", "Tasks"),
            ("toolkit/build", "build"),
            ("toolkit/zz-sentinel", "zz-sentinel"),
        ],
        "the right rail's rows: its view, then its channels"
    );
}

/// The page's rows with the list unset (rail-settings RT3): one
/// row per standing section in page order, each carrying its
/// toggle and its Up and Down; nothing unticked, nothing not
/// loaded, and no empty line.
#[gpui::test]
fn the_side_panel_page_lists_the_rail_s_rows_in_page_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let mut page = side_panel_page_over(&shell, cx);

    page.debug_bounds("settings-rail-list")
        .expect("the list card");
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-row-tasks",
            "settings-rail-row-toolkit/build",
            "settings-rail-row-toolkit/zz-sentinel",
        ],
        "today's order, a row per standing section",
    );
    for hook in [
        "settings-rail-up-tasks",
        "settings-rail-down-tasks",
        "settings-rail-up-toolkit/build",
        "settings-rail-down-toolkit/build",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered no button"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-rail-empty",
            "settings-rail-unticked-tasks",
            "settings-rail-not-loaded-toolkit/build",
        ],
        "an unset list ticks and loads every row",
    );
}

/// A set list on the page (rail-settings RT3): the list's order
/// with a not-loaded row in its place, then the sections the list
/// leaves out, unticked. Each mark stands on its own kind of row
/// alone.
#[gpui::test]
fn a_set_list_marks_its_unticked_and_not_loaded_rows(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections =
                Some(section_list(&["ghost/panel", "toolkit/build"]));
        });
    });
    let mut page = side_panel_page_over(&shell, cx);

    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-row-ghost/panel",
            "settings-rail-row-toolkit/build",
            "settings-rail-row-tasks",
            "settings-rail-row-toolkit/zz-sentinel",
        ],
        "the list's order, then the unlisted sections in the rail's own order",
    );
    for hook in [
        "settings-rail-not-loaded-ghost/panel",
        "settings-rail-unticked-tasks",
        "settings-rail-unticked-toolkit/zz-sentinel",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered nothing"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-rail-empty",
            "settings-rail-unticked-ghost/panel",
            "settings-rail-unticked-toolkit/build",
            "settings-rail-not-loaded-tasks",
            "settings-rail-not-loaded-toolkit/build",
        ],
        "a mark stands on its own kind of row alone",
    );
}

/// Nothing to list (rail-settings RT3): the page says so in one
/// muted line under the switch, and lays no card.
#[gpui::test]
fn the_side_panel_page_says_so_when_no_section_stands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("rail-page-empty");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    let mut page = side_panel_page_over(&shell, cx);

    page.debug_bounds("settings-rail-switch")
        .expect("the switch stands, whatever the list holds");
    page.debug_bounds("settings-rail-empty")
        .expect("the empty line");
    assert_no_hook(&mut page, &["settings-rail-list"], "no card without a row");
}

// --- the walk fixture, verified headlessly (rail-settings RT7) ---

/// The owner's walk fixture: one plugin, `rail-settings-walk`, that
/// activates at startup (a manifest whose `activation` is empty
/// resolves to lazy). It registers the view `tasks` with two rows
/// and opens the channels `build` and `deploy`. Both consts are the
/// walk handoff's files, byte for byte.
const RAIL_SETTINGS_WALK_MANIFEST: &str =
    r#"{ "name": "Rail settings walk", "activation": ["on_startup"] }"#;

const RAIL_SETTINGS_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
\n\
d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
  return { rows = {\n\
    { text = 'ship the review' },\n\
    { text = 'water the plant' },\n\
  } }\n\
end)\n\
\n\
local build = d.output('build')\n\
build:line('compile started')\n\
build:line('compile done')\n\
\n\
local deploy = d.output('deploy')\n\
deploy:line('deploy started')";

/// A Shell over the walk fixture with its load landed whole: both
/// channels open, the registry reported, and the view's answer in.
fn shell_over_rail_settings_walk(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("rail-settings-walk");
    let plugins = dir.0.join("plugins");
    let plugin = plugins.join("rail-settings-walk");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(plugin.join("plugin.json"), RAIL_SETTINGS_WALK_MANIFEST)
        .expect("the manifest writes");
    std::fs::write(plugin.join("plugin.lua"), RAIL_SETTINGS_WALK_SCRIPT)
        .expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "rail-settings-walk", "deploy").is_some()
                && shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the load lands: both channels open and the registry reports"
    );
    // The view's content comes from the host's ask, which the
    // paneless shell has no pump to send.
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "tasks")
        }),
        "the view's answer lands"
    );
    shell
}

/// The walk's rows over the exact files the handoff shows
/// (rail-settings RT7). Row 1: with the list unset the page's rows
/// are today's order, every one ticked. Row 2: its two presses,
/// planned against the fixture's own rows, give the list the row
/// says `config.ron` carries. Row 3's page: a set list puts the
/// not-loaded row first, leaves `deploy` ticked, and `tasks` and
/// `build` unticked. Only the walk shows the painted page, the
/// click through to the file and the rail, the palette's row and
/// the bound chord, and the restart.
#[gpui::test]
fn the_walk_fixture_lists_its_sections_in_today_s_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_rail_settings_walk(cx);

    // Row 1: the list is unset, so the page lists today's order.
    let rows = cx.update(|cx| shell.read(cx).rail_setting_rows(PanelSeat::RightRail));
    assert_eq!(
        rows.iter()
            .map(|row| row.address.as_str())
            .collect::<Vec<_>>(),
        [
            "tasks",
            "rail-settings-walk/build",
            "rail-settings-walk/deploy"
        ],
        "today's order: the view, then the channels in creation order"
    );
    assert!(
        rows.iter().all(|row| row.ticked && row.loaded),
        "with the list unset nothing is hidden and nothing is not loaded"
    );

    // Row 2: untick `tasks`, then press Up on `deploy` against the
    // rows the first press leaves.
    let untick = plan_rail_section_toggle(&rows, "tasks", false)
        .expect("the first press writes the standing list without the row");
    assert_eq!(
        untick,
        section_list(&["rail-settings-walk/build", "rail-settings-walk/deploy"]),
        "the whole standing list, without the unticked row"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(untick);
        });
    });
    let rows = cx.update(|cx| shell.read(cx).rail_setting_rows(PanelSeat::RightRail));
    let after_up = plan_rail_section_move(
        &rows,
        "rail-settings-walk/deploy",
        dropterm::core::settings::ReorderDirection::Up,
    )
    .expect("a ticked row with a ticked row above it moves");
    assert_eq!(
        after_up,
        section_list(&["rail-settings-walk/deploy", "rail-settings-walk/build"]),
        "the list the walk row says config.ron carries"
    );

    // Row 3's page: the list names an id nothing stands behind.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections =
                Some(section_list(&["ghost/panel", "rail-settings-walk/deploy"]));
        });
    });
    let mut page = side_panel_page_over(&shell, cx);
    assert_stacked_in_order(
        &mut page,
        &[
            "settings-rail-row-ghost/panel",
            "settings-rail-row-rail-settings-walk/deploy",
            "settings-rail-row-tasks",
            "settings-rail-row-rail-settings-walk/build",
        ],
        "the list's order, then the unlisted sections in the rail's own order",
    );
    for hook in [
        "settings-rail-not-loaded-ghost/panel",
        "settings-rail-unticked-tasks",
        "settings-rail-unticked-rail-settings-walk/build",
    ] {
        page.debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} rendered nothing"));
    }
    assert_no_hook(
        &mut page,
        &[
            "settings-rail-unticked-rail-settings-walk/deploy",
            "settings-rail-not-loaded-rail-settings-walk/deploy",
        ],
        "`deploy` is ticked and loaded",
    );
}

#[gpui::test]
fn a_nav_click_swaps_the_page_and_writes_nothing(cx: &mut gpui::TestAppContext) {
    // The nav's contract (settings-window SW5): a click swaps the
    // content pane, writes nothing to the config, and keeps an
    // in-flight draft — the buffered state the reopen-fresh rule
    // clears only on close.
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    empty.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            // An in-flight draft the page turn must keep.
            shell.settings.buffer.set_text(
                dropterm::core::settings::TextField::Shell,
                "/bin/tcsh".to_string(),
            );
            cx.notify();
        });
    });
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Appearance,
    );
    let row = settings
        .debug_bounds("settings-nav-profiles")
        .expect("the profiles row rendered");
    settings.simulate_click(row.center(), gpui::Modifiers::default());
    settings.run_until_parked();
    settings.update(|_, cx| {
        let read = shell.read(cx);
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Profiles,
            "the click swapped the page"
        );
        let config = read.config.clone();
        assert_eq!(
            read.settings
                .buffer
                .text(dropterm::core::settings::TextField::Shell, &config),
            "/bin/tcsh",
            "the in-flight draft survived the page turn"
        );
    });
}

// --- the sidebar search (settings-search SS2) ---

/// The SS2 rig: the signal-wire shell, pumped once, and Settings
/// open on `page` in its own window — the shape every search test
/// drives. The third handle is an empty window's, for App-level
/// updates and parking.
fn search_rig(
    cx: &mut gpui::TestAppContext,
    page: dropterm::core::settings::SettingsPage,
) -> (
    Entity<Shell>,
    gpui::VisualTestContext,
    &mut gpui::VisualTestContext,
) {
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let settings = settings_rig_over(&shell, cx, page);
    let cx = cx.add_empty_window();
    (shell, settings, cx)
}

#[gpui::test]
fn an_empty_query_lists_every_page(cx: &mut gpui::TestAppContext) {
    // Acceptance: an empty query shows the search box, every
    // page, and the full page — the window unfiltered.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    assert!(
        settings.debug_bounds("settings-search").is_some(),
        "the search box rendered in the nav's header slot"
    );
    for hook in NAV_PAGE_HOOKS {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} rendered no row"
        );
    }
    for header in [
        "settings-nav-header-terminal",
        "settings-nav-header-profiles-keys",
    ] {
        assert!(
            settings.debug_bounds(header).is_some(),
            "{header} rendered no group header"
        );
    }
    assert!(
        settings.debug_bounds("settings-row-font_name").is_some(),
        "the font row rendered"
    );
    assert!(
        settings.debug_bounds("settings-row-opacity").is_some(),
        "the opacity row rendered"
    );
    // The query is empty, so nothing about the shell's search
    // state moved.
    cx.update(|_, cx| {
        let read = shell.read(cx);
        assert!(read.settings.search.is_empty());
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Appearance
        );
    });
}

#[gpui::test]
fn a_query_narrows_the_nav_and_the_rows(cx: &mut gpui::TestAppContext) {
    // Acceptance: a query leaves only the pages with a match in
    // the nav, under their headers (a header with no visible page
    // hides), and only the matching rows in the content pane.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("font size".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_some(),
        "the matching page stays in the nav"
    );
    assert!(
        settings.debug_bounds("settings-nav-profiles").is_none(),
        "a page without a match leaves the nav"
    );
    assert!(
        settings
            .debug_bounds("settings-nav-header-terminal")
            .is_some(),
        "a header with a visible page stays"
    );
    assert!(
        settings
            .debug_bounds("settings-nav-header-profiles-keys")
            .is_none(),
        "a header with no visible page hides"
    );
    assert!(
        settings.debug_bounds("settings-row-font_size").is_some(),
        "the matching row rendered"
    );
    assert!(
        settings.debug_bounds("settings-row-opacity").is_none(),
        "a row without a match left the pane"
    );
}

#[gpui::test]
fn a_toggle_in_a_filtered_row_writes(cx: &mut gpui::TestAppContext) {
    // Acceptance: a control in a filtered row still writes
    // through the single path — the filtered switch's press lands
    // in the store of the test's own.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Dropdown);
    let store = ScratchDir::new("settings-search-toggle");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    // The switch starts on, so its press is the flip off.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.config.hide_on_focus_loss = true);
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("focus".to_string(), cx);
        });
    });
    cx.run_until_parked();
    let toggle = settings
        .debug_bounds("settings-toggle-hide_on_focus_loss")
        .expect("the filtered toggle rendered");
    settings.simulate_click(toggle.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    let written = dropterm::core::config::store::load::<DropTermConfig>(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
    )
    .expect("the toggle's press persisted the section");
    assert!(
        !written.hide_on_focus_loss,
        "the filtered toggle wrote the flip (the switch started on)"
    );
}

#[gpui::test]
fn no_match_shows_the_empty_state(cx: &mut gpui::TestAppContext) {
    // Acceptance: no match shows a state naming the query and
    // nothing else — no pages, no rows — and the search itself
    // never writes.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("settings-search-no-match");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("zzqqx".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-no-match").is_some(),
        "the empty state rendered"
    );
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_none(),
        "no page lists in the nav"
    );
    assert!(
        settings
            .debug_bounds("settings-nav-header-terminal")
            .is_none(),
        "no header lists either"
    );
    assert!(
        settings.debug_bounds("settings-row-font_name").is_none(),
        "no page row renders behind the state"
    );
    assert!(
        !store
            .0
            .join(dropterm::core::config::store::SETTINGS_FILE)
            .exists(),
        "the search wrote nothing"
    );
}

#[gpui::test]
fn clearing_the_query_restores_the_pages_and_the_selection(cx: &mut gpui::TestAppContext) {
    // Acceptance: clearing restores every page and lands on the
    // page the selection rule names — the page picked during the
    // search, else the page open before it was typed.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    // "tab" matches the Tabs page and the Keybindings page's
    // binding rows; the pick goes to the former, a section page
    // whose full rows carry hooks the assertion can read.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("tab".to_string(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.set_settings_page(dropterm::core::settings::SettingsPage::Tabs, cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_none(),
        "the query still narrows the nav before the clear"
    );
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search(String::new(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-appearance").is_some(),
        "every page is back after the clear"
    );
    assert!(
        settings.debug_bounds("settings-row-new_tab_cwd").is_some(),
        "the picked page's full rows are back after the clear"
    );
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.page,
            dropterm::core::settings::SettingsPage::Tabs,
            "the picked page wins the clear"
        );
    });
    // The origin leg: a query typed and cleared with no pick
    // returns to the page that was open when it started — now the
    // Tabs page itself.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("tab".to_string(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search(String::new(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.page,
            dropterm::core::settings::SettingsPage::Tabs,
            "no pick returns to the origin page"
        );
    });
}

#[gpui::test]
fn the_keybindings_page_under_a_query_hides_its_own_search_box(cx: &mut gpui::TestAppContext) {
    // SS3: under the sidebar's query the Keybindings page answers
    // with its own rows (the predicate its own box uses) and
    // hides its own box — two search boxes on one page would
    // compete. The own text survives untouched and governs again
    // when the global query clears.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Keybindings);
    // The page's own query first: it narrows the page's rows.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_search("select".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-keybind-search").is_some(),
        "the page's own box renders with no global query"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-row-select_all")
            .is_some(),
        "the own query narrows the page's rows"
    );
    // The global query takes the page over: the own box hides,
    // the rows answer the global query.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("copy".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-keybind-search").is_none(),
        "the page's own box hides under the global query"
    );
    assert!(
        settings.debug_bounds("settings-keybind-row-copy").is_some(),
        "the page's rows answer the global query"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-row-select_all")
            .is_none(),
        "a row the global query misses leaves the page"
    );
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).settings.keybind_search,
            "select",
            "the own query text survives the detour"
        );
    });
    // The global query clears: the box returns, the own text
    // governs again.
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search(String::new(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-keybind-search").is_some(),
        "the own box returns when the global query clears"
    );
    assert!(
        settings
            .debug_bounds("settings-keybind-row-select_all")
            .is_some(),
        "the own text governs the rows again"
    );
    assert!(
        settings.debug_bounds("settings-keybind-row-copy").is_none(),
        "a row the own text misses stays hidden"
    );
}

#[gpui::test]
fn escape_clears_the_query_and_leaves_settings_open(cx: &mut gpui::TestAppContext) {
    // SS3 (spec assumption 6): Escape with a non-empty query
    // clears it and Settings stands; with an empty one it goes on
    // to the next layer — the close.
    let (shell, mut settings, cx) =
        search_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_search("font".to_string(), cx);
        });
    });
    cx.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-profiles").is_none(),
        "the query narrowed the nav"
    );
    // Escape's dispatch (the SW7 layering test's shape): the
    // action the keymap's Escape binding fires in the
    // settings-window context — the fixture registers no keymap,
    // so the test binds the same line production's boot does.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    assert!(
        settings.debug_bounds("settings-nav-profiles").is_some(),
        "the clear restored every page"
    );
    cx.update(|_, cx| {
        assert!(
            shell.read(cx).settings.search.is_empty(),
            "Escape cleared the query"
        );
        assert!(
            shell.read(cx).settings.open,
            "Settings stands after the query's Escape"
        );
    });
    // The query is empty now: Escape goes on to the next layer.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    cx.update(|_, cx| {
        assert!(
            !shell.read(cx).settings.open,
            "the empty query's Escape closed Settings"
        );
    });
}

#[test]
fn the_nav_click_writes_nothing() {
    // The nav is navigation (settings-window SW5): its one job is
    // swapping the content pane — the single write path must stay
    // out of its click handler, pinned against the source the way
    // the band chrome's builder is.
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/settings.rs"))
        .expect("the settings source beside the crate root");
    let start = source
        .find("fn nav_column(")
        .expect("the nav's builder beside its doc");
    let body = &source[start
        ..source[start..]
            .find("\n    fn ")
            .map(|at| start + at)
            .expect("the next method closes the builder's slice")];
    assert!(
        !body.contains("write_settings"),
        "the nav click must never write config:\n{body}"
    );
}

#[gpui::test]
fn escape_cancels_a_profile_draft_before_closing(cx: &mut gpui::TestAppContext) {
    // Escape's layering in the window (settings-window SW7): an
    // open profile draft cancels first — the window stands, the
    // draft is gone — and only the next Escape closes, queuing
    // the return.
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    cx.update(|cx| shell.update(cx, Shell::pump));
    // An open draft.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                mode: dropterm::core::settings::ProfileDraftMode::Add,
                name: "half-typed".to_string(),
                command: String::new(),
                cwd: String::new(),
                scheme: None,
                font_size: String::new(),
                scrollback: String::new(),
                plugins: None,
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
                env_rows: Vec::new(),
                errors: Vec::new(),
            });
            cx.notify();
        });
    });
    let mut settings =
        settings_rig_over(&shell, cx, dropterm::core::settings::SettingsPage::Profiles);
    // The first Escape: the draft cancels, Settings stands.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    cx.update(|cx| {
        let read = shell.read(cx);
        assert!(
            read.settings.profile_draft.is_none(),
            "the first Escape canceled the draft"
        );
        assert!(read.settings.open, "Settings stood");
    });
    // The second Escape: Settings closes and nothing rides.
    settings.update(|window, cx| {
        window.dispatch_action(
            Box::new(crate::app_shell::DismissSettings) as Box<dyn gpui::Action>,
            cx,
        );
    });
    settings.run_until_parked();
    cx.update(|cx| {
        let read = shell.read(cx);
        assert!(!read.settings.open, "the second Escape closed");
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the surface stands hidden before the tick"
        );
        assert!(
            read.pane_signals.try_recv().is_err(),
            "the close sent nothing down the wire"
        );
    });
    pump_and_apply(&shell, cx.add_empty_window());
    cx.update(|cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "no return was queued: an idle tick leaves the surface hidden"
        );
    });
}

#[gpui::test]
fn leaving_the_profiles_page_clears_the_draft(cx: &mut gpui::TestAppContext) {
    // Leaving Profiles (settings-window SW7): the draft and any
    // armed delete clear — core's apply_profile_draft_transition
    // finally gains its caller — whatever route swaps the page.
    let ((shell, _verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_, cx| {
        Shell::open_settings(&shell, dropterm::core::settings::SettingsPage::Profiles, cx);
    });
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                mode: dropterm::core::settings::ProfileDraftMode::Add,
                name: "unsaved".to_string(),
                command: String::new(),
                cwd: String::new(),
                scheme: None,
                font_size: String::new(),
                scrollback: String::new(),
                plugins: None,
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
                env_rows: Vec::new(),
                errors: Vec::new(),
            });
            shell.settings.profile_delete_armed = Some(0);
            cx.notify();
        });
    });
    // The nav route out of Profiles.
    cx.update(|_, cx| {
        Shell::open_settings(
            &shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    cx.update(|_, cx| {
        let read = shell.read(cx);
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Appearance
        );
        assert!(
            read.settings.profile_draft.is_none(),
            "the draft cleared on leaving Profiles"
        );
        assert!(
            read.settings.profile_delete_armed.is_none(),
            "the armed delete cleared too"
        );
    });
}

#[gpui::test]
fn the_capture_holds_the_keyboard_in_settings(cx: &mut gpui::TestAppContext) {
    // A capture armed from the popup (settings-window SW7): the
    // capture handle focuses in its window — the pane's claim
    // never reaches across, the popup's key context holds the
    // keyboard while the capture stands.
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    let mut settings = settings_rig_over(
        &shell,
        cx,
        dropterm::core::settings::SettingsPage::Keybindings,
    );
    // Arm a capture through the handler the row drives: the
    // capture handle takes the keyboard inside the window that
    // tracks it.
    settings.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.keybind_capture_start("zoom_in".to_string(), window, cx);
        });
    });
    settings.update(|window, cx| {
        let capture = shell.read(cx).settings_capture_focus.clone();
        assert!(
            capture.is_focused(window),
            "the capture handle holds the keyboard in Settings"
        );
    });
}

// It writes `settings.summon`, Linux's (windows-build, W8).
#[cfg(target_os = "linux")]
#[gpui::test]
fn the_boot_onboarding_check_opens_fresh_and_stays_shut_bound_or_retired(
    cx: &mut gpui::TestAppContext,
) {
    // The boot consultation's arms (onboarding-wizard spec;
    // pinned at the settings-window handoff after the fresh
    // dev-config boot panicked on the old inline shape): nothing
    // bound and nothing settled, the summon page is owed and the
    // wizard opens; each page's flag retires its own page, and
    // nothing opens once every page holds — the walk's later
    // pages are settled in the fixture, so these two arms isolate
    // the summon page's own facts. The check itself must run at
    // App level — the old shape ran `open_onboarding` inside a
    // shell update and panicked on its own snapshot read. The
    // wizard is a popup (onboarding-popup spec, R4): a cold boot
    // that owes a page records it on the shell, and the render
    // mounts it with the terminal's first show, so the arms read
    // the record, not a window count.
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();

    // Fresh: the flow owes, the wizard is recorded on the shell,
    // on the landing page.
    let ((shell, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
        let view = shell
            .read(cx)
            .wizard_view()
            .expect("a fresh config records the wizard on the shell");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::SummonKey),
            "the wizard stands on the landing page"
        );
    });

    // Bound: the key retires the summon page; with the walk's
    // later pages settled too, nothing is owed and nothing is
    // recorded.
    let ((shell2, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.settings.summon.display = vec!["Ctrl+Shift+Q".to_string()];
            shell.config.onboarding_autocomplete_settled = true;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "a bound key records no wizard"
        );
    });

    // Retired: the flag retires the flow too — the arm settles the
    // walk's later pages itself (the third and the fourth) and does
    // not rely on the bound arm's fixture, so a fresh shell here
    // stays green.
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.settings.summon.display = Vec::new();
            shell.config.onboarding_dismissed = true;
            shell.config.onboarding_autocomplete_settled = true;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "a retired flow records no wizard"
        );
    });
}

#[gpui::test]
fn a_cold_boot_lands_on_the_suggestions_page_and_a_rich_boot_opens_nothing(
    cx: &mut gpui::TestAppContext,
) {
    // The boot's two arms for the walk's third page
    // (onboarding-autocomplete criterion 7): with the summon page
    // settled, the extension not askable, the mode `Native`, and
    // the flag false, the suggestions page is owed and the wizard
    // opens on it; the same boot in `Rich` owes nothing — the page
    // is never offered while the mode is already on (R5) — and
    // nothing opens. The record is the read (onboarding-popup R4).
    let ((shell, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
        let view = shell
            .read(cx)
            .wizard_view()
            .expect("a native boot owing only the suggestions page records the wizard");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::Suggestions),
            "the wizard stands on the suggestions page"
        );
    });

    // The same boot in `Rich`: nothing is owed, nothing opens —
    // the suggestions page is satisfied and the plugins page's
    // flag is settled, so no later page is owed either.
    let ((shell2, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            shell.config.input_mode = dropterm::core::config::InputMode::Rich;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "no wizard stands over a rich boot"
        );
    });
}

#[gpui::test]
fn a_cold_boot_lands_on_the_plugins_page_and_a_settled_boot_opens_nothing(
    cx: &mut gpui::TestAppContext,
) {
    // The boot's two arms for the walk's fourth page
    // (onboarding-plugins criterion 6): with the summon page
    // settled, the extension not askable, the suggestions page
    // settled, and the plugins flag false (its default), the
    // plugins page is owed and the wizard opens on it — the
    // upgrading user's path, one more wizard, opening here. The
    // same boot with the flag true owes nothing and nothing opens.
    // The record is the read (onboarding-popup R4).
    let ((shell, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            shell.config.onboarding_autocomplete_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell);
        let view = shell
            .read(cx)
            .wizard_view()
            .expect("a boot owing only the plugins page records the wizard");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::Plugins),
            "the wizard stands on the plugins page"
        );
    });

    // The same boot with the flag true: nothing is owed, nothing
    // opens.
    let ((shell2, ..), cx) = {
        let ((shell, verbs, signals, phase), cx) = shell_with_signal_wire(cx);
        ((shell, verbs, signals, phase), cx)
    };
    cx.update(|_window, cx| {
        shell2.update(cx, |shell, cx| {
            shell.config.onboarding_dismissed = true;
            shell.config.onboarding_autocomplete_settled = true;
            shell.config.onboarding_plugins_settled = true;
            cx.notify();
        });
        crate::app_shell::maybe_open_onboarding_at_boot(cx, &shell2);
        assert!(
            shell2.read(cx).wizard_view().is_none(),
            "no wizard stands over a boot whose plugins page is settled"
        );
    });
}

// The live-opacity fix's model half: the fleet's baseline is the
// booted config's own opacity (not a hard-coded full alpha), the
// tick's apply point consumes a staged pass exactly once and
// records what it landed, and an idle tick retunes nothing. The
// echo half (the watcher's reload staging the pass) needs a real
// config dir — the manual walk's row.
#[gpui::test]
fn an_opacity_edit_stages_one_fleet_retune(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig {
        opacity: 80,
        ..DropTermConfig::default()
    };
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).rendered_opacity,
            80,
            "the booted fleet's baseline is the config's own opacity"
        );
    });

    // The staged pass lands once and records; the staging empties.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.pending_opacity = Some(40));
        shell.update(cx, Shell::apply_pending_opacity);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.rendered_opacity, 40,
            "the pass lands the staged value"
        );
        assert!(
            shell.pending_opacity.is_none(),
            "the pass consumes its staging"
        );
    });

    // An idle tick retunes nothing.
    cx.update(|_, cx| shell.update(cx, Shell::apply_pending_opacity));
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).rendered_opacity,
            40,
            "an idle tick must not retune"
        );
    });
}

// The background hand's wiring pin (pane-background G5): the
// tick's reconcile runs on the same apply point and stages
// nothing — no shell state holds a backdrop; each pane's hand
// rides `set_background`'s own identity check, and an idle pass
// is the same story. The pane-carried pins the chunk names (a
// dead path boots flat, a one-pixel PNG lands straight after
// `boot_pane` with the mode and `show`, an idle reconcile hands
// the same backdrop, a changed image opacity hands a different
// bake, a cleared path hands `None`, two panes under different
// effective opacities hold different bakes) need a real pane —
// this pin keeps the shell-side arms headless, and the pane-side
// halves live with the pane pins that boot one under the
// pump hand-off (pty-gate-harness).
#[gpui::test]
fn a_backdrop_reconcile_rides_the_tick_s_apply_point(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let dir = std::env::temp_dir().join(format!(
        "dropterm-backdrop-reconcile-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create the scratch dir");
    let config = DropTermConfig {
        background_image: Some(dir.join("dead.png")),
        ..DropTermConfig::default()
    };
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });

    // The pass runs against the fleet — here the scaffold's
    // empty one — and stages nothing: no shell state changes,
    // the resolution living in the path-keyed cache alone.
    cx.update(|_, cx| shell.update(cx, Shell::reconcile_backdrops));
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(
            shell.panes.is_empty(),
            "the scaffold's fleet is empty; the pass visited it"
        );
    });
    // Re-running is the same story: the pass is the tick's own
    // idempotent wiring.
    cx.update(|_, cx| shell.update(cx, Shell::reconcile_backdrops));
    std::fs::remove_dir_all(&dir).ok();
}

// The live-font fix's fleet pass, the opacity test's own shape:
// the booted baseline is the config's own `font_name` (the raw
// stored value; resolution happens at the apply), the tick's
// apply point consumes a staged edit exactly once — resolving
// the name once and landing it on the band's font — and an idle
// tick retunes nothing. The panes' own retune is the view test's
// pin (`a_pane_boots_in_the_configured_family_and_a_live_edit_lands`);
// the echo half needs a real config dir — the manual walk's row.
#[gpui::test]
fn a_font_edit_stages_one_fleet_retune(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig::default();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                // The tray drain rides empty in these scaffolds
                // (the quit-decision helper wires a live one).
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // The Lua host rides dormant here: no command is
                // ever sent, so no thread, no scan, no log.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).rendered_font_family,
            config.font_name,
            "the booted fleet's baseline is the config's own font_name"
        );
    });

    // The staged pass lands once — resolving the name (an unheld
    // one falls back) — records it, and retunes the band's font
    // with the panes.
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.pending_font_family = Some("Dropterm Unheld Test Face".to_string());
        });
        shell.update(cx, Shell::apply_pending_font);
    });
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.rendered_font_family, "Dropterm Unheld Test Face",
            "the pass lands the staged value"
        );
        assert!(
            shell.pending_font_family.is_none(),
            "the pass consumes its staging"
        );
        let expected = crate::terminal::host::resolve_family(
            cx.text_system(),
            Some("Dropterm Unheld Test Face"),
        );
        assert_eq!(
            shell.band_font.family.as_ref(),
            expected,
            "the band retunes to the resolved family"
        );
    });

    // An idle tick retunes nothing.
    cx.update(|_, cx| shell.update(cx, Shell::apply_pending_font));
    cx.update(|_, cx| {
        assert!(
            shell.read(cx).pending_font_family.is_none(),
            "an idle tick must not retune"
        );
    });
}

// --- the script-segment shell wiring (status-segments, SG2) ---

/// A per-test scratch dir under the system temp dir, removed
/// best-effort on drop (the lua-host suite's own shape).
struct ScratchDir(std::path::PathBuf);

thread_local! {
    /// The scratch dirs the mount harnesses build their fixtures
    /// in, kept for the test thread's own life. A `ScratchDir`
    /// removes itself on drop, and the interpreter loads a plugin
    /// on its own thread after the mount returns: a dir that was a
    /// harness local was gone before the scan, and the host found
    /// an empty plugins dir and no listener.
    static KEPT_SCRATCH: std::cell::RefCell<Vec<ScratchDir>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Hand a scratch dir to the keeper: it lives as long as the test.
fn keep_scratch(dir: ScratchDir) {
    KEPT_SCRATCH.with(|kept| kept.borrow_mut().push(dir));
}

impl ScratchDir {
    fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-shell-segments-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("create scratch dir");
        Self(path)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A paneless Shell over a chosen plugins dir — the segment
/// wiring's own scaffold (the paste walk's construction minus the
/// window: no pane means no inputs, and the drain/state path
/// needs none).
fn shell_over_plugins(plugins: std::path::PathBuf, cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    shell_over_plugins_with_state(plugins, &absent_panels_state(), cx)
}

/// A `panels.ron` path nothing wrote: the state file's defaults,
/// and never the owner's real file.
fn absent_panels_state() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dropterm-panels-absent-{}.ron", std::process::id()))
}

/// `shell_over_plugins` over a chosen band state file.
fn shell_over_plugins_with_state(
    plugins: std::path::PathBuf,
    panels_state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    shell_over_host(
        dropterm::core::lua_host::LuaHost::new(plugins),
        panels_state,
        cx,
    )
}

/// The rail's painted width follows its memory (rail-resize
/// spec): the seat box lays at the container's width, the scroll
/// container fills it, and both rails' selectors read their
/// bounds. The right rail gained its selector with the drag.
#[gpui::test]
fn the_rails_painted_width_follows_its_memory(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_host(
        dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
        &absent_panels_state(),
        cx,
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            if let PanelContainer::Edge(rail) = &mut shell.rail {
                rail.resize(400);
            }
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let rail = visual
        .debug_bounds("panel-rail")
        .expect("the right rail painted");
    let width = rail.size.width.as_f32();
    assert!(
        (width - 400.0).abs() <= 2.0,
        "the painted rail stands at the memory's width: {rail:?}"
    );
}

/// A restart builds the rail from its key (rail-resize spec):
/// the constructor reads the config's width, and a floor-clamped
/// hand edit still lands through the container's own clamp.
#[test]
fn the_rails_are_born_at_the_config_width() {
    let (_, rail, _) = plugin_surfaces(320);
    assert_eq!(
        rail.rail().map(|(_, width)| width),
        Some(320.0),
        "the right rail at the config's width"
    );
    let (_, rail, _) = plugin_surfaces(1);
    assert_eq!(
        rail.rail().map(|(_, width)| width),
        Some(160.0),
        "the floor holds at birth"
    );
}

/// A Shell over the host `boot` builds (panel-bands): the dir's
/// host carrying the binary's embedded plugins, which every load
/// puts first.
fn shell_over_the_boot_host(
    plugins: std::path::PathBuf,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    shell_over_host(
        dropterm::core::lua_host::LuaHost::with_embedded(
            plugins,
            dropterm::core::plugins_manifest::core_plugins(),
        ),
        &absent_panels_state(),
        cx,
    )
}

/// A paneless Shell over a chosen host and band state file — the
/// scaffold every shell pin builds on.
fn shell_over_host(
    lua_host: dropterm::core::lua_host::LuaHost,
    panels_state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let config = DropTermConfig::default();
    cx.update(|cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tab_bar::TabList::default(),
                HashMap::new(),
                config.clone(),
                signals_tx,
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                lua_host,
                std::sync::mpsc::channel::<()>().1,
                panels_state,
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    })
}

/// A plugin dir whose one plugin's manifest declares the `bands`
/// array `bands`, and nothing else.
fn declare_bands(dir: &ScratchDir, bands: &str) {
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        format!(r#"{{ "bands": [{bands}] }}"#),
    )
    .expect("the manifest");
}

/// The bands the shell lays for a shown drop-down with every
/// view's answer landed, at `anchor`: `(id, edge, height)`, read
/// through the shell's own stand rule, the strip band's included.
fn standing_bands(shell: &Shell, anchor: Edge) -> Vec<(String, crate::panels::BandEdge, u32)> {
    shell
        .standing(anchor)
        .into_iter()
        .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
        .collect()
}

/// The scan's bands the set holds, hidden ones left out, as
/// `(id, edge, height)`: what a file or a rescan made of the
/// declarations, whatever stands. The strip band, the set's own,
/// is left out: it has its own pins.
fn held_bands(shell: &Shell) -> Vec<(String, crate::panels::BandEdge, u32)> {
    shell
        .bands
        .standing(Edge::Top, |id| {
            id != dropterm::core::plugins_manifest::SHELL_BAND_ID
        })
        .into_iter()
        .map(|(band, edge)| (band.id.clone(), edge, band.height_px))
        .collect()
}

/// The shell reads its bands from the path it was given
/// (panel-bands): the manifest's declarations merged with the
/// remembered state, a declared band with no entry at its
/// defaults.
#[gpui::test]
fn the_shell_reads_its_bands_from_the_path_it_was_given(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("bands-state");
    declare_bands(
        &dir,
        r#"{ "id": "build", "edge": "top" }, { "id": "chips" }"#,
    );
    let (plugins, state) = (dir.0.join("plugins"), dir.0.join("panels.ron"));
    std::fs::write(
        &state,
        crate::panels::PanelsFile {
            version: crate::panels::PANELS_VERSION,
            panels: std::collections::BTreeMap::new(),
            bands: std::collections::BTreeMap::from([(
                "chips".to_owned(),
                crate::panels::BandState {
                    edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                    hidden: false,
                    height_px: 40,
                },
            )]),
        }
        .encode(),
    )
    .expect("the state file");
    keep_scratch(dir);
    let shell = shell_over_plugins_with_state(plugins, &state, cx);
    let standing = cx.update(|cx| held_bands(shell.read(cx)));
    assert_eq!(
        standing
            .iter()
            .map(|(id, edge, height)| (id.as_str(), *edge, *height))
            .collect::<Vec<_>>(),
        [
            ("build", crate::panels::BandEdge::Top, 28),
            ("chips", crate::panels::BandEdge::Top, 40),
        ],
        "`build` at its declared edge and default height, `chips` as its entry remembers it"
    );
}

/// A rescan re-declares the bands from the fresh scan
/// (panel-bands): a band still declared keeps its state, one that
/// left goes, and a new one starts at its defaults.
#[gpui::test]
fn a_rescan_redeclares_the_bands_from_the_fresh_scan(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("bands-rescan");
    declare_bands(&dir, r#"{ "id": "build" }, { "id": "chips" }"#);
    let (plugins, state) = (dir.0.join("plugins"), dir.0.join("panels.ron"));
    std::fs::write(
        &state,
        crate::panels::PanelsFile {
            version: crate::panels::PANELS_VERSION,
            panels: std::collections::BTreeMap::new(),
            bands: std::collections::BTreeMap::from([(
                "chips".to_owned(),
                crate::panels::BandState {
                    edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
                    hidden: false,
                    height_px: 40,
                },
            )]),
        }
        .encode(),
    )
    .expect("the state file");
    keep_scratch(dir);
    let shell = shell_over_plugins_with_state(plugins.clone(), &state, cx);

    let manifest = plugins.join("toolkit").join("plugin.json");
    std::fs::write(
        &manifest,
        r#"{ "bands": [{ "id": "logs", "edge": "bottom" }, { "id": "chips" }] }"#,
    )
    .expect("the edited manifest");
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    let standing = cx.update(|cx| held_bands(shell.read(cx)));
    assert_eq!(
        standing
            .iter()
            .map(|(id, edge, height)| (id.as_str(), *edge, *height))
            .collect::<Vec<_>>(),
        [
            ("logs", crate::panels::BandEdge::Bottom, 28),
            ("chips", crate::panels::BandEdge::Top, 40),
        ],
        "`build` left, `logs` is new, and `chips` kept what the file remembered"
    );
}

/// With bands declared and remembered, the column is a bandless
/// shell's while no view is seated in a band (panel-bands): a
/// band nothing sits in lays nothing and costs no height.
#[gpui::test]
fn the_column_is_a_bandless_shells_while_no_view_is_seated_in_a_band(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let plain_dir = ScratchDir::new("bands-column-plain");
    let plain = shell_over_plugins(plain_dir.0.join("plugins"), cx);
    keep_scratch(plain_dir);
    let banded_dir = ScratchDir::new("bands-column-banded");
    declare_bands(
        &banded_dir,
        r#"{ "id": "chips" }, { "id": "build", "edge": "top" }"#,
    );
    let banded = shell_over_plugins(banded_dir.0.join("plugins"), cx);
    keep_scratch(banded_dir);
    let mut plain_visual = draw_rail_probe(&plain, cx);
    let mut banded_visual = draw_rail_probe(&banded, cx);
    for selector in ["probe-root", "probe-column"] {
        assert_eq!(
            banded_visual.debug_bounds(selector),
            plain_visual.debug_bounds(selector),
            "{selector}"
        );
    }
}

/// A Shell over one plugin that declares the band `build` and
/// seats a view in it beside two rail views, drained until every
/// view's answer lands: the ask names the band's view too.
fn shell_with_a_band_seated_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("band-seat");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "build" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "d.panel_view('rail', { container = 'right-rail', title = 'Rail' }, function()",
        "  return { rows = { { text = 'in the rail' } } }",
        "end)",
        "d.panel_view('other', { container = 'right-rail', title = 'Other' }, function()",
        "  return { rows = { { text = 'also in the rail' } } }",
        "end)",
        "d.panel_view('inband', { container = 'build', title = 'In band' }, function()",
        "  return { rows = { { text = 'in the band' } } }",
        "end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 3),
        "the registry's report lands: three views, the band's among them"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            ["rail", "other", "inband"]
                .iter()
                .all(|id| shell.panel_rail.has_content(id))
        }),
        "every view answers the ask, the band's too"
    );
    shell
}

/// A view seated in a band is still asked, and is the rail's in no
/// way (panel-bands): it paints no rail section, stands in no Side
/// panel page row, and no gap line names it.
#[gpui::test]
fn a_band_seated_view_is_still_asked_and_is_never_the_rails(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_band_seated_view(cx);
    let asked = cx.update(|cx| shell.read(cx).panel_rail.due_views());
    assert_eq!(
        asked,
        ["rail", "other", "inband"],
        "the ask names every view, one trip for all"
    );
    let mut visual = rail_on(&shell, cx);
    assert!(
        visual.debug_bounds("panel-view-rail").is_some(),
        "a rail view paints its section"
    );
    assert!(
        visual.debug_bounds("panel-view-inband").is_none(),
        "a band view paints no rail section"
    );
    let rows: Vec<String> = cx.update(|cx| {
        shell
            .read(cx)
            .rail_setting_rows(PanelSeat::RightRail)
            .into_iter()
            .map(|row| row.address)
            .collect()
    });
    assert_eq!(
        rows,
        ["rail", "other", "toolkit/zz-sentinel"],
        "the page lists the rail's views and its channel, and the band's view never"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["rail"]));
            assert_eq!(
                shell.note_rail_sections(),
                ["dropterm: plugins: rail sections standing but not listed: \
                         [\"other\", \"toolkit/zz-sentinel\"]"],
                "the gap line names the rail view left out, and the band's view never"
            );
        });
    });
}

// --- the left rail's two gap lines (left-rail spec) ---

/// Nothing is said for the left rail before the registry's first
/// report (left-rail spec): the left memo latches on the report
/// the right's does, and a set left list is silent until then.
#[gpui::test]
fn nothing_is_said_for_the_left_rail_before_the_registry_reports(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_views_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = Some(section_list(&["ghost"]));
            assert!(
                shell.panel_views.is_empty(),
                "the registry has not reported"
            );
            assert!(
                shell.note_left_rail_sections().is_empty(),
                "no line before the registry's first report"
            );
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "notes")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "the report latched, and the gaps are news"
                );
            });
        });
}

/// A listed left id nothing stands behind costs the left line once,
/// and a standing left view the list leaves out costs its line
/// beside it (left-rail spec): both on the first evaluation, in
/// that order, and neither again.
#[gpui::test]
fn a_listed_left_id_nothing_stands_behind_costs_the_left_line_once(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.left_rail_sections = Some(section_list(&["ghost"]));
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "the not standing line, then the not listed line"
                );
                assert!(
                    shell.note_left_rail_sections().is_empty(),
                    "the next evaluation is quiet"
                );
            });
        });
}

/// The two rails' lines name their own sections (left-rail spec):
/// with both lists set, each rail's lines name its own views and
/// channels alone, and the right's are RS3's, byte-identical.
#[gpui::test]
fn the_two_rails_lines_name_their_own_sections(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["toolkit/build", "ghost-right"]));
                shell.config.left_rail_sections = Some(section_list(&["ghost-left"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost-right\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the right's lines: its view, its channels, its ghost, and never the left view"
                );
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost-left\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "the left's lines: its view and its ghost, and never a right view or a channel"
                );
            });
        });
}

/// The left lines are said whatever the left gate says (left-rail
/// spec): the gate off and a set left list still say the lines once.
#[gpui::test]
fn the_left_lines_are_said_whatever_the_left_gate_says(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(!shell.config.left_rail_enabled, "the gate stands off");
                shell.config.left_rail_sections = Some(section_list(&["ghost"]));
                assert_eq!(
                    shell.note_left_rail_sections(),
                    [
                        "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
                    ],
                    "said with the gate off"
                );
                assert!(
                    shell.note_left_rail_sections().is_empty(),
                    "and once"
                );
            });
        });
}

// --- the ask's two inputs in the shell (panel-bands, PB5) ---

/// A Shell over one plugin that declares the band `chips`, seats
/// in it a view answering the mirror's `scrolled_back`, counts
/// the asks in a rail view, and opens a channel on each `wake`;
/// drained to the registry's report, the first ask the test's.
fn shell_over_a_mirror_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("mirror-view");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "local asks = 0",
        "d.panel_view('chips', { container = 'chips', title = 'Chips' }, function(ctx)",
        "  return { rows = { { text = 'scrolled ' .. tostring(ctx.scrolled_back) } } }",
        "end)",
        "d.panel_view('rail', { container = 'right-rail', title = 'Rail' }, function()",
        "  asks = asks + 1",
        "  return { rows = { { text = 'ask ' .. asks } } }",
        "end)",
        "d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 2),
        "the registry's report lands: two views"
    );
    shell
}

/// The drop-down shown, the way the tick finds a real show: the
/// machine reads Shown and the show detector runs, which arms one
/// ask (panel-bands).
fn show_the_surface(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.machine.state =
                SurfaceState::Shown(dropterm::core::intent::SurfaceHandle::next());
            shell.clear_activity_on_show(cx);
        });
    });
}

/// A view's last text row, as `last_text_row` reads the `search`
/// view's.
fn view_text(shell: &Shell, view: &str) -> Option<String> {
    let laid = shell
        .panel_rail
        .sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let section = laid.iter().find(|section| section.id == view)?;
    Some(laid_text_row(section.rows.last()?).runs[0].text.clone())
}

/// The ask carries the mirror the shell holds (panel-bands): a
/// band view's answer reads it, a rail view's does not, and a
/// refresh with no pane empties it.
#[gpui::test]
fn the_ask_carries_the_mirror_the_shell_holds(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_mirror_view(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.status_mirror = serde_json::json!({ "scrolled_back": 7 });
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_rail.has_content("chips") && shell.panel_rail.has_content("rail")
        }),
        "both views answer the ask"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            view_text(shell, "chips").as_deref(),
            Some("scrolled 7"),
            "the band view reads the mirror"
        );
        assert_eq!(view_text(shell, "rail").as_deref(), Some("ask 1"));
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).status_mirror,
            serde_json::Value::Null,
            "no pane, no facts: the mirror empties"
        );
    });
}

/// While the drop-down is hidden a pull asks nothing, and the
/// hidden-to-shown turn arms one ask, which spends (panel-bands
/// ruling 20).
#[gpui::test]
fn hidden_a_pull_asks_nothing_and_the_show_arms_one_ask(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_mirror_view(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            view_text(shell, "rail").as_deref() == Some("ask 1")
        }),
        "the boot ask lands"
    );

    // Hidden: the pull in front of the wake sends no ask, so the
    // serial host serves the wake with the counter unmoved.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            shell.panel_ask_tick();
        });
    });
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "toolkit", "woke-1"
        )),
        "the wake behind the pull is served"
    );
    cx.update(|cx| {
        assert_eq!(
            view_text(shell.read(cx), "rail").as_deref(),
            Some("ask 1"),
            "hidden, the pull asked nothing"
        );
    });

    // The show: one ask, and then no second.
    show_the_surface(&shell, cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            view_text(shell, "rail").as_deref() == Some("ask 2")
        }),
        "the show's ask lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    wake_the_host(&shell, cx, 2);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "toolkit", "woke-2"
        )),
        "the wake behind the spent ask is served"
    );
    cx.update(|cx| {
        assert_eq!(
            view_text(shell.read(cx), "rail").as_deref(),
            Some("ask 2"),
            "the show armed one ask, and it spent"
        );
    });
}

// --- the band in the shell (panel-bands, PB6) ---

/// A Shell over one plugin that declares the band `chips` and
/// seats in it the view `chips`, whose answer's rows are `rows`
/// and a text row naming the chip presses its handler has seen;
/// beside the `neighbor`, which names every `slot-event` it
/// hears. Drained until the view's answer lands, the surface
/// shown.
/// `shell_over_a_chipped_band` over a chosen band state file.
fn shell_over_a_chipped_band_at(
    cx: &mut gpui::TestAppContext,
    rows: &str,
    state: &std::path::Path,
) -> Entity<Shell> {
    let dir = ScratchDir::new("chipped-band");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "local seen = {}",
        "d.on('slot-event', function(p)",
        "  if p.kind == 'chip:press' then seen[#seen + 1] = p.element_id end",
        "end)",
        "d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)",
        "d.panel_view('chips', { container = 'chips', title = 'Chips' }, function()",
        "  return { rows = {",
        rows,
        "    { text = 'saw ' .. table.concat(seen, ',') },",
        "  } }",
        "end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let neighbor = dir.0.join("plugins").join("neighbor");
    std::fs::create_dir_all(&neighbor).expect("the neighbor dir");
    std::fs::write(
        neighbor.join("plugin.lua"),
        concat!(
            "local d = require('dropterm')\n",
            "d.on('slot-event', function(p)\n",
            "  d.output('neighbor-saw-' .. string.gsub(p.kind, ':', '-'))\n",
            "end)"
        ),
    )
    .expect("the neighbor");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), state, cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| !shell.panel_views.is_empty()),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("chips")),
        "the view's answer lands"
    );
    show_the_surface(&shell, cx);
    shell
}

fn shell_over_a_chipped_band(cx: &mut gpui::TestAppContext, rows: &str) -> Entity<Shell> {
    shell_over_a_chipped_band_at(cx, rows, &absent_panels_state())
}

/// The three chips the pins click: a copy, an action, and a
/// plain press.
const THREE_CHIPS: &str = "    { chip = 'cwd', text = '~/src', copy = '/home/u/src', tip = 'Click to copy the path' },\n    \
         { chip = 'jump', text = '↑ 12', action = 'scroll_to_bottom' },\n    \
         { chip = 'state', text = 'idle', tip = 'Click to tell the plugin' },";

/// Three press chips too wide for a 150 px column.
const WIDE_PRESS_CHIPS: &str = "    { chip = 'alpha', text = 'aaaaaaaaaaaaaaaaaaaa' },\n    \
         { chip = 'bravo', text = 'bbbbbbbbbbbbbbbbbbbb' },\n    \
         { chip = 'charlie', text = 'cccccccccccccccccccc' },";

/// The shell's standing bands painted as a root, in a column of
/// an optional fixed width: the headless render proof for a band,
/// since the real column needs a live pane.
struct BandProbe {
    shell: Entity<Shell>,
    column: Option<f32>,
}

impl gpui::Render for BandProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bands = self
            .shell
            .update(cx, |shell, cx| shell.standing_bands(None, cx));
        let column = div()
            .size_full()
            .debug_selector(|| "probe-column".to_owned())
            .children(bands.into_iter().map(|(_, band)| band));
        let column: gpui::AnyElement = match self.column {
            Some(width) => div().w(px(width)).child(column).into_any_element(),
            None => column.into_any_element(),
        };
        div()
            .size_full()
            .debug_selector(|| "probe-root".to_owned())
            .child(column)
    }
}

/// Open a band probe over the shell and paint two frames: the
/// first records each band's laid width, the second fits against it.
fn draw_band_probe(
    shell: &Entity<Shell>,
    column: Option<f32>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let probe = cx.update(|cx| {
        cx.new(|_| BandProbe {
            shell: shell.clone(),
            column,
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(800.), px(80.)),
                })),
                ..Default::default()
            },
            |_window, _cx| probe.clone(),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    draw_a_frame(&mut visual);
    visual
}

/// Click a painted element's center.
fn click_selector(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    visual.simulate_click(bounds.center(), gpui::Modifiers::default());
    visual.run_until_parked();
}

/// Ask the views again through the tick, as the pump would on a
/// shown surface.
fn re_ask(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            shell.panel_ask_tick();
        });
    });
}

/// The view's own account of the chip presses it has seen, read
/// after the wake `n` behind the re-ask is served.
fn saw_after(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) -> String {
    re_ask(shell, cx);
    wake_the_host(shell, cx, n);
    assert!(
        drain_until(cx, shell, |shell| channel_stands(
            shell,
            "toolkit",
            &format!("woke-{n}")
        )),
        "the wake behind the ask is served"
    );
    cx.update(|cx| view_text(shell.read(cx), "chips").expect("the view answers"))
}

/// A band's chips lay in registration order under their own
/// selectors, inside the band at its default height (panel-bands).
#[gpui::test]
fn a_bands_chips_lay_in_registration_order_under_their_own_selectors(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let mut visual = draw_band_probe(&shell, None, cx);
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    assert_eq!(band.size.height, px(28.0), "one row at the default height");
    let chips = [
        "band-chip-chips-cwd",
        "band-chip-chips-jump",
        "band-chip-chips-state",
    ]
    .map(|selector| {
        let bounds = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"));
        assert!(
            bounds.origin.x >= band.origin.x
                && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width
                && bounds.origin.y >= band.origin.y
                && bounds.origin.y + bounds.size.height <= band.origin.y + band.size.height,
            "{selector} paints inside the band: {bounds:?} in {band:?}"
        );
        bounds
    });
    assert!(
        chips[0].origin.x < chips[1].origin.x && chips[1].origin.x < chips[2].origin.x,
        "registration order, left to right"
    );
}

/// A `copy` chip's click writes the clipboard and flashes the
/// chip; an `action` chip's click copies nothing; neither sends
/// anything to Lua (panel-bands decision 7).
#[gpui::test]
fn a_copy_chip_click_writes_the_clipboard_and_an_action_chip_sends_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "band-chip-chips-cwd");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("/home/u/src".to_owned()),
        "the copy chip wrote its value"
    );
    let flashing = |cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            shell
                .read(cx)
                .chip_copied
                .as_ref()
                .map(|(key, _)| (key.seat.clone(), key.chip.clone()))
        })
    };
    assert_eq!(
        flashing(cx),
        Some((ChipSeat::View("chips".to_owned()), "cwd".to_owned())),
        "the chip flashes"
    );
    // The flashing chip still lays, its `✓` measured in the fit.
    draw_a_frame(&mut visual);
    assert!(visual.debug_bounds("band-chip-chips-cwd").is_some());

    click_selector(&mut visual, "band-chip-chips-jump");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("/home/u/src".to_owned()),
        "the action chip copied nothing"
    );
    assert_eq!(
        saw_after(&shell, cx, 1),
        "saw ",
        "neither click reached Lua"
    );
    cx.update(|cx| {
        assert!(
            output_seats(shell.read(cx))
                .iter()
                .all(|(_, name)| !name.starts_with("neighbor-saw")),
            "the neighbor heard nothing: {:?}",
            output_seats(shell.read(cx))
        );
    });
}

/// A chip with neither `copy` nor `action` reaches its view's
/// owning plugin alone (panel-bands decision 7): the owner's
/// handler sees `chip:press`, the neighbor hears nothing.
#[gpui::test]
fn a_press_chip_click_reaches_the_owner_alone(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "band-chip-chips-state");
    assert_eq!(
        saw_after(&shell, cx, 1),
        "saw state",
        "the owner saw the press"
    );
    cx.update(|cx| {
        assert!(
            output_seats(shell.read(cx))
                .iter()
                .all(|(_, name)| !name.starts_with("neighbor-saw")),
            "the neighbor heard nothing: {:?}",
            output_seats(shell.read(cx))
        );
    });
}

/// With the column narrower than the window, the shape the side
/// rail gives, the band fits against its own laid width: the chips
/// past what one row holds wrap onto a further row inside the
/// band, the first ends inside the band, and a click lands on the
/// chip under the pointer (the spec's success criterion 12).
#[gpui::test]
fn a_narrow_column_fits_the_band_to_its_own_width_and_a_click_lands_on_the_chip_under_the_pointer(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, WIDE_PRESS_CHIPS);
    let mut visual = draw_band_probe(&shell, Some(150.0), cx);
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    assert_eq!(
        band.size.width,
        px(150.0),
        "the band is its column's width, not the window's"
    );
    let bravo = visual
        .debug_bounds("band-chip-chips-bravo")
        .expect("the chips past one row wrap onto a further one");
    assert!(
        bravo.origin.y >= px(28.0) && bravo.origin.y < band.origin.y + band.size.height,
        "on a further row, inside the band: {bravo:?} in {band:?}"
    );
    let alpha = visual
        .debug_bounds("band-chip-chips-alpha")
        .expect("the first chip elides into the row");
    assert!(
        alpha.origin.x + alpha.size.width <= band.origin.x + band.size.width,
        "the last chip ends inside the band: {alpha:?} in {band:?}"
    );
    click_selector(&mut visual, "band-chip-chips-alpha");
    assert_eq!(
        saw_after(&shell, cx, 1),
        "saw alpha",
        "the click landed on the chip under the pointer"
    );
}

// --- the boot in every session (panel-bands, PB7) ---

/// A plugins dir no test creates.
fn absent_plugins_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dropterm-plugins-absent-{}", std::process::id()))
}

/// The core chips' selectors, in the script's order. The activity
/// chip stands only on a missed-activity mark.
const CORE_CHIP_SELECTORS: [&str; 6] = [
    "band-chip-process-process",
    "band-chip-cwd-cwd",
    "band-chip-branch-branch",
    "band-chip-command-command",
    "band-chip-scrolled-scrolled",
    "band-chip-clock-clock",
];

/// Over the host `boot` builds: the core views report, and the
/// chips answer one ask carrying a mirror a live pane would
/// gather (the paneless probe has none).
fn shell_over_the_reported_core_views(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let shell = shell_over_the_boot_host(absent_plugins_dir(), cx);
    wake_the_host(&shell, cx, 0);
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 8),
        "the core views report"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.status_mirror = serde_json::json!({
                "shell": "/bin/bash",
                "home": "/home/u",
                "hostname": "box",
                "cwd": "/home/u/src/proj",
                "branch": "main",
                "clock": "12:30",
                "foreground": "cargo",
                "running_elapsed": 161.0,
                "scrolled_back": 12,
                "missed_activity": false,
            });
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            ["process", "cwd", "branch", "command", "scrolled", "clock"]
                .iter()
                .all(|id| shell.panel_rail.has_content(id))
        }),
        "the chips answer off the mirror"
    );
    shell
}

/// Every session stands the bus and merges the embedded plugin
/// into the boot scan, with no plugins dir at all. Construction
/// still spawns nothing; the first pump's startup mark is the work
/// item that loads the core plugin; and hidden, the boot ask lands
/// its chips (panel-bands rulings 17, 18, and 20).
#[gpui::test]
fn every_session_stands_the_bus_sends_the_startup_mark_and_asks_once_while_hidden(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_the_boot_host(absent_plugins_dir(), cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell.lua_bus.is_some(),
            "the bus stands with no plugins dir"
        );
        assert!(!shell.startup_marked, "the mark waits for the first pump");
        let ids: Vec<&str> = shell
            .plugin_manifests
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["core-chips", "core-labels", "core-links"],
            "the boot scan merges the embedded plugins"
        );
        assert!(
            !shell.lua_host.spawned(),
            "still lazy: construction spawns nothing"
        );
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pump(cx);
        });
    });
    assert!(
        cx.update(|cx| shell.read(cx).startup_marked),
        "the first pump sent the mark"
    );
    assert!(
        cx.update(|cx| shell.read(cx).lua_host.spawned()),
        "the mark is the host's first work item"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 8),
        "the core views report"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("process")),
        "hidden, the boot ask lands the chips"
    );
}

/// A first launch, headless (panel-bands, the spec's success
/// criterion 2): over the boot host the chips band stands at the
/// free edge with the core chips under their own selectors in the
/// script's order, the strip band stands beside it at one tab
/// with its row and corner, the activity chip is absent without a
/// mark, and a fresh tab reads `Terminal 1`.
#[gpui::test]
fn the_chips_band_stands_at_the_free_edge_with_the_core_chips(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_the_reported_core_views(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
        });
    });
    let standing: Vec<(String, crate::panels::BandEdge)> = cx
        .update(|cx| standing_bands(shell.read(cx), Edge::Top))
        .into_iter()
        .map(|(id, edge, _)| (id, edge))
        .collect();
    assert_eq!(
        standing,
        [
            ("tab-strip".to_owned(), crate::panels::BandEdge::Bottom),
            ("chips".to_owned(), crate::panels::BandEdge::Bottom)
        ],
        "the free edge of a top-anchored drawer, the strip beside the chips at one tab"
    );
    assert_eq!(
        cx.update(|cx| { shell.read(cx).tabs.records()[0].title.clone() }),
        "Terminal 1",
        "a tab no plugin has named"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "tab-row-0",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "one tab: the strip band, its row, and its corner paint: {selector}"
        );
    }
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    let mut right_edge = band.origin.x;
    for selector in CORE_CHIP_SELECTORS {
        let bounds = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted"));
        assert!(
            bounds.origin.x >= right_edge
                && bounds.origin.x + bounds.size.width <= band.origin.x + band.size.width,
            "{selector} follows the last and ends inside the band: {bounds:?} in {band:?}"
        );
        right_edge = bounds.origin.x + bounds.size.width;
    }
    assert!(
        visual.debug_bounds("band-chip-activity-activity").is_none(),
        "no mark, no activity chip"
    );
}

/// `boot` builds the app's host through the embedded constructor,
/// and nothing else in production does (panel-bands decision 11).
#[test]
fn boot_builds_its_host_with_the_embedded_list() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    assert_eq!(
        production.matches("LuaHost::with_embedded(").count(),
        1,
        "one construction, and it is boot's"
    );
    let boot = production
        .split("pub(crate) fn boot(")
        .nth(1)
        .expect("boot stands")
        .split("\n}\n")
        .next()
        .expect("boot's body");
    assert!(
        boot.contains("LuaHost::with_embedded(")
            && boot.contains("config_dir.join(\"plugins\")")
            && boot.contains("dropterm::core::plugins_manifest::core_plugins()"),
        "boot builds the host over the dir and the binary's plugins"
    );
    assert!(!boot.contains("LuaHost::new("), "never over the dir alone");
}

/// The tick pumps the band state file's pending write, on the
/// session save's own apply point: no test calls `boot`, and a
/// tick without it would leave every change to a band unwritten.
#[test]
fn the_tick_pumps_the_band_state_file_s_write() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let call = "shell.update(cx, |shell, _| shell.pump_panels_save());";
    assert_eq!(
        production.matches(call).count(),
        1,
        "one call, and it is the tick's"
    );
    let boot = production
        .split("pub(crate) fn boot(")
        .nth(1)
        .expect("boot stands")
        .split("\n}\n")
        .next()
        .expect("boot's body");
    let session = "shell.update(cx, Shell::pump_session_save);";
    let session_end = boot.find(session).expect("the session save's pump") + session.len();
    let call_at = boot.find(call).expect("the band state file's");
    let between = &boot[session_end..call_at];
    assert!(
        between
            .lines()
            .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//")),
        "right after the session save's pump, comments alone between: {between:?}"
    );
}

// --- a profile scopes its plugins: the scope map (profile-plugin-scope P2) ---

use dropterm::core::profile::Profile;

/// `["git"]` as a plugin set.
fn git_only() -> std::collections::BTreeSet<String> {
    ["git".to_owned()].into_iter().collect()
}

/// A profile running `command` that lets only `plugins` reach its
/// tabs; none listed, every plugin.
fn plugin_profile(name: &str, command: &str, plugins: &[&str]) -> Profile {
    Profile {
        name: name.to_owned(),
        command: command.to_owned(),
        plugins: (!plugins.is_empty()).then(|| plugins.iter().map(|id| (*id).to_owned()).collect()),
        ..sh_profile()
    }
}

/// A paneless Shell over two profiles, `ssh` letting only `git`
/// reach its tabs and `top` every plugin, with three tabs: the
/// first under `ssh`, the second plain, the third under `top`.
fn shell_with_a_scoped_tab(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![
                plugin_profile("ssh", "ssh web-prod", &["git"]),
                plugin_profile("top", "htop", &[]),
            ];
            for profile in [Some("ssh"), None, Some("top")] {
                let id = shell.tabs.spawn(false);
                shell
                    .tabs
                    .note_spawn_facts(id, profile.map(str::to_owned), false);
            }
        });
    });
    shell
}

/// A scratch store whose `profiles.ron` carries `profiles`, the
/// store an echo reads.
fn store_with_profiles(tag: &str, profiles: Vec<Profile>) -> ScratchDir {
    let store = ScratchDir::new(tag);
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::PROFILES_FILE),
        &dropterm::core::config::ProfilesSection {
            profiles,
            default_profile: None,
        },
    )
    .expect("the fixture writes the profiles section");
    store
}

/// One config echo off `store`, the tick's own call.
fn echo_the_store(shell: &Entity<Shell>, store: &ScratchDir, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });
}

/// The map the shell last pushed to the host.
fn pushed_scopes(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> TabScopes {
    cx.update(|cx| shell.read(cx).tab_scopes_pushed.clone())
}

/// Whether anything has crossed to the host so far: `send` spawns
/// a dormant host, so a host still dormant received nothing.
fn host_still_dormant(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> bool {
    !cx.update(|cx| shell.read(cx).lua_host.spawned())
}

/// The scope map holds a tab only under a scoped profile: the
/// `ssh` tab stands with its plugin alone, and the plain tab and
/// the `top` tab (every plugin) stay out of it.
#[gpui::test]
fn the_scope_map_holds_only_scoped_tabs(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-map");
    cx.update(|cx| {
        let shell = shell.read(cx);
        let [ssh, plain, top] = std::array::from_fn(|index| shell.tabs.records()[index].id);
        assert_eq!(shell.tab_scope(Some(ssh)), PluginScope::Only(git_only()));
        assert_eq!(shell.tab_scope(Some(plain)), PluginScope::Every);
        assert_eq!(shell.tab_scope(Some(top)), PluginScope::Every);
        assert_eq!(
            shell.tab_scopes(),
            TabScopes::from([(ssh.0, git_only())]),
            "the scoped tab alone stands in the map"
        );
    });
}

/// The push sends the map when it changes and nothing when it
/// does not: an unscoped fleet never spawns the host, a scoped
/// tab's map crosses whole, a tab leaving its scope (closed, or
/// respawned under another profile) empties what crosses next,
/// and a fleet already standing as the last map sent sends
/// nothing.
#[gpui::test]
fn sync_tab_scopes_sends_only_on_change(cx: &mut gpui::TestAppContext) {
    let unscoped = shell_with_tabs(cx, "scope-push-unscoped", 2);
    cx.update(|cx| unscoped.update(cx, |shell, _| shell.sync_tab_scopes()));
    assert!(
        host_still_dormant(&unscoped, cx),
        "an unscoped fleet pushes nothing: the host stays dormant"
    );

    let shell = shell_with_a_scoped_tab(cx, "scope-push");
    let ssh = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            shell.tabs.records()[0].id
        })
    });
    assert!(
        !host_still_dormant(&shell, cx),
        "the change crossed: the push is the host's first work item"
    );
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(ssh.0, git_only())]),
        "the whole map crossed"
    );

    // A respawn under the unscoped profile: the tab leaves the map.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .tabs
                .note_spawn_facts(ssh, Some("top".to_owned()), false);
            shell.sync_tab_scopes();
        });
    });
    assert!(
        pushed_scopes(&shell, cx).is_empty(),
        "a tab respawned under an unscoped profile left the map that crossed"
    );

    // A scoped tab closed: the map empties, and the push follows.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .tabs
                .note_spawn_facts(ssh, Some("ssh".to_owned()), false);
            shell.sync_tab_scopes();
            shell.tabs.close(ssh);
            shell.sync_tab_scopes();
        });
    });
    assert!(
        pushed_scopes(&shell, cx).is_empty(),
        "the closed tab left the map that crossed"
    );

    let unchanged = shell_with_a_scoped_tab(cx, "scope-push-unchanged");
    cx.update(|cx| {
        unchanged.update(cx, |shell, _| {
            shell.tab_scopes_pushed = shell.tab_scopes();
            shell.sync_tab_scopes();
        });
    });
    assert!(
        host_still_dormant(&unchanged, cx),
        "no change, no send: the host stays dormant"
    );
}

/// A profile edit's echo pushes the new map at once: the tab ran
/// every plugin, the edit scopes its profile, and the swap's own
/// follower sends the map with the tab in it, no tick required.
#[gpui::test]
fn a_profile_edit_echo_pushes_the_new_map(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-echo");
    let ssh = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles[0].plugins = None;
            shell.sync_tab_scopes();
            shell.tabs.records()[0].id
        })
    });
    assert!(
        host_still_dormant(&shell, cx),
        "before the edit the profile lets every plugin: nothing crosses"
    );
    let store = store_with_profiles(
        "scope-echo-store",
        vec![
            plugin_profile("ssh", "ssh web-prod", &["git"]),
            plugin_profile("top", "htop", &[]),
        ],
    );
    echo_the_store(&shell, &store, cx);
    keep_scratch(store);
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(ssh.0, git_only())]),
        "the echo pushed the edited profile's map"
    );
    assert!(!host_still_dormant(&shell, cx), "and it crossed");
}

/// A deleted profile returns its tabs to every plugin without a
/// respawn: the tab's id dangles after the echo, its scope is
/// `Every`, and the push that crosses drops it from the map.
#[gpui::test]
fn a_deleted_profile_returns_its_tabs_to_every_plugin(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-deleted");
    let ssh = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            shell.tabs.records()[0].id
        })
    });
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(ssh.0, git_only())])
    );
    // The Profiles page's delete: the list without `ssh`.
    let store = store_with_profiles(
        "scope-deleted-store",
        vec![plugin_profile("top", "htop", &[])],
    );
    echo_the_store(&shell, &store, cx);
    keep_scratch(store);
    assert_eq!(
        cx.update(|cx| shell.read(cx).tab_scope(Some(ssh))),
        PluginScope::Every,
        "a dangling profile id is every plugin"
    );
    assert!(
        pushed_scopes(&shell, cx).is_empty(),
        "the push that crossed dropped the tab from the map"
    );
}

/// The scope push rides the tick ahead of the startup mark and of
/// the host drain: the mark's loads are the host's first per-tab
/// dispatches, so a restored session's scoped tabs must already
/// stand in the map when it fires. The mark leaves `pump` through
/// `send_startup_mark`, so the pin reads the order of the calls.
#[test]
fn the_boot_push_precedes_the_startup_mark() {
    let source = include_str!("../app_shell.rs");
    let pump = source
        .split("    fn pump(&mut self, cx: &mut Context<Self>) -> Pumped {")
        .nth(1)
        .expect("pump stands")
        .split("\n    }\n")
        .next()
        .expect("pump's body");
    let push = pump
        .find("self.sync_tab_scopes();")
        .expect("the tick's scope push");
    let mark = pump
        .find("self.send_startup_mark();")
        .expect("the startup mark's send");
    let drain = pump
        .find("self.drain_lua_host(cx);")
        .expect("the host drain");
    assert!(push < mark, "the push precedes the mark");
    assert!(mark < drain, "the mark precedes the drain");
    let send = source
        .split("    fn send_startup_mark(&mut self) {")
        .nth(1)
        .expect("the mark's send stands")
        .split("\n    }\n")
        .next()
        .expect("the send's body");
    assert!(
        send.contains("HostCommand::StartupMark"),
        "the call the push precedes is the mark's own send"
    );
}

// --- a profile scopes its plugins: the scope change (profile-plugin-scope P3) ---

/// The decoration the pins land: one badge, nothing else.
fn badge_two() -> dropterm::core::tabs::TabDecoration {
    dropterm::core::tabs::TabDecoration {
        badge: Some("2".to_owned()),
        class: None,
        tip: None,
    }
}

/// One tab's decoration, script title, and display title: what a
/// change left on it.
fn landed(
    shell: &Entity<Shell>,
    id: TabId,
    cx: &mut gpui::TestAppContext,
) -> (
    Option<dropterm::core::tabs::TabDecoration>,
    Option<String>,
    String,
) {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| {
                (
                    tab.decoration.clone(),
                    tab.script_title.clone(),
                    tab.title.clone(),
                )
            })
            .expect("the tab stands")
    })
}

/// A landed answer on every tab, the drains' own writes: a shell
/// report, a decoration, and a script title. Both providers stand
/// and their arrival asks are spent, so the gates rest.
fn land_answers(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let ids: Vec<TabId> = shell.tabs.records().iter().map(|tab| tab.id).collect();
            for id in ids {
                shell.tabs.sync_title(id, Some("vim".to_owned()), None);
                shell.tabs.note_decoration(id, Some(badge_two()));
                shell
                    .tabs
                    .note_script_title(id, Some("git: main".to_owned()));
            }
            shell.tab_titles.note_provider(true);
            shell.tab_chips.note_provider(true);
            let rows = shell.tabs.ask_rows();
            let _ = shell.tab_titles.ask_due(&rows).expect("the arrival ask");
            let chips = shell.tabs.chips_ask_rows();
            let _ = shell.tab_chips.ask_due(&chips).expect("the arrival ask");
        });
    });
}

/// How many tabs each gate asks next, titles then chips: `(0, 0)`
/// when both rest.
fn next_ask_sizes(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> (usize, usize) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let rows = shell.tabs.ask_rows();
            let chips_rows = shell.tabs.chips_ask_rows();
            let titles = shell.tab_titles.ask_due(&rows).map_or(0, |(_, t)| t.len());
            let chips = shell
                .tab_chips
                .ask_due(&chips_rows)
                .map_or(0, |(_, t)| t.len());
            (titles, chips)
        })
    })
}

/// A scope change clears exactly the changed tabs and arms one
/// re-ask: the tab whose profile's list moved loses its decoration
/// and its script title, the tabs whose scope stood keep theirs,
/// and both gates ask the whole list once, then rest.
#[gpui::test]
fn a_scope_change_clears_the_changed_tabs_and_arms_one_reask(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-change");
    let [ssh, plain, top] = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            std::array::from_fn(|index| shell.tabs.records()[index].id)
        })
    });
    land_answers(&shell, cx);
    assert_eq!(next_ask_sizes(&shell, cx), (0, 0), "the gates rest");

    // The edit: `ssh` lets one more plugin in.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles[0].plugins =
                Some(vec!["git".to_owned(), "core-chips".to_owned()]);
            shell.sync_tab_scopes();
        });
    });
    assert_eq!(
        landed(&shell, ssh, cx),
        (None, None, "Terminal 1".to_owned()),
        "the changed tab is cleared back to the default"
    );
    let kept = (
        Some(badge_two()),
        Some("git: main".to_owned()),
        "git: main".to_owned(),
    );
    assert_eq!(
        landed(&shell, plain, cx),
        kept,
        "a plain tab is not touched"
    );
    assert_eq!(
        landed(&shell, top, cx),
        kept,
        "an unscoped profile's tab is not touched"
    );
    assert_eq!(
        pushed_scopes(&shell, cx),
        TabScopes::from([(
            ssh.0,
            ["core-chips".to_owned(), "git".to_owned()]
                .into_iter()
                .collect(),
        )]),
        "the widened list crossed"
    );
    assert_eq!(
        next_ask_sizes(&shell, cx),
        (3, 3),
        "both gates ask the whole list"
    );
    assert_eq!(
        next_ask_sizes(&shell, cx),
        (0, 0),
        "and rest after the one re-ask"
    );
}

/// A withdrawn provider title keeps a rename and otherwise shows
/// the default. The strip's title ladder has no report arm
/// (panel-bands ruling 33), so below a withdrawn script answer
/// stands `Terminal N`, whatever the shell reported.
#[gpui::test]
fn a_withdrawn_provider_title_falls_back_to_the_report_and_keeps_a_rename(
    cx: &mut gpui::TestAppContext,
) {
    let shell = shell_with_a_scoped_tab(cx, "scope-withdraw");
    let (renamed, named) = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.sync_tab_scopes();
            let ids: Vec<TabId> = shell.tabs.records().iter().map(|tab| tab.id).collect();
            (ids[0], ids[2])
        })
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            // Two tabs under the scoped profile, each carrying a
            // shell report and a plugin's title; the first is the
            // user's rename on top.
            shell
                .tabs
                .note_spawn_facts(named, Some("ssh".to_owned()), false);
            shell.sync_tab_scopes();
            for id in [renamed, named] {
                shell.tabs.sync_title(id, Some("vim".to_owned()), None);
                shell
                    .tabs
                    .note_script_title(id, Some("git: main".to_owned()));
            }
            shell.tabs.commit_rename(renamed, "prod");
            // The edit: `ssh` trades `git` for another plugin.
            shell.config.profiles[0].plugins = Some(vec!["core-chips".to_owned()]);
            shell.sync_tab_scopes();
        });
    });
    assert_eq!(
        landed(&shell, renamed, cx),
        (None, None, "prod".to_owned()),
        "the rename stays over the withdrawn answer"
    );
    assert_eq!(
        landed(&shell, named, cx),
        (None, None, "Terminal 3".to_owned()),
        "with no rename the default shows, not the report"
    );
}

// --- a profile scopes its plugins: the palette and the menu (profile-plugin-scope P4) ---

/// One script command, registered by `plugin` (`None`: ownerless).
fn command_row(
    name: &str,
    description: &str,
    plugin: Option<&str>,
) -> dropterm::core::keybinds::CommandRow {
    dropterm::core::keybinds::CommandRow {
        name: name.to_owned(),
        description: description.to_owned(),
        plugin: plugin.map(str::to_owned),
    }
}

/// The script-command rows the palette would open over, by id.
fn script_rows(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<String> {
    cx.update(|cx| {
        shell
            .read(cx)
            .palette_catalog()
            .iter()
            .filter(|row| row.section == dropterm::core::palette::Section::ScriptCommands)
            .map(|row| row.id.clone())
            .collect()
    })
}

/// The palette lists only the plugins the active tab's scope
/// admits: under a scoped tab the refused plugin's command and an
/// ownerless one are absent, and under a tab running every plugin
/// all three list.
#[gpui::test]
fn the_palette_under_a_scoped_tab_lists_only_its_plugins_commands(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-palette");
    let [_ssh, plain, _top] = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_commands = vec![
                command_row("greet", "Say hello", Some("git")),
                command_row("build", "Build it", Some("core-chips")),
                command_row("loose", "No owner", None),
            ];
            let ids @ [ssh, _, _] = std::array::from_fn(|index| shell.tabs.records()[index].id);
            shell.tabs.select(ssh);
            ids
        })
    });
    assert_eq!(
        script_rows(&shell, cx),
        ["script/greet"],
        "the scoped tab's palette lists its plugin's command alone"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.select(plain)));
    assert_eq!(
        script_rows(&shell, cx),
        ["script/greet", "script/build", "script/loose"],
        "a tab running every plugin lists all three, the ownerless one included"
    );
}

/// `note_menu_rows` composes with no scope, so the undeclared-row
/// log stays whole: under a scoped active tab the list it prints
/// still carries a listed address nothing declares.
#[gpui::test]
fn note_menu_rows_still_logs_undeclared_rows(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_scoped_tab(cx, "scope-menu-log");
    let logged = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let ssh = shell.tabs.records()[0].id;
            shell.tabs.select(ssh);
            shell.config.context_menu_rows = Some(vec!["ghost/row".to_owned()]);
            shell.note_menu_rows();
            (shell.tab_scope(Some(ssh)), shell.undeclared_menu_rows())
        })
    });
    assert_eq!(
        logged.0,
        PluginScope::Only(git_only()),
        "the active tab is the scoped one"
    );
    assert_eq!(logged.1, ["ghost/row"], "the list the log prints is whole");
}

// --- a profile scopes its plugins: the editor (profile-plugin-scope P6) ---

/// A paneless Shell over two installed plugins, `git` and
/// `core-chips`, each a bare script that declares nothing.
fn shell_over_two_plugins(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new(tag);
    for id in ["git", "core-chips"] {
        let plugin = dir.0.join("plugins").join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.lua"), "-- a plugin").expect("the plugin script");
    }
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    shell
}

/// The open draft's plugin list, `None` when no draft stands.
fn draft_plugins(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Option<Vec<String>> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.plugins.clone())
    })
}

/// One press on the pick list moves the draft's list through the
/// one pure rule, read against the live scan: unchecking `git`
/// from the unset list writes the other installed plugin, and
/// checking it again returns to the unset list. With no draft
/// open, nothing moves and none opens.
#[gpui::test]
fn the_plugin_toggle_flips_the_draft_pick(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "pick-toggle");
    assert_eq!(draft_plugins(&shell, cx), None, "no draft stands");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.profile_draft_plugin_toggle("git", false, cx);
        });
    });
    assert_eq!(
        draft_plugins(&shell, cx),
        Some(vec!["core-chips".to_owned()]),
        "an uncheck from the unset list writes the rest of the scan"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.profile_draft_plugin_toggle("git", true, cx);
        });
    });
    assert_eq!(
        draft_plugins(&shell, cx),
        None,
        "checking it again returns to every plugin"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = None;
            shell.profile_draft_plugin_toggle("git", false, cx);
        });
    });
    assert_eq!(
        draft_plugins(&shell, cx),
        None,
        "with no draft open, none opens"
    );
}

// --- a profile's font and opacity: the editor (per-profile
// settings, profile-appearance F4) ---

/// The open draft's font-family pick, `None` when unset or no
/// draft stands.
fn draft_font_name(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Option<String> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.font_name.clone())
    })
}

/// The open draft's opacity override, `None` when unset or no
/// draft stands.
fn draft_opacity(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Option<u8> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.opacity)
    })
}

fn no_draft_open(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> bool {
    cx.update(|cx| shell.read(cx).settings.profile_draft.is_none())
}

/// One pick on the font-family dropdown moves the draft's family
/// through the one pure rule, read against the list the dropdown
/// was built from: a family row writes its name, the leading row
/// the unset field, a stale row nothing. With no draft open,
/// nothing moves and none opens.
#[gpui::test]
fn the_font_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "font-pick");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            // The list the dropdown showed: the drawer's scan,
            // held by the shell.
            shell.settings.font_families = vec!["Mono".to_string(), "Noto Sans Mono".to_string()];
        });
    });
    assert_eq!(draft_font_name(&shell, cx), None, "no draft stands");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(1, cx));
    });
    assert!(no_draft_open(&shell, cx), "with no draft open, none opens");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(1, cx));
    });
    assert_eq!(
        draft_font_name(&shell, cx),
        Some("Mono".to_string()),
        "a family row writes its name"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(3, cx));
    });
    assert_eq!(
        draft_font_name(&shell, cx),
        Some("Mono".to_string()),
        "a stale row writes nothing"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_font_name(0, cx));
    });
    assert_eq!(
        draft_font_name(&shell, cx),
        None,
        "the leading row writes the unset field"
    );
}

/// The opacity control's two halves write the one draft field: the
/// slider's figure with the toggle on, `None` with it off, and the
/// pick retires the field's stale error. With no draft open,
/// nothing moves and none opens.
#[gpui::test]
fn the_opacity_toggle_and_slider_write_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "opacity-pick");
    assert_eq!(draft_opacity(&shell, cx), None, "no draft stands");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_opacity(true, 80, cx));
    });
    assert!(no_draft_open(&shell, cx), "with no draft open, none opens");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft {
                errors: vec![(
                    dropterm::core::settings::ProfileField::Opacity,
                    dropterm::core::settings::ProfileFieldError::OpacityOutOfRange,
                )],
                ..dropterm::core::settings::ProfileDraft::add()
            });
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_opacity(true, 80, cx));
    });
    assert_eq!(
        draft_opacity(&shell, cx),
        Some(80),
        "the toggle on writes the slider's figure"
    );
    let errors = cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .expect("the open draft")
            .errors
            .clone()
    });
    assert!(errors.is_empty(), "not empty: {errors:?}");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.profile_draft_opacity(false, 80, cx));
    });
    assert_eq!(
        draft_opacity(&shell, cx),
        None,
        "the toggle off writes the unset field"
    );
}

/// The profile form renders the pick list and a press reaches the
/// handler: with the draft unset every installed plugin's box is
/// checked, and pressing `git`'s unchecks it in the draft.
#[gpui::test]
fn a_plugin_checkbox_press_flips_the_draft_pick_through_the_form(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "pick-press");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
            cx.notify();
        });
    });
    let mut settings =
        settings_rig_over(&shell, cx, dropterm::core::settings::SettingsPage::Profiles);
    click_selector(&mut settings, "profile-plugin-git");
    assert_eq!(
        draft_plugins(&shell, cx),
        Some(vec!["core-chips".to_owned()]),
        "the press reached the draft through the form"
    );
}

// --- a band hides, moves, resizes, and remembers (panel-bands, PB8) ---

use dropterm::core::plugins_manifest::DeclaredEdge;

/// A scratch dir with a state dir in it, and the band state
/// file's path under that.
fn band_state_scratch(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let state = dir.0.join("state").join("panels.ron");
    std::fs::create_dir_all(state.parent().expect("the state dir")).expect("the state dir");
    (dir, state)
}

/// The chips band's entry as the state file holds it; `None`
/// when no file stands.
fn written_chips(state: &std::path::Path) -> Option<crate::panels::BandState> {
    let text = std::fs::read_to_string(state).ok()?;
    let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
    file.bands.remove("chips")
}

/// Whether the written entry satisfies `check`; `false` with no
/// file.
fn written(state: &std::path::Path, check: impl FnOnce(&crate::panels::BandState) -> bool) -> bool {
    written_chips(state).is_some_and(|entry| check(&entry))
}

/// The file's last modification, nanoseconds since the epoch.
fn modified(state: &std::path::Path) -> u128 {
    std::fs::metadata(state)
        .expect("the file stands")
        .modified()
        .expect("a modification time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_nanos()
}

/// The tick's apply point for the band state file.
fn pump_panels(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| shell.update(cx, |shell, _| shell.pump_panels_save()));
}

/// The chips band as the shell holds it: `(edge, hidden, height)`.
/// Read through the set's one accessor by id, which is the
/// mutable one: nothing in the app reads a band by id alone.
fn read_chips_band(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> (DeclaredEdge, bool, u32) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let band = shell.bands.get_mut("chips").expect("the band");
            (band.edge, band.hidden, band.height_px)
        })
    })
}

/// The column's height as the shell last saw it: the resize
/// clamp's cap is half of it.
fn column_height(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, height: f32) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.last_bounds = Some(gpui::Bounds {
                origin: gpui::Point::default(),
                size: gpui::size(px(800.), px(height)),
            });
        });
    });
}

/// A move of the chips band's handle that asks for `height`.
fn resize(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, height: f32) {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.band_resized("chips", height, cx)));
}

fn pick(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, pick: BandMenuPick) {
    cx.update(|cx| Shell::band_menu_pick(shell, "chips", pick, cx));
}

#[gpui::test]
fn hide_move_and_resize_each_write_the_file_at_the_shells_path(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-writes");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    assert!(!state.exists(), "nothing is written before a change");

    // Resize through the handle's road: the heights its reports
    // ask for, unclamped, land in the clamp. A column 200 px
    // tall: half of it is the cap.
    column_height(&shell, cx, 200.);
    resize(&shell, cx, 172.);
    assert_eq!(
        read_chips_band(&shell, cx).2,
        100,
        "the cap: half the column"
    );
    resize(&shell, cx, -72.);
    assert_eq!(
        read_chips_band(&shell, cx).2,
        20,
        "the floor: a pointer dragged past the far edge"
    );
    column_height(&shell, cx, 2000.);
    resize(&shell, cx, 55.6);
    assert_eq!(read_chips_band(&shell, cx).2, 56, "rounded to the px");
    pump_panels(&shell, cx);
    assert!(!state.exists(), "a drag's moves wait for the debounce");

    // Hide and move: discrete changes, written at the tick's
    // apply point. The hide lands inside the drag's debounce and
    // is written at once anyway, carrying the drag's height: no
    // change waits on a drag's debounce.
    pick(&shell, cx, BandMenuPick::Hide);
    assert!(
        !written(&state, |entry| entry.hidden),
        "the write waits for the tick's apply point"
    );
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state),
        Some(crate::panels::BandState {
            edge: DeclaredEdge::Free,
            hidden: true,
            height_px: 56,
        }),
        "the hide is written at once, and the drag's height with it"
    );
    pick(&shell, cx, BandMenuPick::MoveToTop);
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state),
        Some(crate::panels::BandState {
            edge: DeclaredEdge::Top,
            hidden: true,
            height_px: 56,
        }),
        "the move is written beside the rest"
    );
}

#[gpui::test]
fn a_fresh_shell_over_the_file_stands_the_band_as_it_was_left(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-remember");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let band = shell.bands.get_mut("chips").expect("the band");
            band.resize(44, 800);
            band.move_to(crate::panels::BandEdge::Top);
            shell.bands_changed(Duration::ZERO);
        });
    });
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state),
        Some(crate::panels::BandState {
            edge: DeclaredEdge::Top,
            hidden: false,
            height_px: 44,
        })
    );
    // A fresh shell over the same plugins and the same file.
    let fresh = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    assert_eq!(
        read_chips_band(&fresh, cx),
        (DeclaredEdge::Top, false, 44),
        "moved, taller, and shown: as it was left"
    );
    let standing: Vec<String> = cx
        .update(|cx| standing_bands(fresh.read(cx), Edge::Top))
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(standing, ["chips"], "a band at the top edge still stands");
}

#[gpui::test]
fn a_drag_of_many_moves_costs_one_write_after_the_debounce(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-debounce");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    // Five moves up the handle, a pump inside the debounce after
    // each: the file stays unwritten, and each move lands in the
    // set.
    let mut heights = Vec::new();
    for asked in [40.0_f32, 48.0, 56.0, 64.0, 72.0] {
        resize(&shell, cx, asked);
        pump_panels(&shell, cx);
        heights.push(read_chips_band(&shell, cx).2);
    }
    assert_eq!(heights, [40, 48, 56, 64, 72], "each move lands in the set");
    assert!(
        !state.exists(),
        "five moves, five pumps inside the debounce: no write"
    );
    std::thread::sleep(BANDS_WRITE_DEBOUNCE * 2);
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state).map(|entry| entry.height_px),
        Some(72),
        "one write after the debounce, the last move's height"
    );
    let first = modified(&state);
    pump_panels(&shell, cx);
    pump_panels(&shell, cx);
    assert_eq!(
        modified(&state),
        first,
        "and nothing pending after it: no second write"
    );
}

/// The whole road, end to end: the handle a standing band paints
/// takes a press, and each move of the drag reaches the shell and
/// resizes the band there. The move that begins the drag has no
/// travel, so 60 px of pointer grow the band by the 30 px after it.
/// No write lands inside the debounce.
#[gpui::test]
fn a_drag_on_a_standing_band_s_handle_resizes_it_in_the_shell(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-drag");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let mut visual = draw_band_probe(&shell, None, cx);
    let band = visual.debug_bounds("band-chips").expect("the band painted");
    let standing = cx.update(|cx| standing_bands(shell.read(cx), Edge::Top));
    let (_, edge, height) = standing[0];
    // The handle hugs the band's pane-facing edge: its top for a
    // band at the column's bottom, its bottom for one at the top,
    // and the pointer grows the band by travelling away from it.
    let at_bottom = edge == crate::panels::BandEdge::Top;
    let y = if at_bottom {
        band.origin.y + band.size.height - px(2.)
    } else {
        band.origin.y + px(2.)
    };
    let press = gpui::Point {
        x: band.origin.x + px(100.),
        y,
    };
    let way = if at_bottom { 1.0_f32 } else { -1.0 };
    visual.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    for travel in [30.0_f32, 60.0] {
        let to = gpui::Point {
            x: press.x,
            y: press.y + px(way * travel),
        };
        visual.simulate_mouse_move(
            to,
            Some(gpui::MouseButton::Left),
            gpui::Modifiers::default(),
        );
        draw_a_frame(&mut visual);
    }
    visual.simulate_mouse_up(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        read_chips_band(&shell, cx).2,
        height + 30,
        "the band's height grown by the travel past the move that began the drag"
    );
    assert!(!state.exists(), "a drag's moves wait for the debounce");
}
/// The chips band wraps by itself (the owner's ruling of
/// 2026-12-03, which retires the band's fixed height): at one
/// row's height a narrow column seats the last chip on a further
/// row instead of dropping it, and the band grows no further than
/// half the column, the drag's own cap: past it the chip drops as
/// it did. Each probe window closes before the next opens, since
/// two painting one shell's bands fight over one recorder cell.
#[gpui::test]
fn the_chips_band_wraps_by_itself_up_to_half_the_column(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, WIDE_PRESS_CHIPS);
    let mut grown = draw_band_probe(&shell, Some(150.0), cx);
    let band = grown.debug_bounds("band-chips").expect("the band painted");
    assert!(
        band.size.height > px(28.0),
        "no drag, and the band grew past one row: {band:?}"
    );
    let bravo = grown
        .debug_bounds("band-chip-chips-bravo")
        .expect("a further row seats the last chip");
    assert!(bravo.origin.y >= px(28.0), "on a further row: {bravo:?}");
    grown.update(|window, _| window.remove_window());
    cx.run_until_parked();

    // Half the column is the cap: a column 84 px tall lays one row,
    // and one 112 px tall two.
    column_height(&shell, cx, 84.);
    let mut capped = draw_band_probe(&shell, Some(150.0), cx);
    let band = capped.debug_bounds("band-chips").expect("the band painted");
    assert_eq!(
        band.size.height,
        px(28.0),
        "half of 84 px lays one row: {band:?}"
    );
    assert!(
        capped.debug_bounds("band-chip-chips-bravo").is_none(),
        "past the cap the last chip drops"
    );
    capped.update(|window, _| window.remove_window());
    cx.run_until_parked();
    column_height(&shell, cx, 112.);
    let mut visual = draw_band_probe(&shell, Some(150.0), cx);
    assert_eq!(
        visual
            .debug_bounds("band-chips")
            .expect("the band painted")
            .size
            .height,
        px(56.0),
        "half of 112 px lays two rows"
    );
    assert!(
        visual.debug_bounds("band-chip-chips-bravo").is_some(),
        "the second row seats it under the cap"
    );
}

#[gpui::test]
fn each_menu_pick_lands_in_its_funnel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-picks");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    pick(&shell, cx, BandMenuPick::PastedImages);
    assert!(
        cx.update(|cx| shell.read(cx).images_panel.is_open()),
        "Pasted Images… is the images panel's door"
    );
    assert!(!state.exists(), "a strip door writes no band state");
    cx.update(|cx| shell.update(cx, Shell::close_images_panel));

    pick(&shell, cx, BandMenuPick::Settings);
    assert!(
        cx.update(|cx| shell.read(cx).settings.open),
        "Settings… is the gear's door"
    );

    assert_eq!(
        read_chips_band(&shell, cx).0,
        DeclaredEdge::Free,
        "the strip doors moved nothing"
    );
    pick(&shell, cx, BandMenuPick::MoveToTop);
    assert_eq!(read_chips_band(&shell, cx).0, DeclaredEdge::Top);
    pick(&shell, cx, BandMenuPick::MoveToBottom);
    assert_eq!(read_chips_band(&shell, cx).0, DeclaredEdge::Bottom);
    assert!(!state.exists(), "the moves wait for the tick");
    pump_panels(&shell, cx);
    assert_eq!(
        written_chips(&state).map(|entry| entry.edge),
        Some(DeclaredEdge::Bottom)
    );
}

/// The routing `just check` can hold for the New Tab row, and
/// only as a source pin: the row takes the strip's own door, the
/// tab menu's arm, since no headless test can spawn a tab.
#[test]
fn the_bands_new_tab_row_takes_the_strip_s_own_door() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    assert!(
        production.contains("TabMenuPick::NewTab => self.new_tab(cx),")
            && production.contains("BandMenuPick::NewTab => self.new_tab(cx),"),
        "the band menu's row and the tab menu's row are one door"
    );
}

/// New Tab is the strip's `+` door: the pick spawns a tab, which
/// boots a real pane under the pump hand-off (pty-gate-harness):
/// no pump task, so the reader's wakes never reach the test
/// scheduler's thread-affinity gate.
#[gpui::test]
fn a_menu_pick_new_tab_spawns_a_tab_through_the_strip_s_door(cx: &mut gpui::TestAppContext) {
    // The strip menu's New Tab row is the tab spawn's third door
    // (the verb, the palette's, this one), and the spawn boots a
    // real pane — the pump hand-off (pty-gate-harness) stands the
    // boot's pump down, so no foreign reader wake can trip the
    // test scheduler's gate; the trayed receiver dies at the close.
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-pick-new-tab");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let tabs = cx.update(|cx| shell.read(cx).tabs.records().len());
    pick(&shell, cx, BandMenuPick::NewTab);
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.records().len()),
        tabs + 1,
        "New Tab is the strip's own door"
    );
    assert!(!state.exists(), "a strip door writes no band state");
    drop(view::take_deferred_pane_events());
}

#[gpui::test]
fn a_bands_toggle_flips_its_flag_and_writes_the_state_file_never_the_config(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-toggle");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let config = cx.update(|cx| shell.read(cx).config.clone());
    cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band("chips", cx)));
    assert!(read_chips_band(&shell, cx).1, "hidden");
    pump_panels(&shell, cx);
    assert!(written(&state, |entry| entry.hidden));
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chips").is_none(),
        "a hidden band lays nothing"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band("chips", cx)));
    pump_panels(&shell, cx);
    assert!(
        written(&state, |entry| !entry.hidden),
        "shown again, and written"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "config.ron's keys are not touched: the arrangement is host state"
    );
}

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
    let source = include_str!("../app_shell.rs");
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

/// A live `/bin/sh` pane under the signal-wire shell's one tab: real
/// I/O, a PTY and the engine's threads, so the caller owes gpui's
/// `allow_parking` before the boot; its signals ride the shell's own
/// wire. Returns the pane and its engine.
fn boot_a_live_pane(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::Entity<view::TerminalPane>,
    std::sync::Arc<Mutex<dropterm::core::terminal::Terminal>>,
) {
    let (tab, config, signals) = cx.update(|cx| {
        let read = shell.read(cx);
        (
            read.tabs.records()[0].id,
            read.config.clone(),
            read.signals_tx.clone(),
        )
    });
    let request = view::PaneRequest::for_command(
        &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
        None,
        &config,
        &[],
    );
    let (terminal, pane) = cx
        .update(|cx| view::boot_pane(cx, &config, request, None, tab, Some(signals)))
        .expect("the pane boots");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panes.insert(tab, pane.clone());
        });
    });
    (pane, terminal)
}

/// The signal-wire shell over a live pane under its one tab, with no
/// popup (keybind-clear KC5): the fleet a key-map hand reaches.
fn shell_with_a_live_pane(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, gpui::Entity<view::TerminalPane>) {
    let ((shell, _verbs, _signals, _phase), _) = shell_with_signal_wire(cx);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (pane, _terminal) = boot_a_live_pane(&shell, cx);
    (shell, pane)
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

// --- the palette's `Bands` rows and the chord (panel-bands, PB9) ---

use dropterm::core::palette::{Command, Section, Verb};
use dropterm::core::plugins_manifest::CHIPS_BAND_ID;
use dropterm::core::plugins_manifest::SHELL_BAND_ID;
// --- the strip band in the shell (panel-bands, PB12) ---

/// A paneless Shell over no plugin, with `tabs` tab records: the
/// strip band's own stand rule with nothing docked in it, and no
/// other band to stand.
fn shell_with_tabs(cx: &mut gpui::TestAppContext, tag: &str, tabs: usize) -> Entity<Shell> {
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            for _ in 0..tabs {
                shell.tabs.spawn(false);
            }
        });
    });
    shell
}

/// A Shell over one plugin that seats in the strip band the view
/// `docked`, whose answer is one plain press chip: a plugin's
/// view docked beside the tab rows (panel-bands decision 12).
/// Drained until the view's answer lands.
fn shell_with_a_docked_view(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    let dir = ScratchDir::new(tag);
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "activation": ["on_startup"] }"#,
    )
    .expect("the manifest");
    let script = [
        "local d = require('dropterm')",
        "d.panel_view('docked', { container = 'tab-strip', title = 'Docked' }, function()",
        "  return { rows = { { chip = 'doc', text = 'main.rs', tip = 'The docked view' } } }",
        "end)",
    ]
    .join("\n")
        + &format!("\nd.output('{OUTPUT_SENTINEL}')");
    std::fs::write(plugin.join("plugin.lua"), script).expect("the script");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 1),
        "the registry's report lands: the docked view"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("docked")),
        "the view answers the ask"
    );
    shell
}

/// Close a probe window over a shell's bands, so the next one
/// over the same shell is the only one: two at once fight over a
/// recorder cell and repaint without end.
fn close_probe(mut visual: gpui::VisualTestContext) {
    visual.update(|window, _cx| window.remove_window());
}

/// A painted selector's bounds.
fn bounds_of(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
) -> gpui::Bounds<gpui::Pixels> {
    visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"))
}

/// Set the drawer's anchor the column resolves its edges
/// against.
fn set_anchor(shell: &Entity<Shell>, anchor: Edge, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.inputs.geometry.edge = anchor);
    });
}

/// The column the shell would lay at `anchor`, top to bottom:
/// each row's name, `strip` for the strip band, and `pane` where
/// the pane stands.
fn column_of(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, anchor: Edge) -> Vec<String> {
    cx.update(|cx| {
        let rows = crate::panels::column_rows(&shell.read(cx).standing(anchor));
        let name = |row: &crate::panels::ColumnRow| match row {
            crate::panels::ColumnRow::Strip => "strip".to_owned(),
            crate::panels::ColumnRow::Band(id) => id.clone(),
        };
        let mut names: Vec<String> = rows.top.iter().map(name).collect();
        names.push("pane".to_owned());
        names.extend(rows.bottom.iter().map(name));
        names
    })
}

/// The strip band's stand rule in the shell (panel-bands decision
/// 2 and ruling 23, both superseded 2026-12-02 at the owner's
/// call): one tab stands the band with its row, the `+`, and the
/// gear; the second tab adds only its row, at the same height;
/// closing back to one tab keeps the band and drops only the row.
#[gpui::test]
fn one_tab_stands_the_strip_band_and_the_second_tab_adds_its_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-stand", 1);
    assert_eq!(
        cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
        [(
            "tab-strip".to_owned(),
            crate::panels::BandEdge::Bottom,
            crate::panels::STRIP_BAND_HEIGHT
        )],
        "one tab stands the strip band at the free edge, at its default height"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "tab-row-0",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "one tab: {selector} paints"
        );
    }
    close_probe(visual);

    // The second tab.
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    assert_eq!(
        cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
        [(
            "tab-strip".to_owned(),
            crate::panels::BandEdge::Bottom,
            crate::panels::STRIP_BAND_HEIGHT
        )],
        "the second tab adds only a row: the band keeps its height"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "tab-row-0",
        "tab-row-1",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "two tabs: {selector} paints"
        );
    }
    close_probe(visual);

    // Back to one tab.
    let first = cx.update(|cx| shell.read(cx).tabs.records()[0].id);
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.close(first)));
    let mut visual = draw_band_probe(&shell, None, cx);
    for selector in [
        "band-tab-strip",
        "strip-section",
        "strip-plus",
        "strip-gear",
    ] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "back at one tab: {selector} still paints"
        );
    }
    assert!(
        visual.debug_bounds("tab-row-1").is_some(),
        "the surviving tab's row paints"
    );
    assert!(
        visual.debug_bounds("tab-row-0").is_none(),
        "the closed tab's row is gone"
    );
}

/// One tab and a docked view stand the strip band together
/// (panel-bands decision 12; ruling 23 superseded 2026-12-02 at
/// the owner's call): the view's chip lays after the tab row, and
/// the row, `+`, and gear lay beside it.
#[gpui::test]
fn one_tab_and_a_docked_view_stand_the_strip_band_together(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_docked_view(cx, "strip-docked-one");
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    assert_eq!(
        cx.update(|cx| standing_bands(shell.read(cx), Edge::Top)),
        [(
            "tab-strip".to_owned(),
            crate::panels::BandEdge::Bottom,
            crate::panels::STRIP_BAND_HEIGHT
        )],
        "a docked view stands the band at one tab"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-tab-strip").is_some(),
        "the strip band paints"
    );
    assert!(
        visual.debug_bounds("strip-section").is_some(),
        "in the strip's own section, not a chips band under its id"
    );
    assert!(
        visual.debug_bounds("strip-docked").is_some(),
        "the section's slot for the docked views stands"
    );
    assert!(
        visual.debug_bounds("band-chip-docked-doc").is_some(),
        "the docked view's chip stands in the band"
    );
    for selector in ["tab-row-0", "strip-plus", "strip-gear"] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "the view lays beside the strip's chrome: {selector}"
        );
    }
}

/// A docked view's chip lays after the last tab row and before
/// the `+` beside two tabs (panel-bands open question 14).
#[gpui::test]
fn a_docked_view_s_chip_lays_after_the_last_tab_row_and_before_the_plus(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_docked_view(cx, "strip-docked-two");
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    let mut visual = draw_band_probe(&shell, None, cx);
    let row = bounds_of(&mut visual, "tab-row-1");
    let chip = bounds_of(&mut visual, "band-chip-docked-doc");
    let plus = bounds_of(&mut visual, "strip-plus");
    assert!(
        row.origin.x + row.size.width <= chip.origin.x
            && chip.origin.x + chip.size.width <= plus.origin.x,
        "the last row, then the docked chip, then the `+`: {row:?} {chip:?} {plus:?}"
    );
}

/// With the key on (close-button R1, R3) the shell's strip carries
/// the hide button between the `+` and the gear, and one press on
/// it rides the chord's own wire: one hide, the tabs intact.
#[gpui::test]
fn the_key_on_hands_the_shell_s_strip_its_hide_button(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-hide-on", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    let plus = bounds_of(&mut visual, "strip-plus");
    let hide = bounds_of(&mut visual, "strip-hide");
    let gear = bounds_of(&mut visual, "strip-gear");
    assert!(
        plus.origin.x < hide.origin.x && hide.origin.x < gear.origin.x,
        "`+`, then the hide button, then the gear: {plus:?} {hide:?} {gear:?}"
    );
    click_selector(&mut visual, "strip-hide");
    close_probe(visual);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            matches!(shell.pane_signals.try_recv(), Ok(view::PaneSignal::Hide)),
            "the press rides the chord's wire"
        );
        assert!(
            shell.pane_signals.try_recv().is_err(),
            "and sends one hide alone"
        );
        assert_eq!(shell.tabs.records().len(), 2, "the tabs stand");
    });
}

/// With the key off (close-button R3) the shell hands the strip no
/// hide button, and the corner keeps its `+` and gear.
#[gpui::test]
fn the_key_off_hands_the_shell_s_strip_no_hide_button(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-hide-off", 2);
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.config.hide_button_enabled = false);
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("strip-hide").is_none(),
        "the key off: no hide button"
    );
    assert!(
        visual.debug_bounds("strip-plus").is_some() && visual.debug_bounds("strip-gear").is_some(),
        "the corner keeps its `+` and gear"
    );
    close_probe(visual);
}

/// The shell shapes the hide button by the key, the edge, and the
/// chord (close-button R1 to R3): on by default, the arrow up on
/// a top-edge terminal, the default chord in the tip; a rebound
/// `hide` is the chord named; a bottom-edge terminal points the
/// arrow down; the key off hands the strip nothing.
#[gpui::test]
fn the_shell_shapes_the_hide_button_by_the_key_the_edge_and_the_chord(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "hide-button-shape", 1);
    let shaped = |cx: &mut gpui::TestAppContext| cx.update(|cx| shell.read(cx).hide_button());
    assert_eq!(
        shaped(cx),
        Some(tab_bar::HideButton {
            icon: gpui_kit_assets::IconName::ChevronUp,
            tip: "Hide DropTerm (Ctrl + Shift + Q)".into(),
        }),
        "the default: on, the arrow up, the default chord"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.custom_key_binds.insert(
                "hide".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![
                        dropterm::core::keybinds::ModifierName::Ctrl,
                        dropterm::core::keybinds::ModifierName::Shift,
                    ],
                    key: "Y".to_owned(),
                },
            );
        });
    });
    assert_eq!(
        shaped(cx).map(|hide| hide.tip),
        Some("Hide DropTerm (Ctrl + Shift + Y)".into()),
        "a rebound `hide` is the chord the tip names"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.inputs.geometry.edge = Edge::Bottom);
    });
    assert_eq!(
        shaped(cx).map(|hide| hide.icon),
        Some(gpui_kit_assets::IconName::ChevronDown),
        "a bottom-edge terminal points the arrow down"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| shell.config.hide_button_enabled = false);
    });
    assert_eq!(shaped(cx), None, "the key off hands the strip nothing");
}

/// A cleared `hide` leaves the tip its bare label (keybind-clear KD7):
/// the bracket names a chord, and a cleared row has none, so the tip
/// reads `Hide DropTerm` where the display form would say `(None)`.
#[gpui::test]
fn the_hide_button_s_tip_drops_its_chord_when_hide_is_cleared(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "hide-button-cleared", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.custom_key_binds.insert(
                "hide".to_owned(),
                dropterm::core::keybinds::Binding::cleared(),
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).hide_button())
            .map(|hide| hide.tip),
        Some("Hide DropTerm".into()),
        "a cleared `hide` names no chord"
    );
}

/// The shell passes the corner its two tips (close-button R5): in
/// the real strip the pointer resting on the gear or on the hide
/// button stands that button's tip.
#[gpui::test]
fn the_shell_passes_the_corner_its_tips(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "strip-corner-tips", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    for (button, tip) in [
        ("strip-gear", "strip-gear-tip"),
        ("strip-hide", "strip-hide-tip"),
    ] {
        let at = bounds_of(&mut visual, button).center();
        visual.simulate_mouse_move(at, None, gpui::Modifiers::default());
        visual
            .executor()
            .advance_clock(std::time::Duration::from_secs(1));
        visual.run_until_parked();
        draw_a_frame(&mut visual);
        assert!(
            visual.debug_bounds(tip).is_some(),
            "{tip} stands over {button}"
        );
    }
    close_probe(visual);
}

/// The shell's column keeps today's order on both anchors and
/// both band edges (panel-bands decision 4), read through the
/// shell's own stand rule: from one tab the strip lays its row;
/// all free is `(Top, Auto)`, the pane then the strip then the
/// bands, and its mirror on a bottom anchor; a band the user
/// moved takes its edge over the anchor's, and a hidden strip
/// lays no row.
#[gpui::test]
fn the_shell_s_column_keeps_today_s_order_on_both_anchors_and_band_edges(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let free = shell_over_a_chipped_band(cx, THREE_CHIPS);
    let (_dir, state) = band_state_scratch("strip-column");
    std::fs::write(
        &state,
        crate::panels::PanelsFile {
            version: crate::panels::PANELS_VERSION,
            panels: std::collections::BTreeMap::new(),
            bands: std::collections::BTreeMap::from([(
                "chips".to_owned(),
                crate::panels::BandState {
                    edge: DeclaredEdge::Top,
                    hidden: false,
                    height_px: 28,
                },
            )]),
        }
        .encode(),
    )
    .expect("the state file");
    let pinned = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    for shell in [&free, &pinned] {
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    }
    // One tab stands the strip row like two tabs do (ruling 23
    // superseded 2026-12-02 at the owner's call).
    assert_eq!(
        column_of(&free, cx, Edge::Top),
        ["pane", "strip", "chips"],
        "one tab: the pane, the strip beside it, the bands beyond"
    );
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "pane", "strip"],
        "one tab: a moved band keeps its edge, the strip the free one"
    );
    for shell in [&free, &pinned] {
        cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.spawn(false)));
    }
    // Today's default, the pinned case: all bands free.
    assert_eq!(
        column_of(&free, cx, Edge::Top),
        ["pane", "strip", "chips"],
        "(Top, Auto): the pane, the strip beside it, the bands beyond"
    );
    set_anchor(&free, Edge::Bottom, cx);
    assert_eq!(
        column_of(&free, cx, Edge::Bottom),
        ["chips", "strip", "pane"],
        "(Bottom, Auto): the bands, the strip, the pane"
    );
    // The chips band moved to the top edge: the anchor's flip
    // moves the free strip alone.
    set_anchor(&pinned, Edge::Top, cx);
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "pane", "strip"],
        "a moved band keeps its edge over the free one"
    );
    cx.update(|cx| {
        pinned.update(cx, |shell, _| {
            shell
                .bands
                .get_mut(SHELL_BAND_ID)
                .expect("the strip band")
                .move_to(crate::panels::BandEdge::Top);
        });
    });
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "strip", "pane"],
        "the strip moved to the top edge lays nearest the pane, the first declared above it"
    );
    // The strip hidden: no row, and the other band keeps its slot.
    cx.update(|cx| {
        pinned.update(cx, |shell, _| {
            shell
                .bands
                .get_mut(SHELL_BAND_ID)
                .expect("the strip band")
                .hide();
        });
    });
    assert_eq!(
        column_of(&pinned, cx, Edge::Top),
        ["chips", "pane"],
        "a hidden strip lays no row"
    );
}

/// A window root that composes the column around marker rows on
/// every render: elements are laid once, so a host that kept them
/// would paint a frame of nothing after the first.
struct ColumnHost {
    rows: crate::panels::ColumnRows,
}

impl gpui::Render for ColumnHost {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        // The elements stand in no row's order: a composer that
        // took the i-th element for the i-th row would lay the
        // wrong bands.
        let marker = |name: &'static str| {
            div()
                .h(px(10.))
                .flex_none()
                .debug_selector(move || name.to_owned())
                .into_any_element()
        };
        let bands = Vec::from([
            ("build".to_owned(), marker("row-build")),
            ("tab-strip".to_owned(), marker("row-strip")),
            ("chips".to_owned(), marker("row-chips")),
            ("logs".to_owned(), marker("row-logs")),
        ]);
        let pane = div()
            .h(px(100.))
            .debug_selector(|| "pane".to_owned())
            .into_any_element();
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(Shell::column_children(&self.rows, pane, bands))
    }
}

/// A band's height and edge as the shell lays it, read through
/// the shell's own stand rule: `None` when it stands no row.
fn laid_band(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    id: &str,
) -> Option<(crate::panels::BandEdge, u32)> {
    cx.update(|cx| {
        standing_bands(shell.read(cx), Edge::Top)
            .into_iter()
            .find(|(band, _, _)| band == id)
            .map(|(_, edge, height)| (edge, height))
    })
}

/// The strip band's written entry, `None` while no file stands.
fn written_strip(state: &std::path::Path) -> Option<crate::panels::BandState> {
    let text = std::fs::read_to_string(state).ok()?;
    let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
    file.bands.remove(SHELL_BAND_ID)
}

/// Whether `inner` lays inside `band` and clear of the lane the
/// frame keeps for its handle at the pane-facing edge: under the
/// lane for a band below the pane, above it for a band above.
fn clear_of_the_lane(
    band: gpui::Bounds<gpui::Pixels>,
    inner: gpui::Bounds<gpui::Pixels>,
    edge: crate::panels::BandEdge,
) -> bool {
    let lane = px(crate::band::HANDLE_ROOM);
    let (top, bottom) = (band.origin.y, band.origin.y + band.size.height);
    let (inner_top, inner_bottom) = (inner.origin.y, inner.origin.y + inner.size.height);
    match edge {
        crate::panels::BandEdge::Bottom => inner_top >= top + lane && inner_bottom <= bottom,
        crate::panels::BandEdge::Top => inner_top >= top && inner_bottom <= bottom - lane,
    }
}

// --- the live tab drag (tab-drag-preview): the shell owns the drag ---

/// The selector of row `index`'s pill, as the strip paints it.
fn tab_row(index: usize) -> &'static str {
    match index {
        0 => "tab-row-0",
        1 => "tab-row-1",
        2 => "tab-row-2",
        _ => "tab-row-3",
    }
}

/// The tab ids in strip order.
fn tab_order(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<TabId> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.id)
            .collect()
    })
}

/// Drags row `from` toward the right half of row `onto`, the gesture
/// as a user makes it with a frame per event, and hands back the
/// release point. The move that lifts a row cannot also be the one
/// the strip hears, so one more move lands inside the same row.
fn drag_row_to(
    visual: &mut gpui::VisualTestContext,
    from: usize,
    onto: usize,
) -> gpui::Point<gpui::Pixels> {
    let start = bounds_of(visual, tab_row(from)).center();
    visual.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(visual);
    let target = bounds_of(visual, tab_row(onto));
    let release = gpui::Point {
        x: target.origin.x + target.size.width * 0.75,
        y: target.center().y,
    };
    visual.simulate_mouse_move(
        release,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    draw_a_frame(visual);
    let release = gpui::Point {
        x: release.x + px(1.),
        y: release.y,
    };
    visual.simulate_mouse_move(
        release,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    draw_a_frame(visual);
    release
}

/// A drag of an unpinned row lifts it: the shell holds the preview,
/// the lifted tab at its own index, and the landing slot follows the
/// pointer across the rows it crossed.
#[gpui::test]
fn a_tab_drag_arms_on_an_unpinned_row_and_the_slot_follows_the_pointer(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-arms", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let first = bounds_of(&mut visual, tab_row(0));
    let release = drag_row_to(&mut visual, 0, 2);
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).tab_drag,
            Some(tab_bar::DragPreview {
                dragged: TabId(0),
                from: 0,
                to: 2,
                pointer_x: f32::from(release.x),
                grab_x: f32::from(first.size.width / 2.),
            }),
            "row 0 lifted, its slot at the pointer"
        );
    });
    assert_eq!(
        tab_order(&shell, cx),
        vec![TabId(0), TabId(1), TabId(2)],
        "a drag in flight reorders nothing"
    );
    close_probe(visual);
}

/// A release over the strip lands the order the preview showed:
/// the dragged tab takes the landing slot, through the same move a
/// drop always made.
#[gpui::test]
fn a_tab_drag_released_over_the_strip_lands_the_previewed_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-drops", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let release = drag_row_to(&mut visual, 0, 2);
    visual.simulate_mouse_up(release, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        tab_order(&shell, cx),
        vec![TabId(1), TabId(2), TabId(0)],
        "the dragged tab lands last, as the preview showed"
    );
    cx.update(|cx| assert_eq!(shell.read(cx).tab_drag, None, "the drop clears the preview"));
    close_probe(visual);
}

/// A release off the strip lands nothing: the order stands, and the
/// shell drops the preview at its next render.
#[gpui::test]
fn a_tab_drag_released_off_the_strip_puts_the_rows_back(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-cancels", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let release = drag_row_to(&mut visual, 0, 2);
    let row = bounds_of(&mut visual, tab_row(1));
    let away = gpui::Point {
        x: release.x,
        y: row.origin.y + row.size.height + px(30.),
    };
    visual.simulate_mouse_up(away, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        tab_order(&shell, cx),
        vec![TabId(0), TabId(1), TabId(2)],
        "nothing landed"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).tab_drag.is_some(),
            "the preview waits for the render"
        );
        shell.update(cx, |shell, cx| assert!(shell.settle_tab_drag(cx)));
        assert_eq!(shell.read(cx).tab_drag, None, "the render cleared it");
    });
    close_probe(visual);
}

/// A pinned row never lifts: the press selects it, and no drag arms.
#[gpui::test]
fn a_tab_drag_never_arms_on_a_pinned_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-pinned", 3);
    cx.update(|cx| shell.update(cx, |shell, _| shell.tabs.toggle_pin(TabId(0))));
    let mut visual = draw_band_probe(&shell, None, cx);
    let _release = drag_row_to(&mut visual, 0, 2);
    cx.update(|cx| assert_eq!(shell.read(cx).tab_drag, None));
    visual.update(|_, cx| assert!(!cx.has_active_drag()));
    assert_eq!(tab_order(&shell, cx), vec![TabId(0), TabId(1), TabId(2)]);
    close_probe(visual);
}

/// Runs a spring to rest: the clock moves well past its response,
/// the frames it asked for are delivered, and one draw lays the
/// settled offsets.
fn settle_the_spring(visual: &mut gpui::VisualTestContext) {
    for _ in 0..4 {
        visual
            .executor()
            .advance_clock(std::time::Duration::from_millis(200));
        visual.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        draw_a_frame(visual);
    }
}

/// A drag of a row floats a copy of it with the pointer: the strip
/// paints `tab-float-N` at the pointer's grip on the row's lane,
/// inside the row area's clip, and the drop takes it away.
#[gpui::test]
fn a_tab_drag_floats_the_lifted_row_with_the_pointer_inside_the_row_area(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-floats", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let area = bounds_of(&mut visual, "strip-rows");
    let row = bounds_of(&mut visual, tab_row(0));
    let release = drag_row_to(&mut visual, 0, 2);
    let floating = bounds_of(&mut visual, "tab-float-0");
    assert!(
        area.origin.x <= floating.origin.x
            && floating.origin.x + floating.size.width <= area.origin.x + area.size.width,
        "the floating row stays inside the row area: {floating:?} in {area:?}"
    );
    let grip = f32::from(row.size.width) / 2.;
    let held = f32::from(floating.origin.x) - (f32::from(release.x) - grip);
    assert!(
        held.abs() <= 1.5,
        "the floating row holds the press's grip: {floating:?} against {release:?} less {grip}"
    );
    assert_eq!(
        floating.origin.y, row.origin.y,
        "the floating row rides the rows' lane"
    );
    visual.simulate_mouse_up(release, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("tab-float-0").is_none(),
        "the drop takes the floating row with it"
    );
    close_probe(visual);
}

/// A row the pointer crosses slides one slot toward the lifted row's
/// own place and stays there while the pointer rests; a release off
/// the strip springs every row back to its flow place.
#[gpui::test]
fn a_crossed_tab_row_slides_one_slot_and_returns_on_a_cancel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "tab-drag-slides", 3);
    let mut visual = draw_band_probe(&shell, None, cx);
    let before: Vec<gpui::Pixels> = (0..3)
        .map(|index| bounds_of(&mut visual, tab_row(index)).origin.x)
        .collect();
    let slot = before[1] - before[0];
    let release = drag_row_to(&mut visual, 0, 2);
    settle_the_spring(&mut visual);
    let moved: Vec<gpui::Pixels> = (0..3)
        .map(|index| {
            let selector = if index == 0 {
                "tab-slot-0"
            } else {
                tab_row(index)
            };
            bounds_of(&mut visual, selector).origin.x
        })
        .collect();
    assert_eq!(moved[0], before[0], "the lifted row's own slot stands");
    for index in [1, 2] {
        let slid = f32::from(moved[index]) - (f32::from(before[index]) - f32::from(slot));
        assert!(
            slid.abs() <= 1.,
            "row {index} slid left one slot: {moved:?} against {before:?} (slot {slot:?})"
        );
    }

    // A release off the strip springs them back.
    let row = bounds_of(&mut visual, tab_row(1));
    let away = gpui::Point {
        x: release.x,
        y: row.origin.y + row.size.height + px(30.),
    };
    visual.simulate_mouse_up(away, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    // The probe paints the bands alone: the render that retires a
    // cancelled preview is the shell's own, run here by hand.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            assert!(
                shell.settle_tab_drag(cx),
                "the release off the strip retired the preview"
            );
        });
    });
    settle_the_spring(&mut visual);
    let back: Vec<gpui::Pixels> = (0..3)
        .map(|index| bounds_of(&mut visual, tab_row(index)).origin.x)
        .collect();
    assert_eq!(back, before, "every row springs back to its flow place");
    close_probe(visual);
}

/// A drag frame paints the strip and nothing of the pane: the
/// terminal's rows re-shape none through the gesture (the kept rows'
/// rule, read here through the pane's counter).
#[gpui::test]
fn a_tab_drag_frame_reshapes_no_pane_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    cx.update(|cx| cx.background_executor().allow_parking());
    let (shell, pane) = shell_with_a_live_pane(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            // The spawned tab is active; the pane lives on tab 0,
            // which the drag's frames must keep painting.
            shell.tabs.activate_index(0);
        });
    });
    let handle = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(800.), px(600.)),
                    })),
                    ..Default::default()
                },
                |_, _| shell.clone(),
            )
        })
        .expect("open the shell's window");
    let visual = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    let frame = |visual: &mut gpui::VisualTestContext| {
        visual.run_until_parked();
        visual.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    };
    // The pane paints until its grid stands still.
    let mut standing = None;
    let mut quiet = 0;
    for _ in 0..60 {
        frame(visual);
        let reshaped = visual.update(|_, cx| pane.read(cx).reshaped_rows());
        if standing == Some(reshaped) {
            quiet += 1;
            if quiet >= 3 {
                break;
            }
        } else {
            quiet = 0;
            standing = Some(reshaped);
        }
    }
    let standing = standing.expect("the pane painted");
    drag_row_to(visual, 0, 1);
    for _ in 0..3 {
        frame(visual);
    }
    let after = visual.update(|_, cx| pane.read(cx).reshaped_rows());
    assert_eq!(after, standing, "the drag paints no terminal row");
    visual.update(|window, _| window.remove_window());
}

/// The strip band's handle is the band's own (panel-bands decision
/// 15): a drag on it reaches the shell and resizes the strip band
/// there, and no write lands inside the debounce.
#[gpui::test]
fn a_drag_on_the_strip_band_s_handle_resizes_it_in_the_shell(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let state = absent_panels_state();
    let shell = shell_with_tabs(cx, "strip-drag", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    let band = bounds_of(&mut visual, "band-tab-strip");
    let (edge, height) = laid_band(&shell, cx, SHELL_BAND_ID).expect("the strip stands");
    // The handle hugs the band's pane-facing edge: its top for a
    // band below the pane, its bottom for one above. The handle is
    // the boundary with the pane, so the pointer grows the band by
    // travelling toward the pane's far side.
    let handle_at_bottom = edge == crate::panels::BandEdge::Top;
    let y = if handle_at_bottom {
        band.origin.y + band.size.height - px(2.)
    } else {
        band.origin.y + px(2.)
    };
    let press = gpui::Point {
        x: band.origin.x + px(100.),
        y,
    };
    let way = if handle_at_bottom { 1.0_f32 } else { -1.0 };
    visual.simulate_mouse_down(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    for travel in [30.0_f32, 60.0] {
        let to = gpui::Point {
            x: press.x,
            y: press.y + px(way * travel),
        };
        visual.simulate_mouse_move(
            to,
            Some(gpui::MouseButton::Left),
            gpui::Modifiers::default(),
        );
        draw_a_frame(&mut visual);
    }
    visual.simulate_mouse_up(press, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(&mut visual);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((edge, height + 30)),
        "the strip band's height grown by the travel past the move that began the drag"
    );
    assert!(!state.exists(), "a drag's moves wait for the debounce");
}

/// The strip band is under the user's control like every band
/// (panel-bands decision 5): its menu's move and hide, and its
/// palette row's toggle, each change the band and reach the state
/// file, never the config.
#[gpui::test]
fn the_strip_band_s_menu_and_palette_row_move_hide_and_show_it_through_the_state_file(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("strip-controls");
    let plugin_dir = ScratchDir::new("strip-controls-plugins");
    std::fs::create_dir_all(plugin_dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins_with_state(plugin_dir.0.join("plugins"), &state, cx);
    keep_scratch(plugin_dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            shell.tabs.spawn(false);
        });
    });
    let config = cx.update(|cx| shell.read(cx).config.clone());

    // The menu's move: the strip takes the top edge.
    cx.update(|cx| Shell::band_menu_pick(&shell, SHELL_BAND_ID, BandMenuPick::MoveToTop, cx));
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )),
        "moved above the pane"
    );
    assert_eq!(
        written_strip(&state),
        Some(crate::panels::BandState {
            edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
            hidden: false,
            height_px: crate::panels::STRIP_BAND_HEIGHT,
        }),
        "the move is written"
    );

    // The menu's hide: the strip lays no row, and its entry says so.
    cx.update(|cx| Shell::band_menu_pick(&shell, SHELL_BAND_ID, BandMenuPick::Hide, cx));
    pump_panels(&shell, cx);
    assert_eq!(laid_band(&shell, cx, SHELL_BAND_ID), None, "hidden");
    assert_eq!(
        written_strip(&state).map(|entry| entry.hidden),
        Some(true),
        "the hide is written"
    );

    // Its palette row brings it back, as it was left.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.toggle_band(SHELL_BAND_ID, cx)));
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((
            crate::panels::BandEdge::Top,
            crate::panels::STRIP_BAND_HEIGHT
        )),
        "shown again, where it was left"
    );
    assert_eq!(
        written_strip(&state),
        Some(crate::panels::BandState {
            edge: dropterm::core::plugins_manifest::DeclaredEdge::Top,
            hidden: false,
            height_px: crate::panels::STRIP_BAND_HEIGHT,
        }),
        "the show is written"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "never the config"
    );
}

/// The tab bar's chord is the way back from a hide: `Ctrl+Shift+J`
/// fires the strip band's verb from the default key map, and that
/// verb hides and shows the band through the state file, never the
/// config (the chips band's own chord's shape).
#[gpui::test]
fn the_tab_bar_s_chord_hides_and_shows_the_strip_band_through_the_state_file(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("strip-chord");
    let plugin_dir = ScratchDir::new("strip-chord-plugins");
    std::fs::create_dir_all(plugin_dir.0.join("plugins")).expect("the plugins dir");
    let shell = shell_over_plugins_with_state(plugin_dir.0.join("plugins"), &state, cx);
    keep_scratch(plugin_dir);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            shell.tabs.spawn(false);
        });
    });
    let config = cx.update(|cx| shell.read(cx).config.clone());
    let mut visual = draw_band_probe(&shell, None, cx);

    // The chord's action, as the key map resolves the press.
    let pressed = gpui::Keystroke {
        key: "j".to_owned(),
        key_char: None,
        modifiers: gpui::Modifiers {
            control: true,
            shift: true,
            ..gpui::Modifiers::default()
        },
    };
    let chord = crate::terminal::input::matched_action(
        &crate::terminal::input::default_key_binds(),
        &pressed,
    )
    .expect("the chord fires an action");
    assert_eq!(
        chord,
        crate::terminal::input::TermAction::ToggleBand(SHELL_BAND_ID.to_owned()),
        "the strip band's own verb"
    );

    verb(&mut visual, &shell, &chord);
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        None,
        "hidden by the chord"
    );
    assert_eq!(
        written_strip(&state).map(|entry| entry.hidden),
        Some(true),
        "the hide is written"
    );

    verb(&mut visual, &shell, &chord);
    pump_panels(&shell, cx);
    assert_eq!(
        laid_band(&shell, cx, SHELL_BAND_ID),
        Some((
            crate::panels::BandEdge::Bottom,
            crate::panels::STRIP_BAND_HEIGHT
        )),
        "shown again by the same chord, where it was left"
    );
    assert_eq!(
        written_strip(&state).map(|entry| entry.hidden),
        Some(false),
        "the show is written"
    );
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "never the config"
    );
}

/// No content lays under the handle (panel-bands decision 25): a
/// band's chips and the strip's tab rows stay clear of the lane
/// the frame keeps at the pane-facing edge, on both band edges. A
/// chip or a row under the lane would hand its press to a resize.
#[gpui::test]
fn chips_and_tab_rows_lay_clear_of_the_handle_s_lane_on_both_band_edges(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.spawn(false);
            shell.tabs.spawn(false);
        });
    });
    // Both bands free, a top-anchored drawer: below the pane, the
    // lane at the top of each.
    let mut visual = draw_band_probe(&shell, None, cx);
    let (chips, chip) = (
        bounds_of(&mut visual, "band-chips"),
        bounds_of(&mut visual, "band-chip-chips-cwd"),
    );
    let (strip, row) = (
        bounds_of(&mut visual, "band-tab-strip"),
        bounds_of(&mut visual, "tab-row-0"),
    );
    assert!(
        clear_of_the_lane(chips, chip, crate::panels::BandEdge::Bottom),
        "a chip clear of the lane under it: {chip:?} in {chips:?}"
    );
    assert!(
        clear_of_the_lane(strip, row, crate::panels::BandEdge::Bottom),
        "a tab row clear of the lane under it: {row:?} in {strip:?}"
    );
    close_probe(visual);

    // Both moved to the top edge, the band menu's door: above the
    // pane, the lane at the bottom of each.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            for id in [CHIPS_BAND_ID, SHELL_BAND_ID] {
                shell
                    .bands
                    .get_mut(id)
                    .expect("the band")
                    .move_to(crate::panels::BandEdge::Top);
            }
        });
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    let (chips, chip) = (
        bounds_of(&mut visual, "band-chips"),
        bounds_of(&mut visual, "band-chip-chips-cwd"),
    );
    let (strip, row) = (
        bounds_of(&mut visual, "band-tab-strip"),
        bounds_of(&mut visual, "tab-row-0"),
    );
    assert!(
        clear_of_the_lane(chips, chip, crate::panels::BandEdge::Top),
        "a chip clear of the lane over it: {chip:?} in {chips:?}"
    );
    assert!(
        clear_of_the_lane(strip, row, crate::panels::BandEdge::Top),
        "a tab row clear of the lane over it: {row:?} in {strip:?}"
    );
}

/// The shell's own chip alone stands the chips band (panel-bands
/// decision 8): with the band declared and no view seated in it,
/// nothing stands until a progress item or a paste's refusal is
/// held, and nothing stands again once both are gone. The band's
/// stand rule reads the state its chips are built from.
#[gpui::test]
fn a_native_chip_alone_stands_the_chips_band(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_declared_bands(cx, &["chips"]);
    let standing = |cx: &mut gpui::TestAppContext| -> Vec<String> {
        cx.update(|cx| {
            standing_bands(shell.read(cx), Edge::Top)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect()
        })
    };
    assert_eq!(
        standing(cx),
        Vec::<String>::new(),
        "declared, with no view seated and no chip held: nothing stands"
    );

    // A progress item alone.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = Some(dropterm::core::status::ProgressItem {
                id: "deploy".to_owned(),
                title: "deploy".to_owned(),
                total: Some(10),
                done: 4,
                cancellable: true,
            });
        });
    });
    assert_eq!(
        standing(cx),
        ["chips"],
        "a progress item alone stands the band"
    );
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chips").is_some(),
        "the band paints"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_some(),
        "with its own chip"
    );
    close_probe(visual);

    // A paste's refusal alone, the progress item gone.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = None;
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now() + STATUS_REFUSAL_FLASH,
            ));
        });
    });
    assert_eq!(standing(cx), ["chips"], "a refusal alone stands the band");
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chip-shell-refusal").is_some(),
        "with its verdict chip"
    );
    close_probe(visual);

    // Both gone.
    cx.update(|cx| shell.update(cx, |shell, _| shell.paste_refusal = None));
    assert_eq!(
        standing(cx),
        Vec::<String>::new(),
        "and nothing stands again"
    );
}

/// Every band's element hands the shell its two controls, the
/// handle's drag and the menu's picks: the strip band's frame and
/// every other band's view take the same two callbacks, and each
/// routes into the shell. The Kit's menu is reachable by no
/// headless pin (PB8), so the tie is held by its source, the way
/// the New Tab row's is.
#[test]
fn every_band_s_element_reports_its_controls_to_the_shell() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let bands = production
        .split("fn standing_bands(")
        .nth(1)
        .expect("the bands stand")
        .split("\n    }\n")
        .next()
        .expect("standing_bands' body");
    assert_eq!(
        bands.matches(".on_resize(on_resize)").count(),
        2,
        "the strip band's frame and every other band's view report the drag:\n{bands}"
    );
    assert_eq!(
        bands.matches(".on_menu_pick(on_menu_pick)").count(),
        2,
        "and the menu's picks:\n{bands}"
    );
    let drag = production
        .split("fn band_on_resize(")
        .nth(1)
        .expect("the drag stands")
        .split("\n    }\n")
        .next()
        .expect("band_on_resize's body");
    let picks = production
        .split("fn band_on_menu_pick(")
        .nth(1)
        .expect("the picks stand")
        .split("\n    }\n")
        .next()
        .expect("band_on_menu_pick's body");
    assert!(
        drag.contains("shell.band_resized(id, height, cx)")
            && picks.contains("Self::band_menu_pick(&shell, id, pick, cx)"),
        "and each callback lands in the shell's own door:\n{drag}\n{picks}"
    );
}

/// The column composes through the one composer: no headless test
/// renders the real column, since it needs a live pane, so the tie
/// from `band_column` to the composer is held by its source.
#[test]
fn band_column_composes_its_rows_through_the_one_composer() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let band = production
        .split("fn band_column(")
        .nth(1)
        .expect("the column stands")
        .split("\n    }\n")
        .next()
        .expect("band_column's body");
    assert!(
        band.contains("crate::panels::column_rows(&self.standing(self.inputs.geometry.edge))")
            && band.contains("Self::column_children(&rows, pane_area, bands)"),
        "the rows come from the band state, and the composer lays them:\n{band}"
    );
}

/// The popup layer wraps the column before the slide applies
/// (settings-popup spec, R7), so show and hide carry the terminal
/// and its popup as one: in the render, the column, then the
/// layer, then the slide, and the terminal's own overlays after.
#[test]
fn the_popup_layer_wraps_the_column_before_the_slide_applies() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let render = production
        .split("impl gpui::Render for Shell {\n")
        .nth(1)
        .expect("the Shell's render")
        .split("\nimpl Shell {\n")
        .next()
        .expect("the render's own");
    let column = render
        .find("        let column = self.band_column(cx);\n")
        .expect("the column");
    let layer = render
        .find("        let mut band = self.popup_layer(column);\n")
        .expect("the popup layer");
    let slide = render
        .find("        band = self.slide(band);\n")
        .expect("the slide");
    assert!(
        column < layer && layer < slide,
        "the column, then the popup layer, then the slide"
    );
}

/// The column composes its rows around the pane (panel-bands
/// decision 4): the top rows in their order, the pane, then the
/// bottom rows, each row taking its own band's element and the
/// strip row the strip's.
#[gpui::test]
fn the_column_lays_the_top_rows_then_the_pane_then_the_bottom_rows(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let rows = crate::panels::ColumnRows {
        top: vec![
            crate::panels::ColumnRow::Band("logs".to_owned()),
            crate::panels::ColumnRow::Strip,
        ],
        bottom: vec![
            crate::panels::ColumnRow::Band("chips".to_owned()),
            crate::panels::ColumnRow::Band("build".to_owned()),
        ],
    };
    let (_, cx) = cx.add_window_view(|_window, _cx| ColumnHost { rows });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    let mut under = px(0.);
    for selector in ["row-logs", "row-strip", "pane", "row-chips", "row-build"] {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} lays"));
        assert!(
            bounds.origin.y >= under,
            "{selector} lays under the row before it: {bounds:?}"
        );
        under = bounds.origin.y + bounds.size.height;
    }
}

/// The distinct `(top, bottom)` border widths, in px, of the
/// quads painted in the hairline's color, and how many quads the
/// frame painted in all. The probe draws several frames and the
/// scene keeps a quad for each, so one frame's hairline comes back
/// more than once.
fn hairline_widths(
    visual: &mut gpui::VisualTestContext,
    hairline: gpui::Hsla,
) -> (Vec<(f32, f32)>, usize) {
    visual.update(|window, _cx| {
        let painted = window.painted_quads();
        let mut widths: Vec<(f32, f32)> = Vec::new();
        for quad in painted.iter().filter(|quad| quad.border_color == hairline) {
            let width = (
                quad.border_widths.top.as_f32(),
                quad.border_widths.bottom.as_f32(),
            );
            if !widths.contains(&width) {
                widths.push(width);
            }
        }
        (widths, painted.len())
    })
}

/// The strip band's hairline stands on the edge facing the pane on
/// both band edges (panel-bands open question 7): on the band's
/// top when it sits below the pane, on its bottom when moved
/// above it.
#[gpui::test]
fn the_strip_band_s_hairline_stands_on_the_edge_facing_the_pane_on_both_band_edges(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_, fg) = tab_bar::strip_pair(None);
    let hairline = gpui::Hsla {
        a: tab_bar::BORDER_ALPHA,
        ..fg
    };
    // The free edge of a top-anchored drawer: below the pane.
    let shell = shell_with_tabs(cx, "strip-hairline", 2);
    let mut visual = draw_band_probe(&shell, None, cx);
    let (widths, painted) = hairline_widths(&mut visual, hairline);
    assert!(
        widths.len() == 1 && widths[0].0 > 0. && widths[0].1 == 0.,
        "below the pane the hairline is the band's top edge, and the only one in its color: {widths:?} of {painted} quads"
    );
    close_probe(visual);

    // Moved to the top edge, the band menu's door: above the pane.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .bands
                .get_mut(SHELL_BAND_ID)
                .expect("the strip band")
                .move_to(crate::panels::BandEdge::Top);
        });
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    let (widths, painted) = hairline_widths(&mut visual, hairline);
    assert!(
        widths.len() == 1 && widths[0].0 == 0. && widths[0].1 > 0.,
        "above the pane the hairline is the band's bottom edge, and the only one in its color: {widths:?} of {painted} quads"
    );
}

/// A paneless Shell over a plugin dir whose one manifest declares
/// `bands` and nothing else: no activation, so no script ever
/// loads, and the bands stand by their declarations alone.
fn shell_over_declared_bands(cx: &mut gpui::TestAppContext, bands: &[&str]) -> Entity<Shell> {
    let dir = ScratchDir::new("declared-bands");
    let plugin = dir.0.join("plugins").join("toolkit");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    let declared: Vec<String> = bands
        .iter()
        .map(|id| format!(r#"{{ "id": "{id}" }}"#))
        .collect();
    std::fs::write(
        plugin.join("plugin.json"),
        format!(r#"{{ "bands": [{}] }}"#, declared.join(", ")),
    )
    .expect("the manifest");
    let shell = shell_over_plugins_with_state(dir.0.join("plugins"), &absent_panels_state(), cx);
    keep_scratch(dir);
    shell
}

/// The catalog the palette opens over.
fn catalog(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<Command> {
    cx.update(|cx| shell.read(cx).palette_catalog())
}

/// The catalog's `Bands` rows' ids, in catalog order.
fn band_row_ids(catalog: &[Command]) -> Vec<&str> {
    catalog
        .iter()
        .filter(|row| row.section == Section::Bands)
        .map(|row| row.id.as_str())
        .collect()
}

/// The catalog's `Bands` rows' chord hints, in catalog order.
fn band_row_chords(catalog: &[Command]) -> Vec<Option<String>> {
    catalog
        .iter()
        .filter(|row| row.section == Section::Bands)
        .map(|row| row.chord.clone())
        .collect()
}

/// The `Bands` row at `at`, in catalog order.
fn band_row(catalog: &[Command], at: usize) -> &Command {
    catalog
        .iter()
        .filter(|row| row.section == Section::Bands)
        .nth(at)
        .unwrap_or_else(|| panic!("no Bands row {at}"))
}

/// Run a shell verb through the handoff the keyboard and the
/// palette's route share, in the probe's window.
fn verb(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    action: &crate::terminal::input::TermAction,
) {
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(action, TabId(0), window, cx);
        });
    });
}

/// The catalog lists one `Bands` row per band, in declaration
/// order, the strip band's first since it is a band too
/// (panel-bands PB12): the chips band's is the registry's
/// `toggle_status_bar` row and the strip's the registry's
/// `toggle_tab_strip` row, each under its default chord, and the
/// others are `toggle_band_<id>` and unbound until bound. No id
/// stands twice in the catalog, and a hidden band keeps its row,
/// since it needs it to come back.
#[expect(
    clippy::too_many_lines,
    reason = "the catalog's one walk: ids, chords, labels, verbs, a bound chord, the script rows' order, and a hidden band's row"
)]
#[gpui::test]
fn the_palette_s_catalog_lists_one_row_per_band_under_bands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_declared_bands(cx, &["chips", "build", "logs"]);
    let unbound = catalog(&shell, cx);
    assert_eq!(
        band_row_ids(&unbound),
        [
            "toggle_tab_strip",
            "toggle_status_bar",
            "toggle_band_build",
            "toggle_band_logs",
        ],
        "one row per band, in declaration order"
    );
    assert_eq!(
        band_row_chords(&unbound),
        [
            Some("Ctrl + Shift + J".to_owned()),
            Some("Ctrl + Shift + B".to_owned()),
            None,
            None
        ],
        "the strip's and the chips band's chords, and no other"
    );
    assert_eq!(band_row(&unbound, 0).label, "Toggle the tab bar");
    assert_eq!(band_row(&unbound, 1).label, "Toggle the chips band");
    assert_eq!(
        band_row(&unbound, 0).verb,
        Verb::ToggleBand("tab-strip".to_owned()),
        "the strip's row carries its own id"
    );
    assert_eq!(
        band_row(&unbound, 2).verb,
        Verb::ToggleBand("build".to_owned()),
        "the verb carries the band's own id"
    );
    let mut every: Vec<&str> = unbound.iter().map(|row| row.id.as_str()).collect();
    every.sort_unstable();
    let before = every.len();
    every.dedup();
    assert_eq!(
        before,
        every.len(),
        "no id stands twice: the registry's row took its seat under Bands"
    );

    // A chord the user bound reaches its row through the shell's
    // config, the chips band's on its kept id.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let alt = dropterm::core::keybinds::ModifierName::Alt;
            shell.config.custom_key_binds.insert(
                "toggle_status_bar".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![alt],
                    key: "J".to_owned(),
                },
            );
            shell.config.custom_key_binds.insert(
                "toggle_band_build".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![alt],
                    key: "G".to_owned(),
                },
            );
        });
    });
    assert_eq!(
        band_row_chords(&catalog(&shell, cx)),
        [
            Some("Ctrl + Shift + J".to_owned()),
            Some("Alt + J".to_owned()),
            Some("Alt + G".to_owned()),
            None
        ],
        "a customized binding survives on the kept ids, and a band's own id is keybindable"
    );

    // The script commands follow the bands: each row searchable
    // from launch, under the script namespace's id.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.note_script_commands(
                vec![dropterm::core::keybinds::CommandRow {
                    name: "greet".to_owned(),
                    description: "Say hello".to_owned(),
                    plugin: Some("greeter".to_owned()),
                }],
                cx,
            );
        });
    });
    let with_scripts = catalog(&shell, cx);
    let scripts: Vec<(&str, &str)> = with_scripts
        .iter()
        .filter(|row| row.section == Section::ScriptCommands)
        .map(|row| (row.id.as_str(), row.label.as_str()))
        .collect();
    assert_eq!(
        scripts,
        [("script/greet", "Say hello")],
        "one row per script command"
    );
    let last_band = with_scripts
        .iter()
        .rposition(|row| row.section == Section::Bands)
        .expect("the bands list");
    let first_script = with_scripts
        .iter()
        .position(|row| row.section == Section::ScriptCommands)
        .expect("the script commands list");
    assert!(
        last_band < first_script,
        "the bands' rows stand before the script commands'"
    );

    // A hidden band keeps its row.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| shell.toggle_band("build", cx));
    });
    assert_eq!(
        band_row_ids(&catalog(&shell, cx)).len(),
        4,
        "a hidden band still lists: it needs its row to come back"
    );
}

/// The palette opens over the catalog the shell composes: no test
/// opens it without a pane, so the one line is held by its source.
#[test]
fn the_palette_opens_over_the_catalog_the_shell_composes() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let open = production
        .split("fn toggle_palette(")
        .nth(1)
        .expect("the open stands")
        .split("\n    }\n")
        .next()
        .expect("the open's body");
    assert!(
        open.contains("let catalog = self.palette_catalog();"),
        "the open composes through the one catalog:\n{open}"
    );
    assert_eq!(
        production
            .matches("dropterm::core::palette::compose(")
            .count(),
        1,
        "and that catalog is the one place the catalog is composed"
    );
}

/// The chord hides and shows the chips band through the state
/// file, never the config (panel-bands ruling 32): `Ctrl+Shift+B`
/// resolves to the status bar's verb, and that verb, the band's
/// own verb, and a palette pick's verb all land in one funnel.
#[gpui::test]
fn the_chord_s_verb_hides_and_shows_the_chips_band_through_the_state_file_never_the_config(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-chord");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let config = cx.update(|cx| shell.read(cx).config.clone());
    let mut visual = draw_band_probe(&shell, None, cx);

    // The chord's action, as the key map resolves its registry row.
    let chord = crate::terminal::input::action_from_id("toggle_status_bar")
        .expect("the registry row resolves");
    assert_eq!(chord, crate::terminal::input::TermAction::ToggleStatusBar);
    verb(&mut visual, &shell, &chord);
    assert!(read_chips_band(&shell, cx).1, "hidden by the chord");
    assert!(
        !written(&state, |entry| entry.hidden),
        "the write waits for the tick"
    );
    pump_panels(&shell, cx);
    assert!(
        written(&state, |entry| entry.hidden),
        "written to the state file"
    );

    verb(
        &mut visual,
        &shell,
        &crate::terminal::input::TermAction::ToggleBand(CHIPS_BAND_ID.to_owned()),
    );
    pump_panels(&shell, cx);
    assert!(
        !read_chips_band(&shell, cx).1,
        "shown again by the band's own verb, the palette pick's"
    );
    assert!(written(&state, |entry| !entry.hidden));

    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        config,
        "config.ron's keys are not touched"
    );
}

/// A stale id, a band no plugin declares any more, plans nothing
/// and costs one line: no flag moves and nothing is written.
#[gpui::test]
fn a_stale_band_toggle_plans_nothing_and_costs_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("band-stale");
    let shell = shell_over_a_chipped_band_at(cx, THREE_CHIPS, &state);
    let mut visual = draw_band_probe(&shell, None, cx);
    verb(
        &mut visual,
        &shell,
        &crate::terminal::input::TermAction::ToggleBand("gone".to_owned()),
    );
    assert_eq!(
        read_chips_band(&shell, cx),
        (DeclaredEdge::Free, false, 28),
        "no flag moves"
    );
    pump_panels(&shell, cx);
    assert!(!state.exists(), "nothing is written");
}

/// The drain routes real host events into the band state
/// (panel-bands): a plugin's view seated in a declared band
/// answers an ask, the mirror's fact crosses to it, and the chip
/// paints off the reply that landed through the drain. The
/// paneless floor never dispatches, so the test seeds the host by
/// hand, the ask carrying the mirror a pane'd refresh would hold.
#[gpui::test]
fn the_drain_routes_real_host_events_into_the_band_state(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("segments");
    let plugin = dir.0.join("plugins").join("net");
    std::fs::create_dir_all(&plugin).expect("plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
        plugin.join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.panel_view('net', { container = 'chips', title = 'Net' }, function(ctx)\n\
               return { rows = {\n\
                 { chip = 'cwd', text = 'cwd' },\n\
                 { text = 'ctx:' .. tostring(ctx.cwd) },\n\
               } }\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // Phase 1: the registry lands. The first pump's startup mark
    // is the work item that loads the script (declared
    // `on_startup`), and the load reports its view through the
    // drain.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pump(cx);
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "net")
        }),
        "the load's view sync must land through the drain"
    );
    // Phase 2: the ask carries the mirror the shell holds, under
    // the token the rail armed, and the reply lands in the state
    // through the drain.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.status_mirror = serde_json::json!({ "cwd": "/home/u/src" });
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("net")),
        "the drain must route the ask's reply into the state"
    );
    assert_eq!(
        cx.update(|cx| view_text(shell.read(cx), "net").expect("the view's answer landed")),
        "ctx:/home/u/src",
        "the ctx crossed: the view answered with the mirrored cwd"
    );
    // Phase 2: the band paints the chip off the landed reply.
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chip-net-cwd").is_some(),
        "a real reply lands in the band through the drain"
    );
}

/// The reserved emit's surviving half (panel-bands): a script's
/// `emit('status-refresh')` lands as a dirty request, and the
/// drain's arm marks the rail dirty, so the next ask is due at
/// once, with no interval past.
#[gpui::test]
fn a_scripted_status_refresh_pulls_the_rail_s_ask(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("refresh-pull");
    let plugin = dir.0.join("plugins").join("net");
    std::fs::create_dir_all(&plugin).expect("plugin dir");
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
        plugin.join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.panel_view('net', { container = 'right-rail', title = 'Net' }, function()\n\
               return { rows = { { text = 'x' } } }\n\
             end)\n\
             d.on('wake', function() d.emit('status-refresh', {}) end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pump(cx);
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "net")
        }),
        "the load's view sync lands through the drain"
    );
    // The sync arms the boot ask. With it spent, and no interval
    // past (every decision reads the same instant), nothing is due.
    let asked_at = Instant::now();
    let due = |cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.requery_due(asked_at, true, None).is_some()
            })
        })
    };
    assert!(due(cx), "the sync arms the boot ask");
    assert!(
        !due(cx),
        "the boot ask spent, and no pull yet: nothing is due with no interval past"
    );
    // The scripted refresh: the host translates the reserved emit
    // into the dirty request, and the drain's arm marks the rail.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let pulled = loop {
        let pulled = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.panel_rail.requery_due(asked_at, true, None).is_some()
            })
        });
        if pulled || Instant::now() >= deadline {
            break pulled;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        pulled,
        "the dirty pull makes the rail's next ask due at once"
    );
}

/// The drain stores the script progress item (progress-slot spec)
/// and the chips band carries it (panel-bands decision 8): the
/// shell's own progress chip paints while an item stands, with no
/// plugin chip beside it, and leaves when the script finishes it.
/// The fixture declares the chips band and seats no view in it, so
/// the band stands on the shell's own chip or not at all.
#[gpui::test]
fn the_drain_stores_the_script_progress_item_and_the_band_carries_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("progress");
    std::fs::create_dir_all(dir.0.join("plugins").join("deploy")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("deploy").join("plugin.json"),
        r#"{ "bands": [{ "id": "chips" }], "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
            dir.0.join("plugins").join("deploy").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.on('go', function() d.progress.open('deploy', { title = 'Deploying', total = 10 }) end)\n\
             d.on('stop', function() d.progress.finish('deploy') end)",
        )
        .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let send = |event: &str, cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::Emit {
                        event: event.to_owned(),
                        payload: serde_json::json!({}),
                    });
            });
        });
    };
    // Drain until the stored item answers a predicate, or the
    // deadline passes: the host thread works off its own clock.
    let settle = |want: fn(Option<&dropterm::core::status::ProgressItem>) -> bool,
                  cx: &mut gpui::TestAppContext| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let stored = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.script_progress.clone()
                })
            });
            if want(stored.as_ref()) || Instant::now() >= deadline {
                return stored;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let item = dropterm::core::status::ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 0,
        cancellable: false,
    };

    // Before any item: no chip, and no band.
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("band-chips").is_none(),
        "no item, no chip, no band"
    );

    // Open: the drain stores the whole item, and the chips band
    // stands on its own chip.
    send("go", cx);
    assert_eq!(
        settle(|item| item.is_some_and(|item| item.id == "deploy"), cx),
        Some(item.clone()),
        "the drain must store the host's whole item"
    );
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("band-chips").is_some(),
        "the chips band stands on the progress chip alone"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_some(),
        "the chips band carries the progress chip"
    );

    // Finish empties the seat, and the chip leaves with it.
    send("stop", cx);
    assert_eq!(
        settle(|item| item.is_none(), cx),
        None,
        "finish empties the seat"
    );
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_none(),
        "no item, no chip"
    );
    assert!(
        visual.debug_bounds("band-chips").is_none(),
        "and no band: nothing else stands in it"
    );
}
/// The shell's progress chip's address: the shell's own view,
/// the chip `progress`.
fn progress_chip_key() -> ChipKey {
    ChipKey {
        seat: ChipSeat::View(SHELL_CHIPS.to_owned()),
        chip: "progress".to_owned(),
    }
}

/// Click the chips band's progress chip, the item standing: the
/// band reports the click as the shell's own, and the shell forks
/// on the item.
fn click_progress_chip(
    shell: &mut Shell,
    item: dropterm::core::status::ProgressItem,
    cx: &mut Context<Shell>,
) {
    shell.script_progress = Some(item);
    shell.band_chip_pressed(&progress_chip_key(), &ChipClick::Progress, cx);
}

#[gpui::test]
fn a_cancellable_chip_click_emits_the_four_key_cancel_and_a_plain_one_copies(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("progress-click");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(plugins.join("listener")).expect("the plugin dir");
    std::fs::write(plugins.join("listener").join("plugin.lua"), SLOT_ECHO)
        .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    // The startup mark, as the dialog harness sends it (see
    // `mount_dialog_in_shell`): the listener loads behind it, and
    // no pump sends a second.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.startup_marked = true;
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
        });
    });
    let item = |cancellable: bool| dropterm::core::status::ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 3,
        cancellable,
    };
    // The listener's echo, read once it lands: the shell drains
    // until the dialog the handler opens is pending.
    let echo = |cx: &mut gpui::TestAppContext| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let pending = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.pending_dialog.clone()
                })
            });
            if pending.is_some() || Instant::now() >= deadline {
                return pending;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    // A cancellable chip: the click is the cancel and nothing
    // else. No copy flashes, the chip stays for the script to
    // finish, and the listener hears exactly the four keys.
    cx.update(|cx| shell.update(cx, |shell, cx| click_progress_chip(shell, item(true), cx)));
    assert_eq!(
        cx.update(|cx| {
            shell
                .read(cx)
                .chip_copied
                .as_ref()
                .map(|(key, _)| key.clone())
        }),
        None,
        "the cancel click copies nothing"
    );
    assert!(
        cx.update(|cx| shell.read(cx).script_progress.is_some()),
        "the chip stays until the script finishes it"
    );
    let spec = echo(cx).expect("the listener heard the cancel");
    assert_eq!(
        spec.title, "element_id kind slot surface | cancel | deploy | - | -",
        "exactly the contract's four keys: surface, slot, element_id, kind"
    );

    // A plain chip: the click is the band's copy, and nothing
    // rides the bus. The echo above is the positive control.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.pending_dialog = None;
            shell.chip_copied = None;
        });
    });
    cx.update(|cx| shell.update(cx, |shell, cx| click_progress_chip(shell, item(false), cx)));
    assert_eq!(
        cx.update(|cx| {
            shell
                .read(cx)
                .chip_copied
                .as_ref()
                .map(|(key, _)| key.clone())
        }),
        Some(progress_chip_key()),
        "the copy verb ran: its flash stands on the progress chip"
    );
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("Deploying 30%".to_owned()),
        "the display without the glyph, the copy segments' payload"
    );
    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        let heard = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.pending_dialog.is_some()
            })
        });
        assert!(!heard, "a plain chip's click emits nothing");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The shell's own progress chip leads the chips band, and gives
/// its seat first when the band overflows (panel-bands decision
/// 8): a column with room for the plugin chips and none for it
/// beside them keeps the plugin chips and drops it. A band
/// overflows only at its cap, so the column is one too short for
/// a second row: left to grow, the band would wrap the chip
/// instead. The widths are read off a wide frame, and that window
/// closes before the narrow one opens: two probe windows painting
/// one shell's bands would fight over one recorder cell and never
/// settle.
/// The pasted chip's click (py-6 revival): the closed action
/// set's second word is the images panel's door, the one the
/// band menu row and the chord ride. The chip is a view chip —
/// the core chips' own seat here — and the panel opens over the
/// active tab, wherever the chip sits.
#[gpui::test]
fn a_chip_s_open_images_panel_action_opens_the_panel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("images-chip-click");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(&plugins).expect("the plugins dir");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    let key = ChipKey {
        seat: ChipSeat::View("core-chips".to_owned()),
        chip: "pasted".to_owned(),
    };
    assert!(
        !cx.update(|cx| shell.read(cx).images_panel.is_open()),
        "the panel starts closed"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.band_chip_pressed(
                &key,
                &ChipClick::Action(dropterm::core::slots::ChipAction::OpenImagesPanel),
                cx,
            );
        });
    });
    assert!(
        cx.update(|cx| shell.read(cx).images_panel.is_open()),
        "the click is the panel's door"
    );
}

#[gpui::test]
fn the_progress_chip_leads_the_chips_band_and_drops_first(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(
        cx,
        "    { chip = 'a', text = 'a' },\n    { chip = 'b', text = 'b' },",
    );
    column_height(&shell, cx, 56.);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = Some(dropterm::core::status::ProgressItem {
                id: "deploy".to_owned(),
                title: "deploy".to_owned(),
                total: Some(10),
                done: 4,
                cancellable: true,
            });
        });
    });
    // Wide: the progress chip leads, left of the first plugin chip.
    let mut wide = draw_band_probe(&shell, Some(2000.0), cx);
    let progress = wide
        .debug_bounds("band-chip-shell-progress")
        .expect("the progress chip paints");
    let a = wide
        .debug_bounds("band-chip-chips-a")
        .expect("the first plugin chip");
    let band = wide.debug_bounds("band-chips").expect("the band");
    assert!(
        progress.origin.x + progress.size.width <= a.origin.x,
        "the progress chip leads: {progress:?} before {a:?}"
    );
    // The band's own padding at each end is read off the wide frame.
    let pad = progress.origin.x - band.origin.x;
    wide.update(|window, _| window.remove_window());
    cx.run_until_parked();
    // A column with room for the progress chip alone, and for the
    // two plugin chips together, but not for all three: beside the
    // whole progress chip no plugin chip seats, the elision remedy
    // seats the first beside an elided one and drops the second, and
    // only the progress chip giving its seat first leaves the two
    // plugin chips standing.
    let narrow = progress.size.width + 2.0 * pad + gpui::px(2.0);
    let mut narrow_view = draw_band_probe(&shell, Some(f32::from(narrow)), cx);
    assert!(
        narrow_view
            .debug_bounds("band-chip-shell-progress")
            .is_none(),
        "the progress chip gives its seat first"
    );
    assert!(
        narrow_view.debug_bounds("band-chip-chips-a").is_some()
            && narrow_view.debug_bounds("band-chip-chips-b").is_some(),
        "and the plugin chips stand"
    );
}
/// The paste-refusal verdict is the shell's own chip (panel-bands
/// decision 8, this plan's default 1): it stands on the chips band
/// while its window stands, behind the progress chip and before
/// the plugin chips, and one refresh past its window retires it.
#[gpui::test]
fn the_refusal_chip_stands_on_the_chips_band_for_its_window(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.script_progress = Some(dropterm::core::status::ProgressItem {
                id: "deploy".to_owned(),
                title: "deploy".to_owned(),
                total: Some(10),
                done: 4,
                cancellable: true,
            });
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now() + STATUS_REFUSAL_FLASH,
            ));
        });
    });
    let mut visual = draw_band_probe(&shell, Some(2000.0), cx);
    let progress = visual
        .debug_bounds("band-chip-shell-progress")
        .expect("the progress chip paints");
    let refusal = visual
        .debug_bounds("band-chip-shell-refusal")
        .expect("the refusal chip paints");
    let first = visual
        .debug_bounds("band-chip-chips-cwd")
        .expect("the first plugin chip");
    assert!(
        progress.origin.x + progress.size.width <= refusal.origin.x
            && refusal.origin.x + refusal.size.width <= first.origin.x,
        "the shell's chips lead, the progress chip first: {progress:?} {refusal:?} {first:?}"
    );
    // The window passes: one refresh retires the chip, and the
    // progress chip stays.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            if let Some((_, until)) = shell.paste_refusal.as_mut() {
                *until = Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .expect("a second ago stands");
            }
        });
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("band-chip-shell-refusal").is_none(),
        "past its window the chip is gone"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-progress").is_some(),
        "and the progress chip stays"
    );
}

// --- link-hooks task 6: the palette row by id, and the verdict seat ---

/// The drain has no window and the run needs one, so
/// `run_palette_row` parks and the render's window point applies
/// it (link-hooks task 6): the test calls the same
/// `mount_pending_dialog` point with a real window. The registry
/// row routes through the palette's own landing — the chips band's
/// toggle flips, and a second run flips it back, the two calls one
/// landing.
#[gpui::test]
fn run_palette_row_routes_a_registry_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-registry", 1);
    let run_and_read = |cx: &mut gpui::TestAppContext| -> bool {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                let tab = shell.tabs.active_id().expect("a tab stands");
                shell.run_palette_row(tab, "toggle_panel_rail", &[], cx);
            });
        });
        let window = cx
            .update(|cx| {
                cx.open_window(
                    gpui::WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                            origin: gpui::Point::default(),
                            size: gpui::size(px(1000.), px(800.)),
                        })),
                        ..Default::default()
                    },
                    |window, cx| {
                        shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                        shell.clone()
                    },
                )
                .expect("the window opens")
            })
            .into();
        let mut visual = gpui::VisualTestContext::from_window(window, cx);
        draw_a_frame(&mut visual);
        close_probe(visual);
        cx.update(|cx| shell.read(cx).config.panel_rail_enabled)
    };
    let first = run_and_read(cx);
    let second = run_and_read(cx);
    assert_ne!(
        first, second,
        "the registry row ran through the palette's own landing: the toggle flipped"
    );
    assert!(
        cx.update(|cx| shell.read(cx).pending_row_run.is_none()),
        "the parked run is spent at the window point"
    );
}

/// A settings row opens the drawer at the named page: the
/// application point runs the palette's own `OpenSettings` route,
/// whose defer lands in the same effect cycle.
#[gpui::test]
fn run_palette_row_routes_a_settings_page(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-settings", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let tab = shell.tabs.active_id().expect("a tab stands");
            shell.run_palette_row(tab, "settings:keybindings", &[], cx);
        });
    });
    let window = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                    shell.clone()
                },
            )
            .expect("the window opens")
        })
        .into();
    let mut visual = gpui::VisualTestContext::from_window(window, cx);
    draw_a_frame(&mut visual);
    close_probe(visual);
    let (open, page) = cx.update(|cx| {
        let shell = shell.read(cx);
        (shell.settings.open, shell.settings.page)
    });
    assert!(open, "the render ran the row: the drawer stands");
    assert_eq!(
        page,
        dropterm::core::settings::SettingsPage::Keybindings,
        "at the row's own page"
    );
}

/// A tab row activates the row's tab: `go-to-tab:2` puts the
/// second tab forward.
#[gpui::test]
fn run_palette_row_routes_a_tab_row(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-tab", 2);
    let first = cx.update(|cx| shell.read(cx).tabs.records()[0].id);
    let second = cx.update(|cx| shell.read(cx).tabs.records()[1].id);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.tabs.select(first);
            assert_eq!(
                shell.tabs.active_id(),
                Some(first),
                "the first tab stands active"
            );
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let tab = shell.tabs.active_id().expect("a tab stands");
            shell.run_palette_row(tab, "go-to-tab:2", &[], cx);
        });
    });
    let window = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                    shell.clone()
                },
            )
            .expect("the window opens")
        })
        .into();
    let mut visual = gpui::VisualTestContext::from_window(window, cx);
    draw_a_frame(&mut visual);
    close_probe(visual);
    let active = cx.update(|cx| shell.read(cx).tabs.active_id());
    assert_eq!(
        active,
        Some(second),
        "the tab row ran: the second tab is forward"
    );
    assert_ne!(active, Some(first), "the first tab stepped back");
}

/// The row runs on the tab it was given, not the active one: the
/// tab-menu pick's precedent. `close-others` keyed on the second
/// tab sweeps the active first tab away and leaves the named one
/// standing — the active tab would have survived the other way.
#[gpui::test]
fn run_palette_row_routes_on_the_named_tab_not_the_active_one(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-named-tab", 2);
    let (first, second) = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let first = shell.tabs.records()[0].id;
            let second = shell.tabs.records()[1].id;
            shell.tabs.select(first);
            (first, second)
        })
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            assert_eq!(
                shell.tabs.active_id(),
                Some(first),
                "the first tab stands active"
            );
            shell.run_palette_row(second, "close-others", &[], cx);
        });
    });
    let window = cx
        .update(|cx| {
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::Point::default(),
                        size: gpui::size(px(1000.), px(800.)),
                    })),
                    ..Default::default()
                },
                |window, cx| {
                    shell.update(cx, |shell, cx| shell.mount_pending_dialog(window, cx));
                    shell.clone()
                },
            )
            .expect("the window opens")
        })
        .into();
    let mut visual = gpui::VisualTestContext::from_window(window, cx);
    draw_a_frame(&mut visual);
    close_probe(visual);
    let records = cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(
        records,
        vec![second],
        "close-others ran on the named tab: the active first tab died, the named one stands"
    );
    assert_ne!(first, second, "the sweep's target and the survivor differ");
}

/// No row with that id: the verdict names it, one seat, and
/// nothing is parked — nothing runs.
#[gpui::test]
fn run_palette_row_names_an_unknown_id_in_the_verdict(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "row-unknown", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let tab = shell.tabs.active_id().expect("a tab stands");
            shell.run_palette_row(tab, "no-such-row", &[], cx);
        });
    });
    let (text, until) = cx
        .update(|cx| shell.read(cx).link_verdict.clone())
        .expect("the verdict stands");
    assert_eq!(
        text, "There is no action named no-such-row",
        "the verdict names the row"
    );
    assert!(
        until > Instant::now(),
        "the verdict carries its full window"
    );
    assert!(
        cx.update(|cx| shell.read(cx).pending_row_run.is_none()),
        "nothing is sent: no row, no run"
    );
}

/// The verdict chip is the shell's own (link-hooks task 6): it
/// stands on the chips band behind the refusal chip and before the
/// plugin chips, and one refresh past its window retires it.
#[gpui::test]
fn a_verdict_chip_shows_and_retires_after_the_flash(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_chipped_band(cx, THREE_CHIPS);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.paste_refusal = Some((
                dropterm::core::status::PasteRefusal::OverCap,
                Instant::now() + STATUS_REFUSAL_FLASH,
            ));
            shell.show_link_verdict("There is no action named ghost");
        });
    });
    assert_eq!(
        cx.update(|cx| {
            standing_bands(shell.read(cx), Edge::Top)
                .into_iter()
                .map(|(id, _, _)| id)
                .collect::<Vec<_>>()
        }),
        ["chips"],
        "the verdict alone would stand the band"
    );
    let mut visual = draw_band_probe(&shell, Some(2000.0), cx);
    let refusal = visual
        .debug_bounds("band-chip-shell-refusal")
        .expect("the refusal chip paints");
    let verdict = visual
        .debug_bounds("band-chip-shell-link-verdict")
        .expect("the verdict chip paints");
    let first = visual
        .debug_bounds("band-chip-chips-cwd")
        .expect("the first plugin chip");
    assert!(
        refusal.origin.x + refusal.size.width <= verdict.origin.x
            && verdict.origin.x + verdict.size.width <= first.origin.x,
        "the refusal leads, the verdict follows it, the plugin chips last:
             {refusal:?} {verdict:?} {first:?}"
    );
    // The window passes: one refresh retires the verdict, and the
    // refusal chip stays.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            if let Some((_, until)) = shell.link_verdict.as_mut() {
                *until = Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .expect("a second ago stands");
            }
        });
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_status_band));
    draw_a_frame(&mut visual);
    assert!(
        visual
            .debug_bounds("band-chip-shell-link-verdict")
            .is_none(),
        "past its window the verdict chip is gone"
    );
    assert!(
        visual.debug_bounds("band-chip-shell-refusal").is_some(),
        "and the refusal chip stays"
    );
    close_probe(visual);
}

/// A newer verdict replaces the older: one seat, the newer text,
/// its own full window.
#[gpui::test]
fn a_newer_verdict_replaces_the_older(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "verdict-newer", 1);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.show_link_verdict("first");
            shell.show_link_verdict("second");
        });
    });
    let verdict = cx.update(|cx| shell.read(cx).link_verdict.clone());
    assert_eq!(
        verdict.as_ref().map(|(text, _)| text.as_str()),
        Some("second"),
        "the newer verdict replaced the older: {verdict:?}"
    );
    assert!(
        verdict.is_some_and(|(_, until)| until > Instant::now()),
        "the newer verdict carries its own full window"
    );
}

// --- link-hooks task 7: the drain of the three calls ---

/// The opener's recording double: every address it is handed, in
/// order, and every open a success.
fn recording_opener() -> (OpenUrlOpener, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let for_closure = std::rc::Rc::clone(&seen);
    let opener: OpenUrlOpener = std::rc::Rc::new(move |address: &str| {
        for_closure.borrow_mut().push(address.to_owned());
        Ok(())
    });
    (opener, seen)
}

/// The opener's refusing double: it records the hand too, then
/// refuses — the refusal's own trace, the funnel's absence the
/// test reads beside it.
fn refusing_opener(
    reason: &'static str,
) -> (OpenUrlOpener, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let for_closure = std::rc::Rc::clone(&seen);
    let opener: OpenUrlOpener = std::rc::Rc::new(move |address: &str| {
        for_closure.borrow_mut().push(address.to_owned());
        Err(reason.to_owned())
    });
    (opener, seen)
}

/// One plugin whose commands make the three calls, the fixture
/// every drain test dispatches through.
fn three_calls_fixture(dir: &ScratchDir) {
    let plugin = dir.0.join("plugins").join("calls");
    std::fs::create_dir_all(&plugin).expect("plugin dir");
    std::fs::write(
            plugin.join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.command('land', 'Land', function() d.open_url('https://example.org/land', { hide = true }) end)\n\
             d.command('stay', 'Stay', function() d.open_url('https://example.org/stay') end)\n\
             d.command('away', 'Away', function() d.hide() end)\n\
             d.command('rerun', 'Rerun', function() d.run('close-others') end)",
        )
        .expect("fixture script");
}

/// Dispatch one of the fixture's commands on the tab given and
/// drain until `seen` holds, the lua-host tests' wait rule: no
/// silence heuristic, the deadline bounds the loop. Whether it
/// ever held is the caller's first assert — a timed-out wait is a
/// red, never a vacuous pass.
fn run_and_drain_until(
    shell: &Entity<Shell>,
    name: &str,
    tab: u32,
    cx: &mut gpui::TestAppContext,
    seen: impl Fn(&Shell) -> bool,
) -> bool {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: name.to_owned(),
                    tab,
                });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let done = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                seen(shell)
            })
        });
        if done || Instant::now() >= deadline {
            return done;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The `open_url` request's landing (link-hooks task 7): the
/// opener seam runs with the address, and a landed open with
/// `hide` set rides the images panel's own funnel — the Hide
/// signal the tick decides.
#[gpui::test]
fn an_open_url_event_opens_through_the_opener_and_lands_when_hide_is_set(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-open-land");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let (opener, seen) = recording_opener();
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    run_and_drain_until(&shell, "land", 3, cx, |_shell| !seen.borrow().is_empty());
    assert_eq!(
        seen.borrow().as_slice(),
        ["https://example.org/land"],
        "the opener ran once, with the address verbatim"
    );
    assert!(
        matches!(
            cx.update(|cx| shell.read(cx).pane_signals.try_recv()),
            Ok(view::PaneSignal::Hide)
        ),
        "the landed open hides: the funnel's signal stands"
    );
}

/// Without `hide` the open lands and the terminal stays: the
/// opener ran, no hide signal follows.
#[gpui::test]
fn an_open_url_event_without_hide_opens_and_stays(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-open-stay");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let (opener, seen) = recording_opener();
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    run_and_drain_until(&shell, "stay", 3, cx, |_shell| !seen.borrow().is_empty());
    assert_eq!(
        seen.borrow().as_slice(),
        ["https://example.org/stay"],
        "the opener ran once"
    );
    assert!(
        cx.update(|cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "no hide rides a quiet open"
    );
}

/// A refused open costs the funnel nothing: the opener was asked,
/// refused, and no hide follows — the one `dropterm:` line naming
/// the address and the error is the drain's own println, pinned
/// at the source below.
#[gpui::test]
fn a_refused_open_url_costs_one_line(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-open-refused");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let (opener, seen) = refusing_opener("no handler for this kind");
    cx.update(|cx| shell.update(cx, |shell, _| shell.open_url_opener = opener));
    run_and_drain_until(&shell, "stay", 3, cx, |_shell| !seen.borrow().is_empty());
    assert_eq!(seen.borrow().len(), 1, "the opener was asked once");
    assert!(
        cx.update(|cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "a refused open lands nothing: no hide follows"
    );
    // The refusal's line, pinned at the source: the drain names
    // the address and the error in one `dropterm:` line.
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let arm = production
        .split("HostEvent::OpenUrl { url, hide } =>")
        .nth(1)
        .expect("the drain's open_url arm")
        .split("HostEvent::Hide")
        .next()
        .expect("the arm's body");
    assert!(
        arm.contains("open_url refused '{url}': {err}"),
        "the refusal names the address and the error in one line: {arm}"
    );
}

/// The `hide` request rides the hide funnel the user's own hide
/// takes: one Hide signal on the wire the tick decides.
#[gpui::test]
fn a_hide_event_rides_the_hide_funnel(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-hide");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    let landed = run_and_drain_until(&shell, "away", 3, cx, |shell| {
        shell.pane_signals.try_recv().is_ok()
    });
    assert!(landed, "the hide landed on the wire");
    // The loop consumed the one signal to see it: the wire held
    // exactly the hide, and nothing queues behind it.
    assert!(
        cx.update(|cx| shell.read(cx).pane_signals.try_recv())
            .is_err(),
        "one hide alone"
    );
}

/// The `run` request's landing: the row runs by id on the event's
/// own tab — the ask parks at the drain and lands at the render's
/// window point, `run_palette_row`'s one road.
#[gpui::test]
fn a_run_row_event_runs_the_row_on_its_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("drain-run-row");
    three_calls_fixture(&dir);
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    run_and_drain_until(&shell, "rerun", 7, cx, |shell| {
        shell.pending_row_run.is_some()
    });
    let parked = cx.update(|cx| shell.read(cx).pending_row_run.clone());
    let (tab, command) = parked.expect("the row run parked");
    assert_eq!(tab, TabId(7), "the event's own tab, the dispatch's ctx");
    assert_eq!(
        command.id, "close-others",
        "the row found in the live catalog by id"
    );
}

/// The old status band's selector stands in no source file
/// (panel-bands ruling 2). A real frame needs a live pane, so the
/// painted half of the clause is a walk row.
#[test]
fn no_status_band_selector_stands_in_the_source() {
    fn visit(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("the source dir reads") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                visit(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && std::fs::read_to_string(&path)
                    .expect("a source file reads")
                    .contains("\"status-band\"")
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    visit(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(
        found.is_empty(),
        "the old status band's selector stands in: {found:?}"
    );
}

/// The tab-title round trip, end to end over the real host
/// (panel-bands ruling 33 and ruling 14): out of the box no
/// program renames a tab; the pump's startup mark wakes the host,
/// its load delivers the provider, the provider's arrival asks
/// every tab once, and the answers land on the records. No mode
/// is set anywhere: there is none.
#[gpui::test]
fn the_tab_title_round_trip_lands_script_answers_on_the_records(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tabtitles");
    std::fs::create_dir_all(dir.0.join("plugins").join("titles")).expect("plugin dir");
    // The spec's own success criterion as the fixture: an OSC
    // title shows through the provider, an empty one reads 'shell'.
    std::fs::write(
        dir.0.join("plugins").join("titles").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.tab_title(function(p)\n\
               return (p.title ~= '' and p.title) or 'shell'\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // Two tab records (the paneless floor carries no panes; the
    // records and the drain are the session's own), the second
    // carrying an OSC report landed through the poll's own write
    // path.
    let (first, second) = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let first = shell.tabs.spawn(false);
            let second = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(second, Some("vim main.rs".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            (first, second)
        })
    });
    let title_of = |id: TabId| {
        cx.update(|cx| {
            shell
                .read(cx)
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| (tab.title.clone(), tab.script_title.clone()))
        })
    };
    // No provider is known: nobody is asked, and the tab whose
    // shell reported a title still reads `Terminal N`.
    assert_eq!(
        title_of(second),
        Some(("Terminal 2".to_owned(), None)),
        "out of the box no program renames a tab"
    );
    assert_eq!(title_of(first), Some(("Terminal 1".to_owned(), None)));

    // The pump's startup mark is the host's first work item
    // (panel-bands decision 11): its load delivers the provider
    // sync, whose arrival asks both tabs in one batched dispatch.
    cx.update(|cx| shell.update(cx, Shell::pump));
    let deadline = Instant::now() + Duration::from_secs(5);
    let answered = loop {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        let landed = title_of(first).is_some_and(|(_, answer)| answer.is_some())
            && title_of(second).is_some_and(|(_, answer)| answer.is_some());
        if landed || Instant::now() >= deadline {
            break landed;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(answered, "the arrival asks both tabs and the answers land");
    assert_eq!(
        title_of(first),
        Some(("shell".to_owned(), Some("shell".to_owned()))),
        "the reportless tab renders the provider's fallback, its answer latched"
    );
    assert_eq!(
        title_of(second),
        Some(("vim main.rs".to_owned(), Some("vim main.rs".to_owned()))),
        "the OSC title shows through the provider, its answer latched"
    );
    // The rename stays authoritative against the landed answers:
    // a commit after the answers keeps winning (core-pinned in
    // the unit suite; here the live write path agrees).
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(first, "work"));
        });
    });
    assert_eq!(
        title_of(first).map(|(title, _)| title),
        Some("work".to_owned()),
        "a manual rename after an answer still wins"
    );
}

/// The title ask rows carry each tab's folder and profile name
/// (panel-bands decision 14): a provider reads both in its ctx,
/// and a tab with neither reads nil for both.
#[gpui::test]
fn the_title_ask_rows_carry_each_tab_s_folder_and_profile_name(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("titlerows");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("rows").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.tab_title(function(p)\n\
               return (p.profile or 'none') .. '@' .. (p.cwd or 'none')\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let (plain, profiled) = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let plain = shell.tabs.spawn(false);
            let profiled = shell.tabs.spawn(false);
            assert!(shell.tabs.sync_title(
                profiled,
                None,
                Some(std::path::PathBuf::from("/tmp/rows"))
            ));
            shell
                .tabs
                .note_spawn_facts(profiled, Some("work".to_owned()), false);
            Shell::sync_tab_titles(shell, cx);
            (plain, profiled)
        })
    });
    let title_of = |id: TabId| {
        cx.update(|cx| {
            shell
                .read(cx)
                .tabs
                .records()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| (tab.title.clone(), tab.script_title.clone()))
        })
    };
    cx.update(|cx| shell.update(cx, Shell::pump));
    let deadline = Instant::now() + Duration::from_secs(5);
    let answered = loop {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        let landed = title_of(plain).is_some_and(|(_, answer)| answer.is_some())
            && title_of(profiled).is_some_and(|(_, answer)| answer.is_some());
        if landed || Instant::now() >= deadline {
            break landed;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        answered,
        "the provider's arrival asks both tabs and the answers land"
    );
    assert_eq!(
        title_of(plain),
        Some(("none@none".to_owned(), Some("none@none".to_owned()))),
        "a plain tab carries neither, and the provider reads nil for both"
    );
    assert_eq!(
        title_of(profiled),
        Some((
            "work@/tmp/rows".to_owned(),
            Some("work@/tmp/rows".to_owned())
        )),
        "the folder and the profile name ride the tab's row"
    );
}

/// One tab's state as the records hold it: the display title and
/// the decoration.
fn tab_state(
    cx: &gpui::TestAppContext,
    shell: &Entity<Shell>,
    id: TabId,
) -> Option<(String, Option<dropterm::core::tabs::TabDecoration>)> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| (tab.title.clone(), tab.decoration.clone()))
    })
}

/// Drain the host and re-ask until `until` holds or its deadline
/// passes, the pump's startup mark waking the host first.
fn settle_tab_asks(
    cx: &gpui::TestAppContext,
    shell: &Entity<Shell>,
    until: impl Fn() -> bool,
    what: &str,
) {
    cx.update(|cx| shell.update(cx, Shell::pump));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !until() && Instant::now() < deadline {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(until(), "{what}");
}

/// A Shell over one strip decoration source on a real host
/// (panel-bands decision 13), with no title provider standing.
/// The fixture answers a `remote` decoration for a tab whose
/// report starts `ssh `, and a malformed `text` entry for one that
/// starts `bad`. Every load writes one line to the `loads` channel
/// and every ask one to the `asks`, naming the size of the list it
/// received. Three tabs stand when it returns, in order: the
/// plain one (no report), `ssh web-prod`, and `ssh once`, the two
/// named ones decorated by the source's first answer.
fn shell_over_a_tab_chips_source(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, ScratchDir, [TabId; 3]) {
    let dir = ScratchDir::new("tabchips");
    std::fs::create_dir_all(dir.0.join("plugins").join("chips")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("chips").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.output('loads'):line('loaded')\n\
             d.tab_chips(function(tabs)\n\
               d.output('asks'):line('chips ' .. #tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { badge = 'remote', class = 'ssh', tip = 'A remote shell' }\n\
                 elseif tab.title:match('^bad') then\n\
                   out[tab.id] = { text = 'HACKED' }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let tabs = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let plain = shell.tabs.spawn(false);
            let remote = shell.tabs.spawn(false);
            let flips = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(remote, Some("ssh web-prod".to_owned()), None)
            );
            assert!(
                shell
                    .tabs
                    .sync_title(flips, Some("ssh once".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            [plain, remote, flips]
        })
    });
    assert_eq!(
        tab_state(cx, &shell, tabs[1]),
        Some(("Terminal 2".to_owned(), None)),
        "no source is known yet: nothing is decorated"
    );
    let flips = tabs[2];
    settle_tab_asks(
        cx,
        &shell,
        || tab_state(cx, &shell, flips).is_some_and(|(_, decoration)| decoration.is_some()),
        "the source's arrival asks every tab and its answers land",
    );
    (shell, dir, tabs)
}

/// The strip's decoration round trip (panel-bands decision 13):
/// the pump's startup mark wakes the host, its load delivers the
/// source, the arrival asks every tab, and the answer lands on the
/// tabs it names alone. No title provider stands: the two seats
/// gate apart. The label is the record's title whatever the source
/// returned.
#[gpui::test]
fn the_tab_chips_round_trip_decorates_the_named_tab_and_never_a_label(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let decoration = dropterm::core::tabs::TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    };
    assert_eq!(
        tab_state(cx, &shell, remote),
        Some(("Terminal 2".to_owned(), Some(decoration.clone()))),
        "the named tab wears its decoration, and its label is the record's title"
    );
    assert_eq!(
        tab_state(cx, &shell, flips),
        Some(("Terminal 3".to_owned(), Some(decoration.clone()))),
        "a second named tab wears the same"
    );
    assert_eq!(
        tab_state(cx, &shell, plain),
        Some(("Terminal 1".to_owned(), None)),
        "a tab the answer leaves out has none"
    );
}

/// A later answer rewrites what it covers (panel-bands decision 13;
/// tab-chips-compose): a moved report re-asks, a tab the new answer
/// leaves out loses its decoration, and a refused entry clears its
/// tab too — the source sets nothing on it, and no other source
/// stands — while no label moves whatever the source returned.
#[gpui::test]
fn a_later_tab_chips_answer_clears_a_left_out_tab_and_a_refused_entry(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let decoration = dropterm::core::tabs::TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    };
    assert_eq!(
        tab_state(cx, &shell, flips),
        Some(("Terminal 3".to_owned(), Some(decoration.clone()))),
        "the tab wears its decoration before its entry turns refused"
    );
    // The reports move: one tab stops matching, so the answer
    // leaves it out; the other's entry turns malformed, which is
    // refused.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            assert!(
                shell
                    .tabs
                    .sync_title(remote, Some("vim main.rs".to_owned()), None)
            );
            assert!(
                shell
                    .tabs
                    .sync_title(flips, Some("bad news".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_state(cx, &shell, remote).is_some_and(|(_, decoration)| decoration.is_none()),
        "a moved report re-asks, and the new answer lands",
    );
    assert_eq!(
        tab_state(cx, &shell, remote),
        Some(("Terminal 2".to_owned(), None)),
        "a tab the new answer leaves out loses its decoration"
    );
    assert_eq!(
        tab_state(cx, &shell, flips),
        Some(("Terminal 3".to_owned(), None)),
        "a refused entry clears its tab: the source set nothing on it"
    );
    for (id, title) in [
        (plain, "Terminal 1"),
        (remote, "Terminal 2"),
        (flips, "Terminal 3"),
    ] {
        assert_eq!(
            tab_state(cx, &shell, id).map(|(title, _)| title),
            Some(title.to_owned()),
            "the label is the record's title whatever the source returned"
        );
    }
}

// --- the sources list's arrival rules (tab-chips-compose; SC 8) ---

/// A second `dropterm.tab_chips` source beside the fixture's, the
/// plugin `extra`: it sets one key, the badge, on every tab, and
/// keeps the fixture's counters. Later in registration order, its
/// badge stands over the fixture's on a tab both decorate.
const EXTRA_SOURCE: &str = "local d = require('dropterm')\n\
     d.output('loads'):line('loaded')\n\
     d.tab_chips(function(tabs)\n\
       d.output('asks'):line('extra ' .. #tabs)\n\
       local out = {}\n\
       for _, tab in ipairs(tabs) do\n\
         out[tab.id] = { badge = 'extra' }\n\
       end\n\
       return out\n\
     end)";

/// A script that registers nothing and says it loaded: the shape a
/// plugin takes once it left the seat.
const NO_SOURCE: &str = "local d = require('dropterm')\nd.output('loads'):line('no source')";

/// Write one plugin's script under a plugins dir, its directory
/// made where it is new.
fn write_plugin(plugins: &std::path::Path, plugin: &str, script: &str) {
    let dir = plugins.join(plugin);
    std::fs::create_dir_all(&dir).expect("plugin dir");
    std::fs::write(dir.join("plugin.lua"), script).expect("fixture script");
}

/// Ask the host for a reload: the generation is rebuilt from disk.
fn reload_plugins(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
        });
    });
}

/// One plugin channel's lines as the store holds them, none when no
/// such channel stands.
fn channel_lines(shell: &Shell, plugin: &str, name: &str) -> Vec<String> {
    output_lines(shell, plugin, name).unwrap_or_default()
}

/// The chips fixture's decoration: what its source sets on a `ssh `
/// tab.
fn remote_decoration() -> dropterm::core::tabs::TabDecoration {
    dropterm::core::tabs::TabDecoration {
        badge: Some("remote".to_owned()),
        class: Some("ssh".to_owned()),
        tip: Some("A remote shell".to_owned()),
    }
}

/// A few drain-and-sync cycles past a settle: an ask the report
/// armed is answered and its `asks` line lands, and a stray ask
/// would land too.
fn let_asks_land(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
    for _ in 0..10 {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A reload that registers the same source again is no arrival
/// (tab-chips-compose): the report names the same list, nobody is
/// asked, and the standing decorations stay.
#[gpui::test]
fn a_reload_into_the_same_tab_chips_sources_is_no_arrival(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let asks = |shell: &Shell| channel_lines(shell, "chips", "asks");
    let loads = |shell: &Shell| channel_lines(shell, "chips", "loads").len();
    assert_eq!(
        cx.update(|cx| asks(shell.read(cx))),
        ["chips 3"],
        "the arrival asked the whole list once"
    );
    // The same script again: the generation is rebuilt and the
    // source registered afresh, under the same name.
    reload_plugins(cx, &shell);
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| loads(shell.read(cx)) >= 2),
        "the reload loads the script again",
    );
    let_asks_land(cx, &shell);
    assert_eq!(
        cx.update(|cx| asks(shell.read(cx))),
        ["chips 3"],
        "an identical list asks nobody: the arrival is spent"
    );
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(remote_decoration()))),
            "the standing decoration stays across the reload"
        );
    }
}

/// A source that joins arms one whole-list re-ask (tab-chips-compose):
/// the report names a different list, every source is asked once
/// over every tab, and the answers merge. The joiner is later in
/// registration order, so its badge stands over the fixture's on a
/// tab both decorate, and a tab only it decorates wears its key.
#[gpui::test]
fn a_joined_tab_chips_source_arms_one_whole_list_re_ask(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    write_plugin(&dir.0.join("plugins"), "extra", EXTRA_SOURCE);
    reload_plugins(cx, &shell);
    let extra_loads = |shell: &Shell| channel_lines(shell, "extra", "loads").len();
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| extra_loads(shell.read(cx)) >= 1),
        "the reload loads the joined source",
    );
    let_asks_land(cx, &shell);
    cx.update(|cx| {
        let store = shell.read(cx);
        assert_eq!(
            channel_lines(store, "chips", "asks"),
            ["chips 3", "chips 3"],
            "the standing source is asked once more, over the whole list"
        );
        assert_eq!(
            channel_lines(store, "extra", "asks"),
            ["extra 3"],
            "and the joined source once, over the whole list: no second round follows"
        );
    });
    let merged = dropterm::core::tabs::TabDecoration {
        badge: Some("extra".to_owned()),
        ..remote_decoration()
    };
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(merged.clone()))),
            "a tab both decorate wears the merged answer, the joiner's badge standing"
        );
    }
    assert_eq!(
        tab_state(cx, &shell, plain),
        Some((
            "Terminal 1".to_owned(),
            Some(dropterm::core::tabs::TabDecoration {
                badge: Some("extra".to_owned()),
                class: None,
                tip: None,
            }),
        )),
        "a tab only the joiner decorates wears its key alone"
    );
}

/// A source that left withdraws its keys (tab-chips-compose): the
/// report names a different list again, the whole list is asked once
/// more, and the round's reply replaces every tab's decoration. On a
/// tab both decorated the fixture's keys stand alone again, and a
/// tab only the departed source decorated clears.
#[gpui::test]
fn a_departed_tab_chips_source_withdraws_its_keys(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, dir, [plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    let plugins = dir.0.join("plugins");
    write_plugin(&plugins, "extra", EXTRA_SOURCE);
    reload_plugins(cx, &shell);
    let extra_loads = |shell: &Shell| channel_lines(shell, "extra", "loads").len();
    settle_tab_asks(
        cx,
        &shell,
        || {
            cx.update(|cx| extra_loads(shell.read(cx)) >= 1)
                && tab_state(cx, &shell, plain).is_some_and(|(_, decoration)| decoration.is_some())
        },
        "the joined source is asked, and its badge lands on the plain tab",
    );
    // The edit drops its registration whole.
    write_plugin(&plugins, "extra", NO_SOURCE);
    reload_plugins(cx, &shell);
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| extra_loads(shell.read(cx)) >= 2),
        "the reload loads the edited script",
    );
    settle_tab_asks(
        cx,
        &shell,
        || tab_state(cx, &shell, plain).is_some_and(|(_, decoration)| decoration.is_none()),
        "the round's reply clears the departed source's key",
    );
    let_asks_land(cx, &shell);
    cx.update(|cx| {
        let store = shell.read(cx);
        assert_eq!(
            channel_lines(store, "chips", "asks"),
            ["chips 3", "chips 3", "chips 3"],
            "each changed list asked the standing source once more, over the whole list"
        );
        assert_eq!(
            channel_lines(store, "extra", "asks"),
            ["extra 3"],
            "and the departed source never again"
        );
    });
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(remote_decoration()))),
            "a tab both decorated wears the fixture's keys alone again"
        );
    }
    assert_eq!(
        tab_state(cx, &shell, plain),
        Some(("Terminal 1".to_owned(), None)),
        "a tab only the departed source decorated clears"
    );
}

/// A list that shrinks to empty clears nothing (tab-chips-compose),
/// the rule that held for one source leaving: the report closes the
/// asking gate, and the standing decorations stay painted.
#[gpui::test]
fn a_tab_chips_list_shrinking_to_empty_clears_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, dir, [_plain, remote, flips]) = shell_over_a_tab_chips_source(cx);
    write_plugin(&dir.0.join("plugins"), "chips", NO_SOURCE);
    reload_plugins(cx, &shell);
    let loads = |shell: &Shell| channel_lines(shell, "chips", "loads").len();
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| loads(shell.read(cx)) >= 2),
        "the reload loads the edited script",
    );
    let_asks_land(cx, &shell);
    assert_eq!(
        cx.update(|cx| channel_lines(shell.read(cx), "chips", "asks")),
        ["chips 3"],
        "a closed gate asks nobody"
    );
    for (id, label) in [(remote, "Terminal 2"), (flips, "Terminal 3")] {
        assert_eq!(
            tab_state(cx, &shell, id),
            Some((label.to_owned(), Some(remote_decoration()))),
            "the decoration stays painted after its source left"
        );
    }
}

// --- the tab rows round trip (tab-rows spec; R2, R3, R7, R11) ---

use dropterm::core::slots::{PanelChip, PanelItem, PanelRow, Span};

/// One tab's content as the record holds it (tab-rows spec): what
/// the tab rows source answered, `None` for the app's own tab.
fn tab_content(
    cx: &gpui::TestAppContext,
    shell: &Entity<Shell>,
    id: TabId,
) -> Option<dropterm::core::tabs::TabContent> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.content.clone())
    })
}

/// The fixture's filled content: a chip, then the tab's name.
fn filled_content(name: &str) -> dropterm::core::tabs::TabContent {
    dropterm::core::tabs::TabContent {
        class: None,
        wrap: false,
        rows: Some(vec![
            PanelItem::Chip(PanelChip {
                chip: "host".to_owned(),
                text: Some("⇄".to_owned()),
                spans: None,
                badge: None,
                tip: None,
                class: None,
                copy: None,
                action: None,
            }),
            PanelItem::Row(PanelRow {
                spans: vec![Span {
                    text: name.to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                }],
                id: None,
                class: None,
                style: Vec::new(),
            }),
        ]),
    }
}

/// How many asks each seat of the tab rows fixture has had, as its
/// handler wrote them to the `asks` channel, each line naming the
/// seat and the size of the list it received.
fn tab_rows_asks(shell: &Shell, seat: &str) -> usize {
    output_lines(shell, "rows", "asks")
        .unwrap_or_default()
        .iter()
        .filter(|line| line.starts_with(seat))
        .count()
}

/// A Shell over one tab rows source on a real host (tab-rows
/// spec). The source fills a tab whose report starts `ssh ` (a
/// chip and its name), asks `wrap` for a tab whose name is long,
/// and leaves every other tab the app's own. It also takes the
/// badge seat, and each seat's handler writes one line to the
/// `asks` channel per ask; every load writes one to `loads`. Three
/// tabs stand when it returns, in order: the plain one (no
/// report), `ssh web-prod`, and one named by hand with more than
/// twenty-four letters.
fn shell_over_a_tab_rows_source(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, ScratchDir, [TabId; 3]) {
    let dir = ScratchDir::new("tabrows");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
            dir.0.join("plugins").join("rows").join("plugin.lua"),
            "local d = require('dropterm')\n\
             d.output('loads'):line('loaded')\n\
             d.tab_rows(function(tabs)\n\
               d.output('asks'):line('rows ' .. #tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { rows = { { chip = 'host', text = '⇄' }, { text = tab.name } } }\n\
                 elseif #tab.name > 24 then\n\
                   out[tab.id] = { wrap = true }\n\
                 end\n\
               end\n\
               return out\n\
             end)\n\
             d.tab_chips(function(tabs)\n\
               d.output('asks'):line('chips ' .. #tabs)\n\
               return {}\n\
             end)",
        )
        .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let tabs = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let plain = shell.tabs.spawn(false);
            let remote = shell.tabs.spawn(false);
            let lengthy = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(remote, Some("ssh web-prod".to_owned()), None)
            );
            assert!(
                shell
                    .tabs
                    .commit_rename(lengthy, "a name with more than twenty-four letters in it")
            );
            Shell::sync_tab_titles(shell, cx);
            [plain, remote, lengthy]
        })
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, tabs[1]).is_some(),
        "the source's arrival asks every tab and its answers land",
    );
    (shell, dir, tabs)
}

/// The tab rows round trip (tab-rows spec): the pump's startup
/// mark wakes the host, its load delivers the source, the arrival
/// asks every tab, and the answer lands on the tabs it names
/// alone: the `ssh` tab is filled with its chip and its name, the
/// long-named tab takes its wrap choice, and the plain tab is the
/// app's own.
#[gpui::test]
fn the_tab_rows_round_trip_fills_the_named_tab_and_leaves_the_other(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [plain, remote, lengthy]) = shell_over_a_tab_rows_source(cx);
    assert_eq!(
        tab_content(cx, &shell, remote),
        Some(filled_content("Terminal 2")),
        "the named tab's record holds its content, the name it was asked with"
    );
    assert_eq!(
        tab_content(cx, &shell, lengthy),
        Some(dropterm::core::tabs::TabContent {
            class: None,
            wrap: true,
            rows: None,
        }),
        "the long-named tab takes its wrap choice and replaces nothing"
    );
    assert_eq!(
        tab_content(cx, &shell, plain),
        None,
        "a tab the answer leaves out holds none"
    );
}

/// A reload that registers the seat again is no arrival (R11):
/// nothing is cleared and nothing is asked. A reload that ends with
/// no source returns every tab to the app's own.
#[gpui::test]
fn a_reload_into_no_tab_rows_source_returns_every_tab_to_the_app_s_own(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, dir, [_plain, remote, lengthy]) = shell_over_a_tab_rows_source(cx);
    let script = dir.0.join("plugins").join("rows").join("plugin.lua");
    let loads = |shell: &Shell| output_lines(shell, "rows", "loads").map(|lines| lines.len());
    // The same script again: the generation is rebuilt and the
    // seat registered afresh, and the standing content stays.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| loads(shell.read(cx)).is_some_and(|count| count >= 2)),
        "the reload loads the script again",
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            (tab_rows_asks(shell, "rows"), tab_rows_asks(shell, "chips")),
            (1, 1),
            "a re-registered seat is no arrival: nobody is asked again"
        );
    });
    assert_eq!(
        tab_content(cx, &shell, remote),
        Some(filled_content("Terminal 2")),
        "the standing content stays across the reload"
    );
    assert!(
        tab_content(cx, &shell, lengthy).is_some(),
        "and so does the wrap choice"
    );
    // The edit drops the registration whole: a reload into a
    // script with no source clears every tab.
    std::fs::write(
        script,
        "local d = require('dropterm')\nd.output('loads'):line('no source')",
    )
    .expect("the sourceless script writes");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, remote).is_none() && tab_content(cx, &shell, lengthy).is_none(),
        "a reload into no tab rows source returns every tab to the app's own",
    );
}

/// A rename re-asks the tab rows source alone (R7): the tab's name
/// is ask material for that seat, and the badge seat, which never
/// sees the name, is not asked again.
#[gpui::test]
fn a_rename_re_asks_the_tab_rows_source_alone(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            (tab_rows_asks(shell, "rows"), tab_rows_asks(shell, "chips")),
            (1, 1),
            "each seat is asked once on its arrival"
        );
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(remote, "work"));
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, remote) == Some(filled_content("work")),
        "the rename re-asks the source, and the new name lands in its answer",
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            (tab_rows_asks(shell, "rows"), tab_rows_asks(shell, "chips")),
            (2, 1),
            "one more tab rows ask, and no new badge ask"
        );
    });
}

/// Every ask carries the whole tab list (tab-rows spec, R7), as the
/// badge seat's does: the source answers over every tab each time,
/// so a plugin that looks across tabs still sees them all after a
/// rename.
#[gpui::test]
fn a_rename_re_asks_the_tab_rows_source_over_the_whole_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.commit_rename(remote, "work"));
        });
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, remote) == Some(filled_content("work")),
        "the rename re-asks the source, and the new name lands in its answer",
    );
    cx.update(|cx| {
        let lines = output_lines(shell.read(cx), "rows", "asks").expect("the asks stand");
        let rows_asks: Vec<&str> = lines
            .iter()
            .map(String::as_str)
            .filter(|line| line.starts_with("rows "))
            .collect();
        assert_eq!(
            rows_asks,
            ["rows 3", "rows 3"],
            "every ask carries the whole tab list: {lines:?}"
        );
    });
}

/// A filled tab paints through the shell (tab-rows spec): the
/// record's content lays inside its row, its chip through the
/// band's own chip painter, and the row lays no label.
#[gpui::test]
fn a_filled_tab_paints_through_the_shell(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, _remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    let mut visual = draw_band_probe(&shell, None, cx);
    let chip = visual
        .debug_bounds("tab-chip-1-host")
        .expect("the filled tab lays its chip");
    let row = visual.debug_bounds("tab-row-1").expect("the row lays");
    assert!(
        row.origin.x <= chip.origin.x
            && chip.origin.x + chip.size.width <= row.origin.x + row.size.width,
        "the chip lays inside its row: {chip:?} in {row:?}"
    );
    assert!(
        visual.debug_bounds("tab-text-1-0").is_some(),
        "and its text row lays"
    );
    assert!(
        visual.debug_bounds("tab-label-1").is_none(),
        "and the row lays no label"
    );
    assert!(
        visual.debug_bounds("tab-label-0").is_some(),
        "while a tab the source left out keeps its own"
    );
}

/// The close glyph still closes a replaced tab (TR5): the row's
/// frame is the app's, whatever the tab shows inside it.
#[gpui::test]
fn the_close_glyph_still_closes_a_replaced_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_plain, _remote, _lengthy]) = shell_over_a_tab_rows_source(cx);
    let mut visual = draw_band_probe(&shell, None, cx);
    assert!(
        visual.debug_bounds("tab-chip-1-host").is_some(),
        "the tab is replaced: its chip lays"
    );
    click_selector(&mut visual, "tab-close-1");
    cx.update(|cx| {
        assert_eq!(shell.read(cx).tabs.records().len(), 2, "one tab fewer");
    });
}

/// A tab asked to wrap lays the lines the row has room for (TR12,
/// R12): one line in the default strip, and two once the strip is
/// dragged tall enough, the app's own title and a filled tab's text
/// row alike. Each height is read against a short label's line,
/// never a pixel count.
#[gpui::test]
fn a_wrapped_title_lays_the_lines_the_row_has_room_for(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tabrows-wrap");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("rows").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.tab_rows(function(tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { wrap = true, rows = { { text = tab.name } } }\n\
                 elseif #tab.name > 24 then\n\
                   out[tab.id] = { wrap = true }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let [wrapping, filled] = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let wrapping = shell.tabs.spawn(false);
            let filled = shell.tabs.spawn(false);
            let _plain = shell.tabs.spawn(false);
            let long = "a name with more than twenty-four letters in it";
            assert!(shell.tabs.commit_rename(wrapping, long));
            assert!(shell.tabs.commit_rename(filled, long));
            assert!(
                shell
                    .tabs
                    .sync_title(filled, Some("ssh box".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            [wrapping, filled]
        })
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, wrapping).is_some() && tab_content(cx, &shell, filled).is_some(),
        "the source's wrap choice lands on both tabs",
    );
    for (band, lines) in [(48., 1.), (70., 2.)] {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| shell.band_resized(SHELL_BAND_ID, band, cx));
        });
        let mut visual = draw_band_probe(&shell, None, cx);
        let short = visual
            .debug_bounds("tab-label-2")
            .expect("the short tab's label lays")
            .size
            .height;
        let title = visual
            .debug_bounds("tab-label-0")
            .expect("the wrapping tab's label lays")
            .size
            .height;
        let text = visual
            .debug_bounds("tab-text-1-0")
            .expect("the filled tab's text row lays")
            .size
            .height;
        assert_eq!(
            (title, text),
            (short * lines, short * lines),
            "a {band}px strip gives a wrapping tab {lines} line(s), its own title or its text row alike: {title:?} and {text:?} against one of {short:?}"
        );
    }
}

// --- a tab chip's click (tab-rows spec; R5, R6, TR15) ---

/// A Shell over one tab rows source whose filled tab wears three
/// buttons (tab-rows spec): `run`, which reports its press to the
/// plugin; `copy`; and `jump`, the one host word. The filled tab is
/// the first tab (`ssh act`); the second is the plain, active one.
/// The plugin echoes every `slot-event` it sees into `saw`.
fn shell_over_tab_chip_actions(
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, ScratchDir, [TabId; 2]) {
    let dir = ScratchDir::new("tabrows-chips");
    std::fs::create_dir_all(dir.0.join("plugins").join("rows")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("rows").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('slot-event', function(p)\n\
               d.output('saw'):line(p.surface .. ' ' .. p.element_id .. ' ' .. tostring(p.slot))\n\
             end)\n\
             d.tab_rows(function(tabs)\n\
               local out = {}\n\
               for _, tab in ipairs(tabs) do\n\
                 if tab.title:match('^ssh ') then\n\
                   out[tab.id] = { rows = {\n\
                     { chip = 'run', text = '▶' },\n\
                     { chip = 'copy', text = '⧉', copy = 'copied from a tab' },\n\
                     { chip = 'jump', text = '↓', action = 'scroll_to_bottom' },\n\
                   } }\n\
                 end\n\
               end\n\
               return out\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let tabs = cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let filled = shell.tabs.spawn(false);
            let plain = shell.tabs.spawn(false);
            assert!(
                shell
                    .tabs
                    .sync_title(filled, Some("ssh act".to_owned()), None)
            );
            Shell::sync_tab_titles(shell, cx);
            [filled, plain]
        })
    });
    settle_tab_asks(
        cx,
        &shell,
        || tab_content(cx, &shell, tabs[0]).is_some(),
        "the source's answer lands on the filled tab",
    );
    (shell, dir, tabs)
}

/// A press on a tab chip selects no tab and reaches the plugin
/// (tab-rows spec, R5, R6): the chip stops the row's own press, and
/// the click lands as `chip:press` naming the tab.
#[gpui::test]
fn a_press_on_a_tab_chip_selects_no_tab_and_reaches_the_plugin(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, [_filled, plain]) = shell_over_tab_chip_actions(cx);
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).tabs.active_id(),
            Some(plain),
            "the plain tab is the active one"
        );
    });
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "tab-chip-0-run");
    cx.update(|cx| {
        assert_eq!(
            shell.read(cx).tabs.active_id(),
            Some(plain),
            "the press selects no tab"
        );
    });
    settle_tab_asks(
        cx,
        &shell,
        || cx.update(|cx| output_lines(shell.read(cx), "rows", "saw").is_some()),
        "the plugin's handler saw the press",
    );
    cx.update(|cx| {
        assert_eq!(
            output_lines(shell.read(cx), "rows", "saw"),
            Some(vec!["tab run 0".to_owned()]),
            "the event names the tab surface and the tab's id"
        );
    });
}

/// A `copy` chip in a tab copies its value and flashes (tab-rows
/// spec, R6): the clipboard holds the value, the flash names the
/// tab's chip, and nothing reached Lua.
#[gpui::test]
fn a_copy_chip_in_a_tab_copies_and_flashes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir, tabs) = shell_over_tab_chip_actions(cx);
    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "tab-chip-0-copy");
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|copied| copied.text()),
        Some("copied from a tab".to_owned()),
        "the chip wrote its value"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell
                .chip_copied
                .as_ref()
                .map(|(key, _)| (key.seat.clone(), key.chip.clone())),
            Some((ChipSeat::Tab(tabs[0].0), "copy".to_owned())),
            "the tab's chip flashes"
        );
        assert_eq!(
            output_lines(shell, "rows", "saw"),
            None,
            "nothing reached Lua"
        );
    });
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("tab-chip-0-copy").is_some(),
        "the flashing chip still lays"
    );
}

/// A tab chip's `action` scrolls its own tab to the bottom, active
/// or not, and keeps a background tab's missed-activity mark
/// (tab-rows spec, R6; TR15): the jump is not a look at the tab.
#[gpui::test]
fn a_tab_chip_s_action_scrolls_its_own_tab_to_bottom_and_keeps_its_mark(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _dir, tabs @ [_filled, _plain]) = shell_over_tab_chip_actions(cx);
    // Two live panes, one per tab. The panes are real I/O, a PTY
    // and the engine's threads, so the boot owes gpui's
    // `allow_parking`.
    cx.update(|cx| cx.background_executor().allow_parking());
    let config = cx.update(|cx| shell.read(cx).config.clone());
    let engines: Vec<Arc<Mutex<dropterm::core::terminal::Terminal>>> = tabs
        .iter()
        .map(|tab| {
            let (engine, pane) = cx.update(|cx| {
                let request = view::PaneRequest::for_command(
                    &dropterm::core::spawn::SpawnCommand::Shell("/bin/sh".to_string()),
                    None,
                    &config,
                    &[],
                );
                view::boot_pane(cx, &config, request, None, *tab, None).expect("the pane boots")
            });
            cx.update(|cx| {
                shell.update(cx, |shell, _| {
                    shell.panes.insert(*tab, pane);
                });
            });
            engine
        })
        .collect();
    let engine = |tab: usize| engines[tab].clone();
    // Both shells print more lines than a pane shows, then both
    // viewports scroll to the top of what they printed.
    for pane in &engines {
        pane.lock()
            .expect("engine lock")
            .input_no_scroll(b"printf 'line %s\\n' $(seq 1 120)\n".to_vec());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while engines
        .iter()
        .any(|pane| pane.lock().expect("engine lock").scrollbar().is_none())
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    for pane in &engines {
        assert!(
            pane.lock().expect("engine lock").scrollbar().is_some(),
            "the shell printed its lines"
        );
        pane.lock()
            .expect("engine lock")
            .scroll(dropterm::core::terminal::TerminalScroll::Top);
    }
    let scrolled: Vec<u16> = engines
        .iter()
        .map(|pane| pane.lock().expect("engine lock").scrolled_back_lines())
        .collect();
    assert!(
        scrolled.iter().all(|lines| *lines > 0),
        "both viewports stand scrolled back: {scrolled:?}"
    );
    engine(0)
        .lock()
        .expect("engine lock")
        .note_missed_activity();

    let mut visual = draw_band_probe(&shell, None, cx);
    click_selector(&mut visual, "tab-chip-0-jump");

    assert_eq!(
        engine(0).lock().expect("engine lock").scrolled_back_lines(),
        0,
        "the chip's own tab, not the active one, is at the bottom"
    );
    assert_eq!(
        engine(1).lock().expect("engine lock").scrolled_back_lines(),
        scrolled[1],
        "the active tab's viewport is where it was"
    );
    assert!(
        engine(0).lock().expect("engine lock").missed_activity(),
        "and the background tab keeps its mark"
    );
}

// --- the tab verbs through the shell (panel-bands decision 16) ---

/// A Shell over one plugin whose `go` handler runs `body`, with
/// the pump's startup mark sent: the host's load delivers the
/// handler.
fn shell_over_a_tab_verbs_plugin(
    cx: &mut gpui::TestAppContext,
    tag: &str,
    body: &str,
) -> (Entity<Shell>, ScratchDir) {
    let dir = ScratchDir::new(tag);
    std::fs::create_dir_all(dir.0.join("plugins").join("tabs")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("tabs").join("plugin.lua"),
        format!("local d = require('dropterm')\nd.on('go', function() {body} end)"),
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| shell.update(cx, Shell::pump));
    (shell, dir)
}

/// Three tabs on the shell, then the mirror's push: the tick's own
/// order, by hand.
fn three_tabs_and_the_mirror(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> [TabId; 3] {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let tabs = [
                shell.tabs.spawn(false),
                shell.tabs.spawn(false),
                shell.tabs.spawn(false),
            ];
            Shell::push_tabs_mirror(shell);
            tabs
        })
    })
}

/// The plugin's `go` event over the real host.
fn run_go(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "go".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
}

/// The ids of the shell's tabs, in strip order.
fn tab_ids(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<TabId> {
    cx.update(|cx| {
        shell
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.id)
            .collect()
    })
}

/// The tab verbs leave the list as the strip's own callbacks do
/// (panel-bands decision 16): select, rename, move, and pin over
/// a real host land the same records as `select_tab`, the rename
/// commit, `tab_moved`, and the pin toggle called by hand.
#[gpui::test]
fn the_tab_verbs_leave_the_list_as_the_strip_s_callbacks_do(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (verbs, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-verbs",
        "d.tabs.select(1); d.tabs.rename(0, 'work'); d.tabs.move(1, 1); d.tabs.pin(2)",
    );
    three_tabs_and_the_mirror(&verbs, cx);
    run_go(&verbs, cx);
    assert!(
        drain_until(cx, &verbs, |shell| {
            shell.tabs.records().iter().any(|tab| tab.pinned)
        }),
        "the verbs land, the pin among them"
    );
    let by_verb = cx.update(|cx| verbs.read(cx).tabs.records().to_vec());

    let (plain, _plain_dir) = shell_over_a_tab_verbs_plugin(cx, "tab-callbacks", "unused");
    cx.update(|cx| {
        plain.update(cx, |shell, cx| {
            for _ in 0..3 {
                shell.tabs.spawn(false);
            }
            shell.select_tab(TabId(1), cx);
            assert!(shell.tabs.commit_rename(TabId(0), "work"));
            shell.tab_moved(TabId(1), 0, cx);
            assert!(shell.tabs.toggle_pin(TabId(2)));
        });
    });
    let by_hand = cx.update(|cx| plain.read(cx).tabs.records().to_vec());
    assert_eq!(
        by_verb, by_hand,
        "the verbs and the callbacks leave one list"
    );
    assert_eq!(
        by_verb.iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![TabId(1), TabId(0), TabId(2)],
        "tab 1 moved to the first row, as the 1-based index 1 says"
    );
    assert_eq!(by_verb[1].title, "work", "the rename is the user rename");
    assert!(by_verb[2].pinned, "the pin toggled");
    assert_eq!(
        cx.update(|cx| verbs.read(cx).tabs.active_id()),
        Some(TabId(1)),
        "the select landed"
    );
}

/// The label verb writes the record on the named tab alone and
/// never moves a title (tab-labels): the shell's arm is
/// `set_label`, and the mirror's push carries the new pair.
#[gpui::test]
fn the_label_verb_writes_the_record_and_never_the_title(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (verbs, _dir) =
        shell_over_a_tab_verbs_plugin(cx, "tab-label-verb", "d.tabs.label(1, 'prod', 'red')");
    let ids = three_tabs_and_the_mirror(&verbs, cx);
    let titles_before = cx.update(|cx| {
        verbs
            .read(cx)
            .tabs
            .records()
            .iter()
            .map(|tab| tab.title.clone())
            .collect::<Vec<_>>()
    });
    run_go(&verbs, cx);
    assert!(
        drain_until(cx, &verbs, |shell| {
            shell.tabs.records()[1].label.is_some()
        }),
        "the label lands"
    );
    let label = dropterm::core::tabs::TabLabel {
        text: "prod".to_owned(),
        color: "red".to_owned(),
    };
    let records = cx.update(|cx| verbs.read(cx).tabs.records().to_vec());
    assert_eq!(records[1].label.as_ref(), Some(&label));
    assert_eq!(records[0].label, None, "the neighbor stays plain");
    assert_eq!(records[2].label, None, "the neighbor stays plain");
    assert_eq!(
        records
            .iter()
            .map(|tab| tab.title.clone())
            .collect::<Vec<_>>(),
        titles_before,
        "the label never moves a title"
    );
    cx.update(|cx| verbs.update(cx, |shell, _| shell.push_tab_labels()));
    assert_eq!(
        cx.update(|cx| verbs.read(cx).tab_labels.clone()),
        vec![(ids[1].0, label)],
        "the mirror carries the new pair"
    );
}

/// A pinned tab's move costs one line and moves nothing, and a
/// verb for a tab that closed since the mirror's last push costs
/// one line and nothing else: the order and the active tab stand.
/// The handler's last verb is the sentinel that the two before it
/// were judged.
#[gpui::test]
fn a_pinned_tab_s_move_and_a_closed_tab_s_verb_move_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-refused",
        "d.tabs.pin(1); d.tabs.move(1, 0); d.tabs.select(2); d.tabs.pin(0)",
    );
    three_tabs_and_the_mirror(&shell, cx);
    // The tab closes with no push behind it: the mirror still
    // holds it.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(shell.tabs.close(TabId(2)).is_some());
        });
    });
    // The active tab as the verbs find it: the select that lands
    // nowhere must leave it standing.
    let active = cx.update(|cx| shell.read(cx).tabs.active_id());
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .tabs
                .records()
                .iter()
                .any(|tab| tab.id == TabId(0) && tab.pinned)
        }),
        "the handler ran through: its last verb landed"
    );
    let state = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell
                .tabs
                .records()
                .iter()
                .map(|tab| tab.id)
                .collect::<Vec<_>>(),
            shell.tabs.active_id(),
            shell.tabs.records()[1].pinned,
        )
    });
    assert_eq!(
        state,
        (vec![TabId(0), TabId(1)], active, true),
        "the pinned tab did not move and the closed tab's select landed nowhere"
    );
}

/// `close` rides the close gate (panel-bands decision 16), as the
/// strip's own close glyph does: an unpinned tab closes, and a
/// pinned one is refused.
#[gpui::test]
fn a_tab_verb_s_close_rides_the_close_gate(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(
        cx,
        "tab-close",
        "d.tabs.close(2); d.tabs.pin(1); d.tabs.close(1)",
    );
    three_tabs_and_the_mirror(&shell, cx);
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.tabs.records().iter().any(|tab| tab.pinned)
        }),
        "the handler ran through: its pin landed"
    );
    assert_eq!(
        tab_ids(&shell, cx),
        vec![TabId(0), TabId(1)],
        "the unpinned tab closed and the pinned one was refused"
    );
}

/// The routing `just check` can hold for the two verbs that boot
/// a pane, and only as a source pin: `new` takes the `+`'s door
/// and `duplicate` the menu row's, since no headless test can
/// spawn a tab.
#[test]
fn the_new_and_duplicate_verb_arms_take_the_strip_s_own_doors() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    assert!(
        production.contains("None => self.new_tab(cx),")
            && production.contains("Some(index) => self.open_profile_tab(index, cx),")
            && production.contains("self.duplicate_tab(id, cx);"),
        "the verbs and the strip's rows are one door"
    );
}

/// The refusals only the shell can know are each said, at one line
/// (panel-bands decision 16): a tab gone since the mirror's last
/// push, a pinned tab's move, and a profile name the config does
/// not carry. The lines go to stdout, so the pin reads the source.
#[test]
fn the_shell_s_tab_verb_refusals_are_each_said_at_one_line() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    assert!(
        production.contains("dropterm: plugins: tabs {verb} dropped: tab {tab} is gone")
            && production.contains("dropterm: plugins: tabs move dropped: tab {tab} is pinned")
            && production.contains("dropterm: plugins: tabs new dropped: no profile named {name}"),
        "each shell-side refusal is one line"
    );
}

/// `new` is the `+`'s door: the verb spawns a tab, which boots a
/// real pane under the pump hand-off (pty-gate-harness): no pump
/// task, so the reader's wakes never reach the test scheduler's
/// thread-affinity gate.
#[gpui::test]
fn a_tab_verb_new_spawns_a_tab_through_the_plus_s_door(cx: &mut gpui::TestAppContext) {
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let (shell, _dir) = shell_over_a_tab_verbs_plugin(cx, "tab-new", "d.tabs.new()");
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| !shell.tabs.records().is_empty()),
        "the verb spawns a tab"
    );
    drop(view::take_deferred_pane_events());
}

/// `duplicate` is the menu row's door: the verb spawns a copy of
/// its tab after the active one, under the pump hand-off the pin
/// above rides.
#[gpui::test]
fn a_tab_verb_duplicate_spawns_a_copy_after_the_active_tab(cx: &mut gpui::TestAppContext) {
    let _handoff = view::PanePumpHandoff::arm();
    cx.update(gpui_component::init);
    let (shell, _dir) =
        shell_over_a_tab_verbs_plugin(cx, "tab-duplicate", "d.tabs.select(0); d.tabs.duplicate(0)");
    three_tabs_and_the_mirror(&shell, cx);
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.tabs.records().len() == 4),
        "the verb spawns the copy"
    );
    assert_eq!(
        tab_ids(&shell, cx),
        vec![TabId(0), TabId(3), TabId(1), TabId(2)],
        "the copy lands after the active tab"
    );
    drop(view::take_deferred_pane_events());
}

#[gpui::test]
fn the_drain_drops_send_text_on_a_dead_tab_and_keeps_serving(cx: &mut gpui::TestAppContext) {
    // The send_text drain's dead-tab half (script-commands spec):
    // a real command dispatch through the real host — the handler
    // send_texts to its ctx tab — over the paneless floor, where
    // every tab is dead. The outbound request rides ahead of the
    // handler's own log line on the same channel, so the line's
    // arrival proves the SendText event was drained through the
    // drop arm; the second dispatch proves the drain survived
    // it. (The write-lands half is the pane-surface walk, SC-w1
    // — the pane-booting gpui class is the parked pty-test-gate.)
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("sendtext");
    std::fs::create_dir_all(dir.0.join("plugins").join("cmd")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("cmd").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.command('ping', 'Ping the pane', function(p)\n\
               d.send_text('ping\\n')\n\
               print('ping ran on tab ' .. tostring(p.tab))\n\
             end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    let dispatch = |tab: u32| {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell
                    .lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand {
                        name: "ping".to_owned(),
                        tab,
                    });
            });
        });
    };
    dispatch(42);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let ran = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                !shell.script_commands.is_empty()
            })
        });
        if ran || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        cx.update(|cx| shell.update(cx, |shell, cx| {
            shell.drain_lua_host(cx);
            shell.script_commands.clone()
        })),
        vec![dropterm::core::keybinds::CommandRow {
            name: "ping".to_owned(),
            description: "Ping the pane".to_owned(),
            plugin: Some("cmd".to_owned()),
        }],
        "the load's registry landed through a drain that also walked the SendText drop"
    );
    // The drain survived the drop: a second dispatch answers, its
    // registry report and handler line draining clean.
    dispatch(43);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let drained = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.lua_host.spawned()
            })
        });
        if drained || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        cx.update(|cx| shell.update(cx, |shell, cx| {
            shell.drain_lua_host(cx);
            shell.panes.is_empty() && !shell.script_commands.is_empty()
        })),
        "the drain keeps serving after the dead-tab drops (the paneless floor stays paneless)"
    );
}

/// The host wakes in every session, dir or no dir (panel-bands
/// decision 11): construction spawns nothing, and the first pump's
/// startup mark is the work item that loads the dir.
#[gpui::test]
fn the_pump_s_mark_wakes_the_host_whether_or_not_the_plugins_dir_stood(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    for stood in [false, true] {
        let dir = ScratchDir::new("boot");
        let plugins = dir.0.join("plugins");
        if stood {
            std::fs::create_dir_all(&plugins).expect("plugins dir");
        }
        let shell = shell_over_plugins(plugins, cx);
        assert!(
            !cx.update(|cx| shell.read(cx).lua_host.spawned()),
            "construction arms nothing: the first pump sends the mark"
        );
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.pump(cx);
            });
        });
        assert!(
            cx.update(|cx| shell.read(cx).lua_host.spawned()),
            "one pump sends the mark: the first work item wakes the host, dir or no dir"
        );
        // The wake loads the (here empty) dir and reports its
        // registries; drain to quiet, no crash and no spam.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let quiet = cx.update(|cx| {
                shell.update(cx, |shell, cx| {
                    shell.drain_lua_host(cx);
                    shell.lua_host.try_event().is_none()
                })
            });
            if quiet || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

// --- event-hooks Task EH2: the focus pair off the poll transition ---

/// A scratch plugins dir holding one probe script (the view tests'
/// own `PluginsDir` shape).
struct FocusPluginsDir(std::path::PathBuf);

impl FocusPluginsDir {
    fn new(tag: &str, script: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-eh2-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(path.join("probe")).expect("create scratch plugin dir");
        std::fs::write(path.join("probe").join("plugin.lua"), script).expect("write probe script");
        Self(path)
    }
}

impl Drop for FocusPluginsDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The event-hooks EH2 scaffold: a shell whose Lua host stands
/// over the given plugins dir (a real dir opens the gate and
/// loads its script; a missing one is the closed-gate norm), one
/// tab in the list, no panes — the focus pair reads only the tab
/// id. The windowed context rides home with the shell (updates
/// need the visual context).
fn shell_over_lua_plugins(
    cx: &mut gpui::TestAppContext,
    plugins_dir: std::path::PathBuf,
) -> (Entity<Shell>, TabId, &mut gpui::VisualTestContext) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let config = DropTermConfig::default();
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    let mut tabs = tab_bar::TabList::default();
    let tab = tabs.spawn(false);
    let shell = cx.update(|_window, cx| {
        let (modal_focus, settings_focus) = (cx.focus_handle(), cx.focus_handle());
        cx.new(|_| {
            Shell::new(
                Instant::now(),
                Verdict::LayerShell,
                SurfaceInputs::from_config(&config),
                Arc::new(Mutex::new(SurfacePhase::Hidden)),
                Arc::new(Mutex::new(0u32)),
                verbs_rx,
                cli::Action::default(),
                tabs,
                HashMap::new(),
                config.clone(),
                signals_tx.clone(),
                signals_rx,
                (
                    "cosmic-dark".to_string(),
                    true,
                    [None; alacritty_terminal::term::color::COUNT],
                ),
                Vec::new(),
                None,
                config_rx,
                modal_focus,
                None,
                gpui::Font::default(),
                settings_focus,
                SpecsWatch {
                    table: None,
                    tx: specs_tx,
                    rx: specs_rx,
                },
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                dropterm::core::lua_host::LuaHost::new(plugins_dir),
                std::sync::mpsc::channel::<()>().1,
                &absent_panels_state(),
                ShellExecutor::with_mode(Verdict::LayerShell),
            )
        })
    });
    (shell, tab, cx)
}

/// Drain the shell's Lua log lines until one matches `wanted`
/// (everything seen, the match included) or five seconds pass —
/// the same poll-and-sleep the view tests use, through the
/// windowed context the shell reads need.
fn shell_lua_lines_until(
    shell: &Entity<Shell>,
    cx: &mut gpui::VisualTestContext,
    wanted: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        let mut batch = Vec::new();
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            while let Some(event) = shell.lua_host.try_event() {
                if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                    batch.push(line);
                }
            }
        });
        let hit = batch.iter().any(|line| wanted(line));
        lines.extend(batch);
        if hit {
            return lines;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    lines
}

#[gpui::test]
fn focus_transitions_forward_once_per_flip(cx: &mut gpui::TestAppContext) {
    // EH2's pin: the poll's transitions deliver exactly one bus
    // event per real flip — focus-gained with the newly active
    // tab, focus-lost with the one that lost — and steady polling
    // delivers nothing. A first-ever LOST (the seatless rest
    // state's read) is no flip of anything gained and forwards
    // nothing, mirroring the focus-loss wiring's own guard.
    let script = r"
local d = require('dropterm')
d.on('focus-gained', function(p) print('EH focus-gained tab=' .. tostring(p.tab)) end)
d.on('focus-lost', function(p) print('EH focus-lost tab=' .. tostring(p.tab)) end)
";
    let dir = FocusPluginsDir::new("flips", script);
    let (shell, tab, cx) = shell_over_lua_plugins(cx, dir.0.clone());
    let expected_tab = tab.0;
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.note_activation(false); // first-ever LOST: no flip
            shell.note_activation(true); // gained
            shell.note_activation(false); // lost
            shell.note_activation(false); // steady poll: no flip
            shell.note_activation(true); // gained again
            shell.forward_lua_focus_flips(); // the tick's apply point
        });
    });
    let through_lost = shell_lua_lines_until(&shell, cx, |line| {
        line.contains(&format!("EH focus-lost tab={expected_tab}"))
    });
    let after_lost = shell_lua_lines_until(&shell, cx, |line| {
        line.contains(&format!("EH focus-gained tab={expected_tab}"))
    });
    let seq: Vec<String> = through_lost
        .iter()
        .chain(after_lost.iter())
        .filter_map(|line| line.split("EH ").nth(1))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        seq,
        [
            format!("focus-gained tab={expected_tab}"),
            format!("focus-lost tab={expected_tab}"),
            format!("focus-gained tab={expected_tab}"),
        ],
        "one event per real flip, the transitioning tab each way — saw \
             {through_lost:?} {after_lost:?}"
    );
}

#[gpui::test]
fn focus_flips_reach_the_channel_in_every_session(cx: &mut gpui::TestAppContext) {
    // The bus stands in every session (panel-bands decision 11):
    // with no plugins dir at all a focus flip still reaches the
    // channel, and the flip is a work item that wakes the host.
    // The pin was `focus_flips_without_plugins_never_reach_the_
    // channel`, the closed-gate norm, reshaped on purpose.
    let absent =
        std::env::temp_dir().join(format!("dropterm-eh2-absent-{}-never", std::process::id()));
    let (shell, _tab, cx) = shell_over_lua_plugins(cx, absent);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.note_activation(true);
            shell.note_activation(false);
            shell.forward_lua_focus_flips();
        });
        let spawned = shell.read(cx).lua_host.spawned();
        assert!(
            spawned,
            "a focus flip on the standing bus reaches the channel and wakes the host"
        );
    });
}
// --- the advertising rows (plugin-manifest PM3) ---

fn write_manifest(plugins: &std::path::Path, id: &str, json: &str) {
    std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
    std::fs::write(plugins.join(id).join("plugin.json"), json).expect("write manifest");
}

fn write_script(plugins: &std::path::Path, id: &str, text: &str) {
    std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
    std::fs::write(plugins.join(id).join("plugin.lua"), text).expect("write script");
}

#[gpui::test]
fn declared_commands_advertise_at_launch_before_the_host_wakes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("advertise");
    // A one-command manifest and nothing else: the row stands from
    // boot, and construction wakes nothing. (The pin was
    // `..._without_a_host_thread`; since panel-bands decision 11
    // the host wakes at the first pump in every session, so the
    // row standing before that is the fact.)
    write_manifest(
        &dir.0.join("plugins"),
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go places" } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                !shell.lua_host.spawned(),
                "the boot scan never wakes the host"
            );
            assert_eq!(
                shell.script_commands,
                vec![dropterm::core::keybinds::CommandRow {
                    name: "go".to_owned(),
                    description: "Go places".to_owned(),
                    plugin: Some("lazy".to_owned()),
                }],
                "the declared row renders from launch"
            );
        });
    });
}

#[gpui::test]
fn a_manifest_style_rule_stands_at_launch_before_the_host_wakes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("styled-launch");
    // One styles rule and nothing else: the rule stands in the
    // engine from boot, and construction wakes nothing. (The pin
    // was `..._without_a_host_thread`; since panel-bands decision
    // 11 the host wakes at the first pump in every session.)
    write_manifest(
        &dir.0.join("plugins"),
        "tabber",
        r#"{ "styles": [ { "selector": "tab.active",
                "declarations": { "color": "accent", "font-weight": "bold" } } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                !shell.lua_host.spawned(),
                "the boot scan never wakes the host"
            );
            // The engine's manifest layer carries the rule: a
            // resolve on the focused tab answers the manifest's
            // declarations (the tab strip's own consume is the
            // tab_bar suite's pin).
            let engine = shell.style_engine.borrow();
            let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "tab",
                classes: &["active"],
                id: None,
                inline: &[],
            });
            assert_eq!(
                resolved.color,
                Some(dropterm::core::slots::SlotColor::Token("accent".to_owned())),
                "the manifest rule resolves from launch"
            );
            assert_eq!(
                resolved.weight,
                Some(dropterm::core::style_engine::FontWeight::Bold)
            );
        });
    });
}

#[gpui::test]
fn an_open_settings_popup_picks_up_a_reloaded_rule_by_the_re_theme_pass(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("styled-settings");
    write_manifest(
        &dir.0.join("plugins"),
        "styler",
        r#"{ "styles": [ { "selector": "settings-page.plugins",
                "declarations": { "background": "accent" } } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            // The seam the page root consumes (SE4): the resolve
            // answers the rule from launch...
            let resolved =
                shell
                    .style_engine
                    .borrow()
                    .resolve(&dropterm::core::style_engine::StyleNode {
                        element: "settings-page",
                        classes: &["plugins"],
                        id: None,
                        inline: &[],
                    });
            assert_eq!(
                resolved.background,
                Some(dropterm::core::slots::SlotColor::Token("accent".to_owned())),
                "the page rule resolves from launch"
            );
            // ...and the re-theme pass IS a fresh resolve per
            // frame: an edited manifest + the rescan's fresh scan
            // changes the next frame's answer — the window
            // repainting by the standing notify, headless at the
            // seam.
            write_manifest(
                &dir.0.join("plugins"),
                "styler",
                r#"{ "styles": [ { "selector": "settings-page.plugins",
                        "declarations": { "background": "green" } } ] }"#,
            );
            shell.rescan_manifests(cx);
            let resolved =
                shell
                    .style_engine
                    .borrow()
                    .resolve(&dropterm::core::style_engine::StyleNode {
                        element: "settings-page",
                        classes: &["plugins"],
                        id: None,
                        inline: &[],
                    });
            assert_eq!(
                resolved.background,
                Some(dropterm::core::slots::SlotColor::Token("green".to_owned())),
                "the re-theme pass re-resolves the fresh sheets"
            );
        });
    });
}

#[gpui::test]
fn a_dropped_manifest_drops_its_rules_at_the_next_rescan(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("styled-drop");
    let plugins = dir.0.join("plugins");
    write_manifest(
        &plugins,
        "tabber",
        r#"{ "styles": [ { "selector": "tab.active",
                "declarations": { "color": "accent" } } ] }"#,
    );
    let shell = shell_over_plugins(plugins.clone(), cx);
    // The manifest leaves: the next rescan rebuilds the sheets
    // and the rule is gone.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let path = plugins.join("tabber").join("plugin.json");
            std::fs::remove_file(&path).expect("drop the manifest");
            shell.rescan_manifests(cx);
            let engine = shell.style_engine.borrow();
            let resolved = engine.resolve(&dropterm::core::style_engine::StyleNode {
                element: "tab",
                classes: &["active"],
                id: None,
                inline: &[],
            });
            assert_eq!(
                resolved.color, None,
                "a dropped manifest drops its rules at the next reload"
            );
        });
    });
}

#[gpui::test]
fn the_declared_and_runtime_merge_is_one_seat_per_slug(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("merge");
    // The both-seats case: the manifest declares "go", an eager
    // script also registers it — the manifest wins the row.
    // The eager activation: the script must load so its runtime
    // registrations land for the merge.
    write_manifest(
        &dir.0.join("plugins"),
        "declared",
        r#"{ "commands": [ { "id": "go", "description": "manifest one" } ],
                "activation": ["on_startup"] }"#,
    );
    write_script(
        &dir.0.join("plugins"),
        "declared",
        "local d = require('dropterm')\n\
             d.command('go', 'runtime one', function() end)\n\
             d.command('other', 'runtime only', function() end)",
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // The mark seeds the host (the pump's own boot anchor): the
    // eager plugin loads, reports its registrations; the drain
    // merges them with the declared set.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 10 });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let done = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.script_commands.len() == 2
            })
        });
        if done || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        cx.update(|cx| shell.update(cx, |shell, cx| {
            shell.drain_lua_host(cx);
            shell.script_commands.clone()
        })),
        vec![
            dropterm::core::keybinds::CommandRow {
                name: "go".to_owned(),
                description: "manifest one".to_owned(),
                plugin: Some("declared".to_owned()),
            },
            dropterm::core::keybinds::CommandRow {
                name: "other".to_owned(),
                description: "runtime only".to_owned(),
                plugin: Some("declared".to_owned()),
            },
        ],
        "declared rows lead, runtime-only seats follow, the both-seat slug reads the manifest"
    );
}

#[gpui::test]
fn a_manifest_removal_drops_its_rows_on_the_next_rescan(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("removal");
    write_manifest(
        &dir.0.join("plugins"),
        "lazy",
        r#"{ "commands": [ { "id": "go", "description": "Go places" } ] }"#,
    );
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert_eq!(shell.script_commands.len(), 1);
        });
    });
    // The watcher's wake shape: the dir edit lands, the shell-side
    // rescan re-runs the scan and re-merges.
    std::fs::remove_dir_all(dir.0.join("plugins").join("lazy")).expect("remove the plugin");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.rescan_manifests(cx);
            assert!(
                shell.script_commands.is_empty(),
                "the dropped manifest drops its rows"
            );
        });
    });
}

/// Each declared row names the plugin whose manifest declares it
/// (plugin-audience): the dir id, the scope vocabulary.
#[test]
fn declared_command_rows_carry_their_plugin() {
    let dir = ScratchDir::new("declared-owner");
    let plugins = dir.0.join("plugins");
    write_manifest(
        &plugins,
        "toolkit",
        r#"{ "commands": [
                  { "id": "deploy", "description": "Ship the build" },
                  { "id": "rollback", "description": "Undo the last deploy" } ] }"#,
    );
    let scan = dropterm::core::plugins_manifest::scan(&plugins);
    let rows = declared_command_rows_of(&scan.plugins);
    assert_eq!(
        rows,
        vec![
            dropterm::core::keybinds::CommandRow {
                name: "deploy".to_owned(),
                description: "Ship the build".to_owned(),
                plugin: Some("toolkit".to_owned()),
            },
            dropterm::core::keybinds::CommandRow {
                name: "rollback".to_owned(),
                description: "Undo the last deploy".to_owned(),
                plugin: Some("toolkit".to_owned()),
            },
        ],
        "every declared row carries its declaring plugin's id"
    );
}

/// The owner field leaves the merge unchanged (plugin-audience):
/// one seat per slug, and the seat carries the manifest's row
/// whole, its `plugin` included, so a runtime registration by
/// another plugin does not re-own the slug.
#[test]
fn the_merge_keeps_the_manifest_row_and_its_plugin() {
    let row = |name: &str, description: &str, plugin: &str| dropterm::core::keybinds::CommandRow {
        name: name.to_owned(),
        description: description.to_owned(),
        plugin: Some(plugin.to_owned()),
    };
    let merged = merge_script_command_rows(
        &[row("go", "manifest one", "declared")],
        vec![
            row("go", "runtime one", "rival"),
            row("other", "runtime only", "rival"),
        ],
    );
    assert_eq!(
        merged,
        vec![
            row("go", "manifest one", "declared"),
            row("other", "runtime only", "rival"),
        ],
        "one seat per slug; the manifest's row, its plugin included, wins the both-seat slug"
    );
}

#[gpui::test]
fn a_settings_push_reaches_the_next_dispatch_ctx(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("carry-save");
    // The eager plugin's command opens a dialog whose title names
    // the ctx carry — the shell-observable half of the SettingsSync
    // path (plugin-manifest PM4).
    std::fs::create_dir_all(dir.0.join("plugins").join("save")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("save").join("plugin.json"),
        r#"{ "commands": [ { "id": "show", "description": "Show" } ],
                "settings": [
                    { "key": "prefix", "type": "string", "label": "P", "default": "" }
                ],
                "activation": ["on_startup"] }"#,
    )
    .expect("write manifest");
    std::fs::write(
        dir.0.join("plugins").join("save").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.command('show', 'Show', function(p)\n\
               d.dialog({ title = 'prefix=' .. tostring(p.settings.prefix),\n\
                          buttons = { { id = 'ok', label = 'OK' } } })\n\
             end)",
    )
    .expect("write script");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    // The boot arm: the push rides the mark's guard. Drive it the
    // way the pump does, then dispatch.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 10 });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let loaded = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                !shell.script_commands.is_empty()
            })
        });
        if loaded || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // The save path: the shell's values update, the push crosses,
    // the next dispatch's ctx carries them.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.plugin_settings_values.insert(
                "save".to_owned(),
                std::collections::BTreeMap::from([(
                    "prefix".to_owned(),
                    serde_json::json!("saved"),
                )]),
            );
            shell.push_plugin_settings();
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: "show".to_owned(),
                    tab: 1,
                });
        });
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut title = String::new();
    loop {
        let opened = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                if let Some(dialog) = &shell.pending_dialog {
                    title.clone_from(&dialog.title);
                    true
                } else {
                    false
                }
            })
        });
        if opened || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(title, "prefix=saved", "the push reached the ctx");
}

// --- the dialog's outcomes through the shell (input-slot, IS2) ---

/// The slot-event listener fixture: the handler opens a dialog
/// whose title is the event's sorted key list, kind, element,
/// `request_id` and value. A script's only road back to the shell
/// is a host event, and the pending spec is one the test can
/// read after a drain (the plugin-settings test's own channel).
const SLOT_ECHO: &str = "local d = require('dropterm')\n\
d.on('slot-event', function(p)\n\
  local keys = {}\n\
  for key in pairs(p) do keys[#keys + 1] = key end\n\
  table.sort(keys)\n\
  d.dialog({ title = table.concat(keys, ' ') .. ' | ' .. p.kind .. ' | ' .. p.element_id .. ' | ' .. (p.request_id or '-') .. ' | ' .. (p.value or '-'),\n\
             buttons = { { id = 'echo', label = 'echo' } } })\n\
end)";

/// A Shell over a plugins dir holding the slot-event listener,
/// with the given dialog mounted as a probe window's root: the
/// shell's own `mount_dialog` built the dialog and its sink, the
/// real bus carries what the sink emits, and the listener's
/// dialog comes back as the shell's pending spec.
fn mount_dialog_in_shell(
    cx: &mut gpui::TestAppContext,
    spec: dropterm::core::slots::DialogSpec,
) -> (
    gpui::VisualTestContext,
    Entity<Shell>,
    Entity<crate::dialog_slot::DialogSlot>,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("dialog-outcome");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(plugins.join("listener")).expect("the plugin dir");
    std::fs::write(plugins.join("listener").join("plugin.lua"), SLOT_ECHO)
        .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    // The startup mark, as the pump sends it: the interpreter
    // holds its startup window for it before it takes work. The
    // shell is then marked as having sent it, so a pumped test's
    // pump sends no second mark: on a host whose scripts are
    // already scanned, a mark requests an interpreter reload
    // (`lua_host.rs`), which is not what these pins test. The
    // scaffold's startup Toggle comes out for the same reason: it
    // would close a standing dialog on the first pump, while in
    // production the startup action fires once at boot, before
    // any dialog exists.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.pending_startup = None;
            shell.startup_marked = true;
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
        });
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                shell.update(cx, |shell, cx| shell.mount_dialog(spec, window, cx));
                shell
                    .read(cx)
                    .dialog
                    .clone()
                    .expect("the dialog took the seat")
            },
        )
        .expect("the window opens")
    });
    let dialog = cx.update(|cx| window.root(cx).expect("the dialog is its window's root"));
    let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
    // The harness binds the dialog's own Escape chord, as the
    // shell's boot does.
    cx.update(|_window, cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            DismissDialog,
            Some("dialog"),
        )]);
    });
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    (cx, shell, dialog)
}

/// Drain the shell's host the way the pump does until the
/// listener's echo dialog lands as the shell's pending spec, or
/// the deadline passes (the lua-host tests' own wait-for-the-reply
/// rule: no silence heuristic). The shell's boot asks are round
/// trips only the drain answers, so a test that never drains
/// parks the interpreter behind them.
fn echoed_dialog_title(cx: &mut gpui::VisualTestContext, shell: &Entity<Shell>) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let pending = cx.update(|_window, cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                shell.pending_dialog.as_ref().map(|spec| spec.title.clone())
            })
        });
        if pending.is_some() || Instant::now() >= deadline {
            return pending;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// An input dialog spec carrying a `request_id`.
fn input_dialog_spec() -> dropterm::core::slots::DialogSpec {
    dropterm::core::slots::DialogSpec {
        title: "New branch".to_owned(),
        body: Vec::new(),
        request_id: Some("new-branch".to_owned()),
        kind: dropterm::core::slots::DialogKind::Input {
            placeholder: None,
            value: None,
        },
    }
}

#[gpui::test]
fn a_submit_reaches_the_bus_as_input_submit_with_its_value_and_request_id(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_input("feature/x");
    cx.simulate_keystrokes("enter");
    assert_eq!(
            echoed_dialog_title(&mut cx, &shell),
            Some("element_id kind request_id slot surface value | input:submit |  | new-branch | feature/x".to_owned()),
            "one Enter is one input:submit, six keys, the typed text and the request_id"
        );
    cx.update(|_window, cx| {
        assert!(
            shell.read(cx).dialog.is_none(),
            "the outcome closed the seat"
        );
    });
}

#[gpui::test]
fn an_escape_reaches_the_bus_as_input_dismiss_and_nothing_else(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_input("draft");
    cx.simulate_keystrokes("escape");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | input:dismiss |  | new-branch | -"
                .to_owned()
        ),
        "Escape is one input:dismiss, five keys, and no value"
    );
}

#[gpui::test]
fn a_button_dialog_through_the_shell_keeps_its_four_keys(cx: &mut gpui::TestAppContext) {
    use dropterm::core::slots::{DialogButton, DialogKind};
    // The shipped payload, byte for byte, through the one sink:
    // no request_id given, so neither additive key rides.
    let spec = dropterm::core::slots::DialogSpec {
        title: "Ping".to_owned(),
        body: Vec::new(),
        request_id: None,
        kind: DialogKind::Buttons(vec![DialogButton {
            id: "ok".to_owned(),
            label: "OK".to_owned(),
            class: None,
            style: Vec::new(),
        }]),
    };
    let (mut cx, shell, _dialog) = mount_dialog_in_shell(cx, spec);
    cx.simulate_keystrokes("tab enter");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some("element_id kind slot surface | press | ok | - | -".to_owned()),
        "the button dialog's press carries exactly four keys"
    );
}
/// A pick dialog spec carrying a `request_id`, the spec's example.
fn pick_dialog_spec() -> dropterm::core::slots::DialogSpec {
    use dropterm::core::slots::{DialogItem, DialogKind};
    dropterm::core::slots::DialogSpec {
        title: "Deploy where?".to_owned(),
        body: Vec::new(),
        request_id: Some("pick-target".to_owned()),
        kind: DialogKind::Pick {
            items: vec![
                DialogItem {
                    id: "staging".to_owned(),
                    label: "Staging".to_owned(),
                    class: None,
                    style: Vec::new(),
                },
                DialogItem {
                    id: "prod".to_owned(),
                    label: "Production".to_owned(),
                    class: Some("danger".to_owned()),
                    style: Vec::new(),
                },
            ],
        },
    }
}

#[gpui::test]
fn a_select_reaches_the_bus_as_pick_select_with_its_id_and_request_id(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
    cx.simulate_keystrokes("down enter");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | pick:select | prod | pick-target | -"
                .to_owned()
        ),
        "Down and Enter are one pick:select, five keys, the row's id and the request_id"
    );
    repair_slot_after_close(&mut cx, &shell, &dialog, "a pick");
}

#[gpui::test]
fn an_escape_on_a_pick_dialog_reaches_the_bus_as_pick_dismiss(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
    cx.simulate_keystrokes("escape");
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | pick:dismiss |  | pick-target | -"
                .to_owned()
        ),
        "Escape on a pick is one pick:dismiss, five keys, and no value"
    );
    repair_slot_after_close(&mut cx, &shell, &dialog, "a pick's Escape");
}

// --- the keyboard's return (input-slot, IS2) ---

/// The slot a close seeds, read after the close: the repair slot
/// must hold exactly the handles the dialog could hold, and the
/// live capture must be empty.
fn repair_slot_after_close(
    cx: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    dialog: &Entity<crate::dialog_slot::DialogSlot>,
    path: &str,
) {
    let holds = cx.update(|_window, cx| dialog.read(cx).keyboard_holds());
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert!(
            shell.dialog.is_none(),
            "{path}: the close must leave the seat empty"
        );
        assert!(
            shell.dialog_focus.is_empty(),
            "{path}: the live capture must be spent"
        );
        assert_eq!(
            shell.dialog_focus_repair, holds,
            "{path}: the repair slot must hold every handle the dialog could hold"
        );
    });
}

#[gpui::test]
fn mounting_an_input_dialog_captures_the_field_and_the_container(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    let (captured, holds) = cx.update(|_window, cx| {
        (
            shell.read(cx).dialog_focus.clone(),
            dialog.read(cx).keyboard_holds(),
        )
    });
    assert_eq!(holds.len(), 2, "the input kind holds two handles");
    assert_eq!(
        captured, holds,
        "the shell captures every handle at open, so the repair can start from the field"
    );
}

#[gpui::test]
fn mounting_a_button_dialog_captures_the_container_alone(cx: &mut gpui::TestAppContext) {
    use dropterm::core::slots::{DialogButton, DialogKind};
    let spec = dropterm::core::slots::DialogSpec {
        title: "Ping".to_owned(),
        body: Vec::new(),
        request_id: None,
        kind: DialogKind::Buttons(vec![DialogButton {
            id: "ok".to_owned(),
            label: "OK".to_owned(),
            class: None,
            style: Vec::new(),
        }]),
    };
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, spec);
    let (captured, holds) = cx.update(|_window, cx| {
        (
            shell.read(cx).dialog_focus.clone(),
            dialog.read(cx).keyboard_holds(),
        )
    });
    assert_eq!(
        holds.len(),
        1,
        "the button kind holds one handle, as shipped"
    );
    assert_eq!(captured, holds);
}

#[gpui::test]
fn the_enter_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_input("feature/x");
    cx.simulate_keystrokes("enter");
    repair_slot_after_close(&mut cx, &shell, &dialog, "Enter");
}

#[gpui::test]
fn the_escape_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    cx.simulate_keystrokes("escape");
    repair_slot_after_close(&mut cx, &shell, &dialog, "Escape");
}

#[gpui::test]
fn the_scrim_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    // Bare scrim: below the top-centered panel (48px down, the
    // 1000px window's left edge).
    cx.simulate_click(gpui::point(px(20.), px(700.)), gpui::Modifiers::default());
    repair_slot_after_close(&mut cx, &shell, &dialog, "the scrim's press");
}

#[gpui::test]
fn the_focus_escape_close_seeds_the_repair_with_the_field_and_the_container(
    cx: &mut gpui::TestAppContext,
) {
    // The fourth close is the pump's: the dialog's own render
    // latches the escape, and the pump closes the seat.
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    repair_slot_after_close(&mut cx, &shell, &dialog, "the focus escape");
}

#[gpui::test]
fn the_repair_hands_the_keyboard_to_the_pane_from_whichever_handle_holds_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    // The pane's own handle, and a dialog's two.
    let pane = cx.update(|_window, cx| cx.focus_handle());
    let field = cx.update(|_window, cx| cx.focus_handle());
    let container = cx.update(|_window, cx| cx.focus_handle());
    for departed in [&field, &container] {
        cx.update(|window, cx| departed.focus(window, cx));
        let mut repair = vec![field.clone(), container.clone()];
        cx.update(|window, cx| {
            Shell::repair_modal_focus_many(&mut repair, Some(&pane), window, cx);
            assert!(
                pane.is_focused(window),
                "the keyboard on {:?} returns to the pane",
                std::ptr::from_ref(departed)
            );
            assert!(
                repair.is_empty(),
                "nothing holds either handle any more, so both drop"
            );
        });
    }
    // A departed handle nothing holds needs no repair: the
    // keyboard stays where it is.
    let elsewhere = cx.update(|_window, cx| cx.focus_handle());
    cx.update(|window, cx| {
        elsewhere.focus(window, cx);
        let mut repair = vec![field.clone(), container.clone()];
        Shell::repair_modal_focus_many(&mut repair, Some(&pane), window, cx);
        assert!(
            elsewhere.is_focused(window),
            "a handle nothing holds steals nothing"
        );
        assert!(repair.is_empty());
    });
}

#[gpui::test]
fn with_no_pane_a_still_held_departed_handle_keeps_waiting(cx: &mut gpui::TestAppContext) {
    // The repair's watching rule, for a shell with no active
    // pane: a departed handle that still holds the keyboard stays
    // in the slot until something else takes the keyboard.
    cx.update(gpui_component::init);
    let cx = cx.add_empty_window();
    let field = cx.update(|_window, cx| cx.focus_handle());
    let container = cx.update(|_window, cx| cx.focus_handle());
    cx.update(|window, cx| {
        field.focus(window, cx);
        let mut repair = vec![field.clone(), container.clone()];
        Shell::repair_modal_focus_many(&mut repair, None, window, cx);
        assert_eq!(
            repair,
            vec![field.clone()],
            "the unheld container drops; the held field keeps waiting"
        );
    });
}

/// A paneless Shell as a window's root under the Kit Root, the
/// production wrap, with the given dialog mounted: the shell's
/// own render composes it.
fn mount_shell_rooted(
    cx: &mut gpui::TestAppContext,
    spec: dropterm::core::slots::DialogSpec,
) -> (gpui::VisualTestContext, Entity<Shell>) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("dialog-frame");
    let plugins = dir.0.join("plugins");
    std::fs::create_dir_all(&plugins).expect("the plugins dir");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::StartupMark { elapsed_ms: 0 });
        });
    });
    let window = cx.update(|cx| {
        cx.bind_keys([gpui::KeyBinding::new(
            "escape",
            DismissDialog,
            Some("dialog"),
        )]);
        crate::dialog_slot::bind_dialog_keys(cx);
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                shell.update(cx, |shell, cx| shell.mount_dialog(spec, window, cx));
                cx.new(|cx| gpui_component::Root::new(shell.clone(), window, cx))
            },
        )
        .expect("the window opens")
    });
    let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    (cx, shell)
}

#[gpui::test]
fn a_shell_frame_walks_a_closed_dialogs_handles_through_the_repair(cx: &mut gpui::TestAppContext) {
    // The render's own glue: the dialog's repair slot reaches the
    // repair on the next frame. With no pane to receive the
    // keyboard, the watching rule shows: the handle still holding
    // it keeps waiting, the other drops, and the first one drops
    // once the keyboard moves on.
    let (mut cx, shell) = mount_shell_rooted(cx, input_dialog_spec());
    let (field, container) = cx.update(|_window, cx| {
        let dialog = shell
            .read(cx)
            .dialog
            .clone()
            .expect("the dialog is mounted");
        let mut holds = dialog.read(cx).keyboard_holds().into_iter();
        (
            holds.next().expect("the field"),
            holds.next().expect("the container"),
        )
    });
    cx.simulate_input("feature/x");
    cx.simulate_keystrokes("enter");
    // The shell's frame after the close sends both handles through
    // the repair.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (slot, field_holds) = cx.update(|window, cx| {
        (
            shell.read(cx).dialog_focus_repair.clone(),
            field.is_focused(window),
        )
    });
    assert!(field_holds, "the keyboard is still on the departed field");
    assert_eq!(
        slot,
        vec![field.clone()],
        "the frame sent both handles through the repair: the unheld container dropped, the held field keeps waiting with no pane to take it"
    );
    let onwards = cx.update(|_window, cx| cx.focus_handle());
    assert!(
        !slot.contains(&container),
        "a handle nothing holds drops on the first frame"
    );
    cx.update(|window, cx| {
        onwards.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    cx.update(|_window, cx| {
        assert!(
            shell.read(cx).dialog_focus_repair.is_empty(),
            "the keyboard moved on, so the last departed handle dropped"
        );
    });
}

/// Drive a focus escape to its end on a mounted dialog: the
/// keyboard leaves for a foreign handle, the dialog's own frame
/// latches it, and the pump acts on the latch. The pump's window
/// intents are not applied: the escape arm runs inside the pump,
/// and applying them opens a real window whose render would take
/// the echo this harness reads.
fn focus_escape_through_the_pump(
    cx: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    dialog: &Entity<crate::dialog_slot::DialogSlot>,
) {
    let outside = cx.update(|_window, cx| cx.focus_handle());
    cx.update(|window, cx| {
        outside.focus(window, cx);
        window.draw(cx).clear(cx);
    });
    assert!(
        cx.update(|_window, cx| dialog.read(cx).focus_escaped()),
        "the keyboard leaving the dialog's handles latches the escape"
    );
    let _ = cx.update(|_window, cx| shell.update(cx, Shell::pump));
}

#[gpui::test]
fn a_focus_escape_on_an_input_dialog_reaches_the_bus_as_input_dismiss(
    cx: &mut gpui::TestAppContext,
) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, input_dialog_spec());
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | input:dismiss |  | new-branch | -"
                .to_owned()
        ),
        "a focus escape on an input dialog is one input:dismiss"
    );
}

#[gpui::test]
fn a_focus_escape_on_a_pick_dialog_reaches_the_bus_as_pick_dismiss(cx: &mut gpui::TestAppContext) {
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, pick_dialog_spec());
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some(
            "element_id kind request_id slot surface | pick:dismiss |  | pick-target | -"
                .to_owned()
        ),
        "a focus escape on a pick dialog is one pick:dismiss"
    );
}

#[gpui::test]
fn a_focus_escape_on_a_button_dialog_reaches_the_bus_as_dismiss(cx: &mut gpui::TestAppContext) {
    use dropterm::core::slots::{DialogButton, DialogKind};
    // The shipped page's promise for the button dialog: "Escape,
    // the scrim's press, and a focus escape each emit `dismiss`".
    let spec = dropterm::core::slots::DialogSpec {
        title: "Ping".to_owned(),
        body: Vec::new(),
        request_id: None,
        kind: DialogKind::Buttons(vec![DialogButton {
            id: "ok".to_owned(),
            label: "OK".to_owned(),
            class: None,
            style: Vec::new(),
        }]),
    };
    let (mut cx, shell, dialog) = mount_dialog_in_shell(cx, spec);
    focus_escape_through_the_pump(&mut cx, &shell, &dialog);
    assert_eq!(
        echoed_dialog_title(&mut cx, &shell),
        Some("element_id kind slot surface | dismiss |  | - | -".to_owned()),
        "a focus escape on a button dialog is one dismiss"
    );
}

// --- the Plugins page's write path (plugin-manifest PM5) ---

#[gpui::test]
fn a_valid_plugin_setting_write_persists_and_pushes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("pm-write");
    std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("p").join("plugin.json"),
        r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
    )
    .expect("write manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_setting_write("p", "enabled", serde_json::json!(true), cx);
            assert!(shell.plugin_setting_error("p", "enabled").is_none());
            assert_eq!(
                shell.plugin_settings_values["p"]["enabled"],
                serde_json::json!(true)
            );
        });
    });
    // The store file holds the write, atomically.
    let path = dir.0.join("plugins-settings.json");
    let (values, _) = dropterm::core::plugins_manifest::read_store(&path);
    assert_eq!(values["p"]["enabled"], serde_json::json!(true));
}

#[gpui::test]
fn a_wrong_typed_plugin_setting_write_keeps_the_prior_value_with_an_error(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("pm-wrong");
    std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("p").join("plugin.json"),
        r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
    )
    .expect("write manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            // The prior value lands first.
            shell.plugin_setting_write("p", "enabled", serde_json::json!(true), cx);
            // The wrong-typed write: the error sets, the prior stands.
            shell.plugin_setting_write("p", "enabled", serde_json::json!("yes"), cx);
            let error = shell
                .plugin_setting_error("p", "enabled")
                .expect("the inline error")
                .clone();
            assert!(error.contains("boolean"), "{error}");
            assert_eq!(
                shell.plugin_settings_values["p"]["enabled"],
                serde_json::json!(true),
                "the prior value stands"
            );
        });
    });
    let (values, _) =
        dropterm::core::plugins_manifest::read_store(&dir.0.join("plugins-settings.json"));
    assert_eq!(values["p"]["enabled"], serde_json::json!(true));
}

#[gpui::test]
fn an_unknown_plugin_setting_row_writes_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("pm-unknown");
    std::fs::create_dir_all(dir.0.join("plugins").join("p")).expect("plugin dir");
    std::fs::write(
        dir.0.join("plugins").join("p").join("plugin.json"),
        r#"{ "settings": [
                    { "key": "enabled", "type": "boolean", "label": "E", "default": false }
                ] }"#,
    )
    .expect("write manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_setting_write("p", "ghost", serde_json::json!(true), cx);
            assert!(
                shell
                    .plugin_setting_error("p", "ghost")
                    .is_some_and(|e| e.contains("no declared row"))
            );
            assert!(shell.plugin_settings_values.is_empty());
        });
    });
    assert!(
        !dir.0.join("plugins-settings.json").exists(),
        "no store file without an accepted write"
    );
}

// --- the one-time ask about the GNOME Shell extension (gnome-extension Task 8) ---

use dropterm::core::shell_extension::Seen;

/// The held-look gate's ends: the signal the look fires once run,
/// and the facts the test answers it with.
type HeldLookEnds = (
    std::sync::mpsc::Sender<()>,
    std::sync::mpsc::Receiver<(Seen, Option<bool>)>,
);

/// A shell whose two calls for the page are doubles, and whose
/// settings writes land in a directory of the test's own: the look
/// answers `seen`, and the switch-on records its uuids.
struct AskRig {
    shell: Entity<Shell>,
    store: ScratchDir,
    switched_on: Arc<Mutex<Vec<String>>>,
    /// The held-look gate's look-side ends, moved into `held` by
    /// [`AskRig::hold_the_next_look`]: the shell's next look then
    /// signals and waits for the facts the test chooses.
    held_ends: Mutex<Option<HeldLookEnds>>,
    /// Fires, once, when the shell ran a held look.
    look_started: std::sync::mpsc::Receiver<()>,
    /// Releases a held look with the facts it answers.
    answer_the_held: std::sync::mpsc::Sender<(Seen, Option<bool>)>,
    /// The gate the seam consults, `None` while no hold is armed.
    held: Arc<Mutex<Option<HeldLookEnds>>>,
}

impl AskRig {
    /// What the store says about the key: `None` while nothing was
    /// written to it.
    fn asked_in_the_store(&self) -> Option<bool> {
        let path = self
            .store
            .0
            .join(dropterm::core::config::store::SETTINGS_FILE);
        dropterm::core::config::store::load::<DropTermConfig>(&path)
            .map(|config| config.gnome_extension_asked)
    }

    /// Releases a held look with the facts it answers.
    fn release_the_held_look(&self, facts: (Seen, Option<bool>)) {
        self.answer_the_held
            .send(facts)
            .expect("the held look waits");
    }

    /// Arms the gate: the shell's next look is held mid-flight —
    /// it fires [`Self::started_look`] and then waits for
    /// [`Self::release_the_held_look`].
    fn hold_the_next_look(&self) {
        let ends = self
            .held_ends
            .lock()
            .expect("held-ends lock")
            .take()
            .expect("the hold is armed once");
        *self.held.lock().expect("held-look lock") = Some(ends);
    }

    /// Fires, bounded, once the shell ran the held look: an error
    /// here is a look the open never started.
    fn started_look(&self, bounded: Duration) -> Result<(), std::sync::mpsc::RecvTimeoutError> {
        self.look_started.recv_timeout(bounded)
    }

    /// The uuids the switch-on was asked for.
    fn switched_on(&self) -> Vec<String> {
        self.switched_on.lock().expect("switched-on lock").clone()
    }

    /// What one tick of the pump queues about the extension: the
    /// page's offer (the old ask is gone).
    fn queued_extension_action(&self, cx: &mut gpui::VisualTestContext) -> Option<Action> {
        let pumped = cx.update(|_window, cx| self.shell.update(cx, Shell::pump));
        pumped
            .actions
            .into_iter()
            .find(|action| matches!(action, Action::OfferExtensionPage))
    }

    /// Whether one tick of the pump queues the page's offer.
    fn queues_the_offer(&self, cx: &mut gpui::VisualTestContext) -> bool {
        self.queued_extension_action(cx).is_some()
    }

    /// The next consultation, as the boot and the replay open see
    /// it: `Some` while the purpose still needs the Shell.
    fn next_look(
        &self,
        cx: &mut gpui::VisualTestContext,
        purpose: LookPurpose,
    ) -> Option<impl FnOnce() + Send + use<>> {
        cx.update(|_window, cx| {
            self.shell
                .update(cx, |shell, _| shell.shell_extension_look_to_run(purpose))
        })
    }
}

fn ask_rig(
    cx: &mut gpui::TestAppContext,
    mode: Verdict,
    asked: bool,
    summon_settled: bool,
    seen: Seen,
    version_matches: Option<bool>,
) -> (AskRig, &mut gpui::VisualTestContext) {
    let config = DropTermConfig {
        session_persistence_enabled: false,
        gnome_extension_asked: asked,
        onboarding_dismissed: summon_settled,
        ..DropTermConfig::default()
    };
    let ((shell, _verbs, _tray, _phase), cx) = shell_with_verb_wire_in_mode(cx, config, mode);
    let store = ScratchDir::new("extension-ask");
    let switched_on = Arc::new(Mutex::new(Vec::new()));
    let recording = Arc::clone(&switched_on);
    let store_dir = store.0.clone();
    let (started_tx, look_started) = std::sync::mpsc::channel();
    let (answer_the_held, answer_rx) = std::sync::mpsc::channel::<(Seen, Option<bool>)>();
    let held: Arc<Mutex<Option<HeldLookEnds>>> = Arc::new(Mutex::new(None));
    let held_for_seam = Arc::clone(&held);
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.settings_dir = Some(store_dir);
            shell.extension_page = ShellExtensionSeams {
                look: Arc::new(move || {
                    // The held-look gate: when a test armed it, the
                    // look signals and waits for the facts the test
                    // chose, so the look's own thread is pinned,
                    // not raced.
                    if let Some((started, answer)) =
                        held_for_seam.lock().expect("held-look lock").take()
                    {
                        let _ = started.send(());
                        let facts = answer.recv().expect("the test answers the held look");
                        return facts;
                    }
                    (seen, version_matches)
                }),
                switch_on: Arc::new(move |uuid| {
                    recording
                        .lock()
                        .expect("switched-on lock")
                        .push(uuid.to_string());
                }),
            };
        });
    });
    (
        AskRig {
            shell,
            store,
            switched_on,
            held_ends: Mutex::new(Some((started_tx, answer_rx))),
            look_started,
            answer_the_held,
            held,
        },
        cx,
    )
}

/// A shell whose settings writes land in a directory of the test's
/// own: the wizard's write-path pin and the Setup card's own
/// scaffold (the ask rig's shape).
struct WizardRig {
    shell: Entity<Shell>,
    store: ScratchDir,
}

impl WizardRig {
    /// What the store says about the wizard's flag: `None` while
    /// nothing was written to it.
    fn dismissed_in_the_store(&self) -> Option<bool> {
        self.flag_in_the_store(|config| config.onboarding_dismissed)
    }

    /// The same read for the plugins page's flag
    /// (onboarding-plugins R5).
    fn plugins_settled_in_the_store(&self) -> Option<bool> {
        self.flag_in_the_store(|config| config.onboarding_plugins_settled)
    }

    /// The store's settings file loaded whole, reduced to one flag:
    /// `None` while nothing was written to it.
    fn flag_in_the_store(&self, flag: impl Fn(&DropTermConfig) -> bool) -> Option<bool> {
        let path = self
            .store
            .0
            .join(dropterm::core::config::store::SETTINGS_FILE);
        dropterm::core::config::store::load::<DropTermConfig>(&path).map(|config| flag(&config))
    }
}

fn wizard_rig(
    cx: &mut gpui::TestAppContext,
    config: DropTermConfig,
) -> (WizardRig, &mut gpui::VisualTestContext) {
    let ((shell, _verbs, _tray, _phase), cx) =
        shell_with_verb_wire_in_mode(cx, config, Verdict::PlainWindow);
    let store = ScratchDir::new("wizard");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| {
            shell.settings_dir = Some(store.0.clone());
        });
    });
    (WizardRig { shell, store }, cx)
}

/// The terminal's window (onboarding-popup spec, POP7): the shell
/// hosted under the Kit Root, the app's own hosting, with nothing
/// open over it — the settings rig's window before its Settings
/// opens. The wizard tests click their `onboarding-*` selectors in
/// it and read the shell's state, as the settings tests do.
fn terminal_window(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(gpui::px(960.), gpui::px(720.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| KitRoot::new(shell.clone(), window, cx).bg(gpui::transparent_black()))
            },
        )
        .expect("the window opens")
    });
    let terminal = gpui::VisualTestContext::from_window(window.into(), cx);
    terminal.run_until_parked();
    terminal
}

/// The standing wizard's keyboard handle, read off the shell's
/// record: the handle the top-popup rules answer while it shows.
fn wizard_focus(shell: &Entity<Shell>, cx: &App) -> gpui::FocusHandle {
    shell
        .read(cx)
        .wizard_view()
        .expect("the wizard stands")
        .read(cx)
        .focus_handle()
}

/// Whether the scratch store at `dir` holds nothing: no settings
/// file was written to it.
fn nothing_written(dir: &std::path::Path) -> bool {
    dropterm::core::config::store::load::<DropTermConfig>(
        &dir.join(dropterm::core::config::store::SETTINGS_FILE),
    )
    .is_none()
}

/// The wizard covers the terminal whole, over the terminal and
/// over an open Settings (onboarding-popup spec, R1, R5): the top
/// layer, whether or not Settings stands beneath it, and it stays
/// when Settings closes under it.
#[gpui::test]
fn the_wizard_renders_over_the_terminal_and_over_settings(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, mut terminal) =
        settings_rig(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-cover");
    terminal.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::FirstRun);
    });
    terminal.run_until_parked();
    let covers = |terminal: &mut gpui::VisualTestContext, over: &str| {
        let bounds = terminal.update(|window, _| window.bounds());
        assert_eq!(
            terminal.debug_bounds("onboarding-root"),
            Some(bounds),
            "the wizard covers the terminal whole over {over}"
        );
    };
    terminal.update(|_, cx| assert!(shell.read(cx).settings.open, "arranged: Settings shows"));
    covers(&mut terminal, "the open Settings");
    assert!(
        terminal.debug_bounds("onboarding-header-close").is_some(),
        "the wizard's header lays over Settings"
    );
    // Settings closes beneath it: the wizard stays, still covering
    // the terminal.
    terminal.update(|_, cx| shell.update(cx, Shell::close_settings));
    terminal.run_until_parked();
    terminal.update(|_, cx| {
        assert!(!shell.read(cx).settings.open, "arranged: Settings closed");
        assert!(
            shell.read(cx).wizard_view().is_some(),
            "the wizard stays over the terminal"
        );
    });
    covers(&mut terminal, "the terminal");
}

/// A wizard close route under test: its name, the origin that
/// offers it, and the press that closes.
type CloseRoute<'a> = (
    &'a str,
    crate::onboarding::Origin,
    fn(&mut gpui::VisualTestContext),
);

/// Closing returns the keyboard (onboarding-popup spec, criterion
/// 3, keyboard rule 3): the header's close, Escape, and the
/// footer's Close each drop the wizard and write nothing, and the
/// keyboard returns to Settings' handle when Settings is showing,
/// to the active pane's otherwise.
#[gpui::test]
fn closing_the_wizard_returns_the_keyboard_to_settings_else_the_pane(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, pane, _terminal_engine, mut terminal) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-close");
    let settings = terminal.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    let pane_focus = terminal.update(|_, cx| pane.read(cx).focus_handle().clone());
    let routes: [CloseRoute<'_>; 3] = [
        (
            "the header's close",
            crate::onboarding::Origin::FirstRun,
            |window| click_selector(window, "onboarding-header-close"),
        ),
        ("Escape", crate::onboarding::Origin::FirstRun, |window| {
            window.simulate_keystrokes("escape");
        }),
        (
            "the footer's Close",
            crate::onboarding::Origin::Replay,
            |window| click_selector(window, "onboarding-close"),
        ),
    ];
    for (route, origin, close) in routes {
        for settings_showing in [true, false] {
            terminal.update(|_, cx| {
                shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
                if settings_showing {
                    Shell::open_settings(
                        &shell,
                        dropterm::core::settings::SettingsPage::Appearance,
                        cx,
                    );
                } else {
                    shell.update(cx, Shell::close_settings);
                }
                crate::onboarding::open_onboarding(cx, &shell, origin);
            });
            paint_settings(&mut terminal);
            let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
            assert!(
                holds_the_keyboard(&mut terminal, &wizard),
                "{route}, Settings {settings_showing}: arranged, the wizard holds the keyboard"
            );
            close(&mut terminal);
            terminal.update(|_, cx| {
                assert_eq!(
                    shell.read(cx).settings.open,
                    settings_showing,
                    "{route}: the close leaves Settings as it was"
                );
                assert!(
                    shell.read(cx).wizard_view().is_none(),
                    "{route}, Settings {settings_showing}: the shell holds no wizard"
                );
            });
            assert!(
                nothing_written(&store.0),
                "{route}: the close writes nothing"
            );
            paint_settings(&mut terminal);
            let (back, not_back) = if settings_showing {
                (&settings, &pane_focus)
            } else {
                (&pane_focus, &settings)
            };
            assert!(
                holds_the_keyboard(&mut terminal, back),
                "{route}, Settings {settings_showing}: the keyboard returned to {}",
                if settings_showing {
                    "Settings"
                } else {
                    "the pane"
                }
            );
            assert!(
                !holds_the_keyboard(&mut terminal, not_back),
                "{route}, Settings {settings_showing}: the keyboard is nowhere else"
            );
        }
    }
}

/// Settings beneath the wizard never claims the keyboard
/// (onboarding-popup spec, the keyboard rules): the top popup's
/// claim answers the wizard first (POP3), so Settings' handle,
/// focused by hand, loses the keyboard on the next render.
#[gpui::test]
fn settings_under_the_wizard_never_takes_the_keyboard(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _pane, _terminal_engine, mut terminal) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-top");
    terminal.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::SummonKey);
    });
    paint_settings(&mut terminal);
    let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
    let settings = terminal.update(|_, cx| shell.read(cx).settings_capture_focus.clone());
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "the wizard, the top popup, holds the keyboard over Settings"
    );
    terminal.update(|window, cx| {
        settings.focus(window, cx);
        assert!(
            settings.is_focused(window),
            "arranged: Settings' handle holds the keyboard by hand"
        );
    });
    paint_settings(&mut terminal);
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "the next render gives the wizard the keyboard back"
    );
    assert!(
        !holds_the_keyboard(&mut terminal, &settings),
        "and Settings beneath it never holds it"
    );
}

/// While the wizard shows no keystroke reaches the pane beneath it
/// (onboarding-popup spec, criterion 6): typed over the wizard, the
/// letters never show in the pane's rows; typed once the wizard is
/// gone, they do, which is the control that makes the first half
/// mean something. The Settings seat's own pin, over the wizard.
#[gpui::test]
fn a_keystroke_over_the_wizard_never_reaches_the_pane(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _pane, terminal_engine, mut terminal) =
        settings_rig_with_a_pane(cx, dropterm::core::settings::SettingsPage::Appearance);
    let store = ScratchDir::new("wizard-keystrokes");
    terminal.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_dir = Some(store.0.clone());
            shell.close_settings(cx);
        });
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::FirstRun);
    });
    paint_settings(&mut terminal);
    let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "arranged: the wizard holds the keyboard over the pane"
    );
    for key in ["q", "z"] {
        terminal.simulate_keystrokes(key);
    }
    for _ in 0..20 {
        paint_settings(&mut terminal);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(
        !terminal_engine
            .lock()
            .expect("engine lock")
            .visible_rows()
            .iter()
            .any(|row| row.contains("qz")),
        "the keystrokes reached the pane under the wizard:\n{:?}",
        terminal_engine.lock().expect("engine lock").visible_rows()
    );
    // The control: the wizard leaves by its header's close, and the
    // same keys land.
    click_selector(&mut terminal, "onboarding-header-close");
    paint_settings(&mut terminal);
    for key in ["l", "t"] {
        terminal.simulate_keystrokes(key);
    }
    assert!(
        pane_shows(&mut terminal, &terminal_engine, "lt"),
        "the control: with the wizard gone the keystrokes land"
    );
}

/// A hide and a show return the wizard as it was (onboarding-popup
/// spec, criterion 6; the keyboard rules): the hotkey hides the
/// whole terminal, wizard and all, and the next show returns it on
/// its page with the keyboard. The scaffold boots hidden, so the
/// walk is show, hide, show, and it reads the record at each step
/// (the Settings seat's own walk). The keyboard is read in the
/// terminal's window after the reset every show runs, since the
/// walk's shown window is the measuring probe's; the shown
/// window's own first frame is the owner's OP-w4.
#[gpui::test]
fn a_hide_and_show_returns_the_wizard_on_its_page_with_the_keyboard(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let ((shell, verbs, _signals, _phase), cx) = shell_with_signal_wire(cx);
    let store = ScratchDir::new("wizard-show");
    cx.update(|_, cx| {
        shell.update(cx, |shell, _| shell.settings_dir = Some(store.0.clone()));
        crate::onboarding::open_onboarding(cx, &shell, crate::onboarding::Origin::FirstRun);
    });
    cx.update(|_window, cx| shell.update(cx, Shell::pump));
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the scaffold's surface stands hidden before the walk"
        );
    });
    let standing = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let view = shell.read(cx).wizard_view().expect("the wizard stands");
            assert_eq!(
                view.read(cx).current_page(),
                Some(dropterm::core::onboarding::Page::SummonKey),
                "on its page"
            );
        });
    };
    let debounce =
        dropterm::core::surface_lifecycle::TOGGLE_DEBOUNCE + std::time::Duration::from_millis(10);
    // The hotkey: the show, the terminal with the wizard on it.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the show queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal"
        );
    });
    standing(cx);
    // The hotkey again: the hide, the surface gone, the wizard
    // staying as it is.
    std::thread::sleep(debounce);
    verbs.send(cli::Action::Toggle).expect("the hide queues");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Hidden),
            "the hotkey hid the terminal"
        );
    });
    standing(cx);
    // And once more: the show.
    std::thread::sleep(debounce);
    verbs
        .send(cli::Action::Toggle)
        .expect("the show queues again");
    pump_and_apply(&shell, cx);
    cx.update(|_, cx| {
        assert!(
            matches!(shell.read(cx).machine.state, SurfaceState::Measuring(_)),
            "the hotkey showed the terminal again"
        );
    });
    standing(cx);
    // The keyboard: the reset every show runs spares the wizard,
    // and the frame after it leaves the keyboard on the wizard.
    let mut terminal = terminal_window(&shell, cx);
    terminal.update(|_window, cx| reset_show_watch(cx, &shell));
    paint_settings(&mut terminal);
    terminal.update(|_, cx| {
        assert!(
            shell.read(cx).wizard_view().is_some(),
            "the show's reset spares the wizard"
        );
    });
    let wizard = terminal.update(|_, cx| wizard_focus(&shell, cx));
    assert!(
        holds_the_keyboard(&mut terminal, &wizard),
        "and the frame after the reset leaves the keyboard on the wizard"
    );
}

/// The show reset spares the wizard (onboarding-popup spec, the
/// keyboard rules): `reset_show_watch` runs at every show, and the
/// wizard's record rides in the shell untouched, so the shown
/// window mounts it again on its page. A tripwire on the source,
/// the Settings popup's own.
#[test]
fn the_show_reset_spares_the_wizard() {
    let source = include_str!("../app_shell.rs");
    let start = source
        .find("fn reset_show_watch(")
        .expect("the show reset beside its doc");
    let body = &source[start
        ..source[start..]
            .find("\n}\n")
            .map(|at| start + at)
            .expect("the function's close")];
    assert!(
        !body.contains("wizard"),
        "the show reset must leave the wizard's record alone:\n{body}"
    );
}

/// The Global group's verbs hug their labels (global-toggle-guidance
/// spec): "Open keyboard settings", the revert, and "Set up the
/// summon key…" stand as wide as their words, like the keybind
/// rows' chips. The regression: a Kit Button under a `v_flex`
/// stretches, and a bare verb once laid the whole group wide.
#[gpui::test]
#[cfg(target_os = "linux")]
fn the_summon_group_s_verbs_hug_their_labels(cx: &mut gpui::TestAppContext) {
    use dropterm::core::global_shortcut::Environment;
    cx.update(gpui_component::init);
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    cx.update(|cx| {
        rig.shell.update(cx, |shell, _| {
            shell.settings.summon.environment = Environment::Cosmic;
            shell.settings.summon.marker = true;
        });
    });
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Keybindings,
    );
    let page = settings
        .debug_bounds("settings-keybind-search")
        .expect("the keybindings page laid");
    for hook in [
        "summon-open-keyboard",
        "summon-remove-marker",
        "summon-open-onboarding",
    ] {
        let bounds = settings
            .debug_bounds(hook)
            .unwrap_or_else(|| panic!("{hook} painted no button"));
        assert!(
            bounds.size.width < page.size.width,
            "{hook} fills the page's width ({}) instead of hugging its label",
            bounds.size.width
        );
    }
}

/// "Set up the summon key…" opens the summon page alone over
/// Settings (onboarding-popup spec, criterion 5, R5): pressed in
/// the Global group with Settings open, it shows the wizard over
/// Settings, covering it whole, with **Close** and no forward
/// button and no indicator; closing it returns to Settings on the
/// page it was left on.
#[gpui::test]
fn the_summon_key_button_opens_the_summon_page_alone_over_settings(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Keybindings,
    );
    click_selector(&mut settings, "summon-open-onboarding");
    let bounds = settings.update(|window, _| window.bounds());
    assert_eq!(
        settings.debug_bounds("onboarding-root"),
        Some(bounds),
        "the wizard covers Settings whole"
    );
    settings.update(|_, cx| {
        let read = rig.shell.read(cx);
        assert!(read.settings.open, "Settings stays open beneath the wizard");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "on the page it was left on"
        );
        let view = read.wizard_view().expect("the opener recorded the wizard");
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::SummonKey),
            "on the summon page alone"
        );
    });
    for (part, renders) in [
        ("onboarding-close", true),
        ("onboarding-forward", false),
        ("onboarding-indicator", false),
    ] {
        assert_eq!(
            settings.debug_bounds(part).is_some(),
            renders,
            "{part}, on the summon page alone"
        );
    }
    click_selector(&mut settings, "onboarding-close");
    settings.update(|_, cx| {
        let read = rig.shell.read(cx);
        assert!(read.wizard_view().is_none(), "the wizard is gone");
        assert!(read.settings.open, "and Settings is back");
        assert_eq!(
            read.settings.page,
            dropterm::core::settings::SettingsPage::Keybindings,
            "on the page it was left on"
        );
    });
}

#[gpui::test]
fn a_first_run_onboarding_skip_persists_the_flag_through_the_shell(cx: &mut gpui::TestAppContext) {
    // The end-to-end pin task 3 deferred (PW2): a real shell, a
    // real wizard, Skip, and the flag in a store of the test's
    // own. The production report maps the press's write through
    // `Shell::write_settings` into `settings_dir`.
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun);
    });
    terminal.run_until_parked();
    click_selector(&mut terminal, "onboarding-forward");
    assert_eq!(
        rig.dismissed_in_the_store(),
        Some(true),
        "Skip's write landed in the store"
    );
}

#[gpui::test]
fn the_plugins_page_receives_the_shells_plugins_dir_and_skip_persists_the_flag(
    cx: &mut gpui::TestAppContext,
) {
    // onboarding-plugins R7, criterion 7 (2026-12-01; POPL3): the
    // production opener's wiring, end to end through
    // `open_onboarding` — the shell reads the running host's
    // plugins folder, shortens the home folder, and hands the page
    // the result. Skip then persists the flag through the one write
    // path, as the summon page's Skip does. The guide button is
    // never pressed here: this opener is the real one.
    let config = DropTermConfig {
        onboarding_dismissed: true,
        onboarding_autocomplete_settled: true,
        ..DropTermConfig::default()
    };
    let (rig, _) = wizard_rig(cx, config);
    // The rig's host carries an empty folder, over which the folder
    // assertion below would compare two empty strings: the shell
    // gets a real one, under the real home, so the printed line is
    // read against a path the shortening shows on.
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let folder = home
        .clone()
        .unwrap_or_default()
        .join(".cache/dropterm-wizard-pin/plugins");
    cx.update(|cx| {
        rig.shell.update(cx, |shell, _| {
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(folder.clone());
        });
    });
    let mut terminal = terminal_window(&rig.shell, cx);
    let view = terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    assert!(
        nothing_written(&rig.store.0),
        "opening the wizard writes nothing"
    );
    let printed = terminal.update(|_, cx| {
        assert_eq!(
            view.read(cx).current_page(),
            Some(dropterm::core::onboarding::Page::Plugins),
            "the walk lands on the plugins page"
        );
        view.read(cx).plugins_dir().to_string()
    });
    // Under an absolute home the line shortens to `~`; with no
    // absolute home to shorten against, it prints the folder whole.
    let expected = if home
        .as_deref()
        .is_some_and(|home| std::path::Path::new(home).is_absolute())
    {
        "~/.cache/dropterm-wizard-pin/plugins".to_string()
    } else {
        folder.display().to_string()
    };
    assert_eq!(
        printed, expected,
        "the page prints the host's folder, the home folder shortened"
    );
    assert!(
        terminal.debug_bounds("onboarding-plugins-guide").is_some(),
        "the page renders in the terminal's window"
    );
    click_selector(&mut terminal, "onboarding-forward");
    assert_eq!(
        rig.plugins_settled_in_the_store(),
        Some(true),
        "Skip's write landed in the store"
    );
}

#[gpui::test]
fn the_advanced_page_offers_run_setup_again_on_no_other_page(cx: &mut gpui::TestAppContext) {
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    assert!(
        settings.debug_bounds("settings-run-setup-again").is_some(),
        "the Advanced page carries the Run setup again button"
    );
    settings.update(|_, cx| {
        Shell::open_settings(
            &rig.shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    settings.run_until_parked();
    assert!(
        settings.debug_bounds("settings-run-setup-again").is_none(),
        "no other page carries the card"
    );
}

#[gpui::test]
fn the_general_page_carries_the_general_information_block(cx: &mut gpui::TestAppContext) {
    // settings-general spec: the page the strip names General
    // opens on the General information card — the version, the
    // project link, the Open config file button, and the About
    // button — above the Advanced section; no other page hosts
    // the block.
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    for hook in [
        "settings-general-version",
        "settings-general-link",
        "settings-open-config",
        "settings-open-about",
    ] {
        assert!(
            settings.debug_bounds(hook).is_some(),
            "{hook} rendered no row"
        );
    }
    settings.update(|_, cx| {
        Shell::open_settings(
            &rig.shell,
            dropterm::core::settings::SettingsPage::Appearance,
            cx,
        );
    });
    settings.run_until_parked();
    for hook in [
        "settings-general-version",
        "settings-general-link",
        "settings-open-config",
        "settings-open-about",
    ] {
        assert!(
            settings.debug_bounds(hook).is_none(),
            "{hook} renders on no other page"
        );
    }
}

#[gpui::test]
fn the_general_block_s_about_button_opens_the_about_card(cx: &mut gpui::TestAppContext) {
    let (rig, _) = wizard_rig(cx, DropTermConfig::default());
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    settings.update(|_, cx| {
        assert!(rig.shell.read(cx).about.is_none(), "the card starts closed");
    });
    click_selector(&mut settings, "settings-open-about");
    settings.update(|_, cx| {
        assert!(
            rig.shell.read(cx).about.is_some(),
            "the press opened the About card"
        );
        assert!(
            rig.shell.read(cx).settings.open,
            "Settings stays open beneath the card"
        );
    });
}

#[gpui::test]
fn run_setup_again_opens_the_wizard_with_back_next_and_close_over_a_settled_page(
    cx: &mut gpui::TestAppContext,
) {
    // R11 over a settled summon page: every askable page, settled
    // or not, with Back, Next, and Close — Back absent on the
    // first page, and the summon page's answer button standing.
    // The opener stacks the wizard over the Settings it was
    // pressed in (onboarding-popup spec, R5).
    let config = DropTermConfig {
        onboarding_dismissed: true,
        ..DropTermConfig::default()
    };
    let (rig, _) = wizard_rig(cx, config);
    let mut settings = settings_rig_over(
        &rig.shell,
        cx,
        dropterm::core::settings::SettingsPage::Advanced,
    );
    click_selector(&mut settings, "settings-run-setup-again");
    settings.update(|_, cx| {
        let read = rig.shell.read(cx);
        assert!(read.settings.open, "Settings stays open beneath the wizard");
        assert!(
            read.wizard_view().is_some(),
            "the opener recorded the wizard over Settings"
        );
    });
    for (part, renders) in [
        ("onboarding-close", true),
        ("onboarding-forward", true),
        ("onboarding-back", false),
        ("onboarding-set-key", true),
    ] {
        assert_eq!(
            settings.debug_bounds(part).is_some(),
            renders,
            "{part}, over the settled page"
        );
    }
}

/// The boot's consultation under cheap facts that settle it: no
/// look for a thread to run, no window action, nothing written.
fn assert_boot_settled_without_a_look(cx: &mut gpui::TestAppContext, mode: Verdict, asked: bool) {
    let (rig, cx) = ask_rig(cx, mode, asked, false, Seen::State(2), Some(true));
    assert!(
        rig.next_look(cx, LookPurpose::Boot).is_none(),
        "the cheap facts settle the boot"
    );

    cx.update(|_window, cx| start_shell_extension_look(cx, &rig.shell, LookPurpose::Boot));

    assert!(!rig.queues_the_offer(cx), "no offer is queued");
    assert_eq!(rig.asked_in_the_store(), None, "nothing is written");
}

#[gpui::test]
fn extension_ask_an_x11_boot_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
    assert_boot_settled_without_a_look(cx, Verdict::X11Window, false);
}

#[gpui::test]
fn extension_ask_a_layer_shell_boot_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
    assert_boot_settled_without_a_look(cx, Verdict::LayerShell, false);
}

#[gpui::test]
fn extension_ask_an_asked_key_never_looks_at_the_shell(cx: &mut gpui::TestAppContext) {
    assert_boot_settled_without_a_look(cx, Verdict::PlainWindow, true);
}

#[gpui::test]
fn extension_page_an_unanswered_summon_page_still_looks_at_the_shell(
    cx: &mut gpui::TestAppContext,
) {
    // The guide gate is gone (onboarding-extension R3): the summon
    // page's flag no longer decides whether the Shell is asked.
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    assert!(
        rig.next_look(cx, LookPurpose::Boot).is_some(),
        "an unanswered summon page still consults the Shell"
    );
}

#[gpui::test]
fn extension_page_no_boot_opens_a_standalone_ask(cx: &mut gpui::TestAppContext) {
    // R1: the wizard is the only surface that asks. The boot's
    // offer, with no wizard standing, is the page's offer — the
    // action opens the wizard on it, never a second ask of its
    // own.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    rig.next_look(&mut terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();

    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the boot queues the page's offer");
    assert!(
        matches!(action, Action::OfferExtensionPage),
        "the boot offers the page, never the old ask"
    );

    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the offer opens the wizard, the one surface that asks"
        );
    });
    assert_eq!(rig.asked_in_the_store(), None, "the offer writes nothing");
    assert_eq!(rig.switched_on(), Vec::<String>::new());
}

#[gpui::test]
fn extension_ask_a_shell_that_did_not_answer_skips_the_ask(cx: &mut gpui::TestAppContext) {
    let (rig, cx) = ask_rig(cx, Verdict::PlainWindow, false, false, Seen::Absent, None);
    rig.next_look(cx, LookPurpose::Boot)
        .expect("the boot asks the Shell")();

    assert!(!rig.queues_the_offer(cx), "no Shell, no offer");
    assert_eq!(rig.asked_in_the_store(), None, "and nothing is set");
}

#[gpui::test]
fn extension_ask_an_unscanned_extension_skips_the_offer(cx: &mut gpui::TestAppContext) {
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::Unscanned,
        None,
    );
    rig.next_look(cx, LookPurpose::Boot)
        .expect("the boot asks the Shell")();

    assert!(
        !rig.queues_the_offer(cx),
        "an unscanned extension offers no page"
    );
    assert_eq!(rig.asked_in_the_store(), None, "and nothing is set");
}

#[gpui::test]
fn extension_ask_an_active_extension_retires_the_key_without_asking(cx: &mut gpui::TestAppContext) {
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(1),
        Some(true),
    );
    rig.next_look(cx, LookPurpose::Boot)
        .expect("the boot asks the Shell")();

    assert!(
        !rig.queues_the_offer(cx),
        "an extension that is on is not offered the page"
    );
    assert_eq!(rig.asked_in_the_store(), Some(true), "but the key is set");
}

#[gpui::test]
fn extension_page_the_action_opens_the_wizard_at_app_level(cx: &mut gpui::TestAppContext) {
    // The boot's open arm (R6): the summon page settled on an
    // earlier run, so the extension page is the landing. The flow
    // is the production one — the look runs, the drain records the
    // Shell's word and queues the action, the tick applies it.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        true,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    rig.next_look(&mut terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();
    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the boot queues the page's offer");

    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();

    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the action opens the wizard at App level"
        );
    });
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the wizard opened on the extension page"
    );
}

#[gpui::test]
fn extension_page_run_setup_again_starts_a_look_and_its_offer_joins_the_wizard(
    cx: &mut gpui::TestAppContext,
) {
    // R7: the replay open starts a look of its own. The pin holds
    // that look mid-flight and reads its purpose off the answer it
    // lands, so the auto-start itself is pinned — not a look the
    // test armed by hand. The flag is set here and the Shell says
    // off (PE1), and the offer joins the standing wizard under the
    // cursor rule (behind the summon page, where the cursor
    // stands).
    const LOOK_TEST_TIMEOUT: Duration = Duration::from_secs(30);
    let (rig, cx) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        false,
        Seen::State(2),
        Some(true),
    );
    rig.hold_the_next_look();
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard opens over the shell"
        );
    });

    rig.started_look(LOOK_TEST_TIMEOUT)
        .expect("the replay open started a look");
    rig.release_the_held_look((Seen::State(2), Some(true)));
    // The decision lands on the shell's own channel; reading it
    // here, bounded, is deterministic where pumping would race the
    // look's thread. The drain's (replay, wizard standing) →
    // offer mapping pumps for real in the sibling pin
    // (`…_run_setup_again_shows_the_page_after_a_skip`).
    let (purpose, _decision) = terminal.update(|_window, cx| {
        rig.shell.update(cx, |shell, _| {
            shell
                .extension_page_decisions
                .recv_timeout(LOOK_TEST_TIMEOUT)
                .expect("the held look's answer landed")
        })
    });
    assert_eq!(purpose, LookPurpose::Replay);

    terminal.update(|_window, cx| apply_action(cx, &rig.shell, Action::OfferExtensionPage));
    terminal.run_until_parked();

    // The page joined behind the cursor; Skip brings the wizard to
    // it.
    click_selector(&mut terminal, "onboarding-forward");
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the joined page stands after the summon page"
    );
    assert_eq!(rig.switched_on(), Vec::<String>::new());
}

#[gpui::test]
fn extension_page_the_summon_only_opener_starts_no_look(cx: &mut gpui::TestAppContext) {
    // R7's other half: "Set up the summon key…" never consults the
    // Shell. No look is started at the open, so nothing ever
    // signals.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::SummonKey);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the summon page alone opens over the shell"
        );
    });
    terminal.run_until_parked();

    assert!(
        rig.started_look(Duration::from_secs(1)).is_err(),
        "the summon-only open starts no look"
    );
}

#[gpui::test]
fn a_replay_look_whose_wizard_is_gone_opens_nothing(cx: &mut gpui::TestAppContext) {
    // R6, assumption 2: a closed wizard does not reopen by itself.
    // Only the boot's look may open one. Gone is the shell's own
    // read: it holds no wizard.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
    });
    terminal.run_until_parked();
    click_selector(&mut terminal, "onboarding-close");
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_none(),
            "arranged: the wizard is gone, the shell holds no wizard"
        );
    });

    rig.next_look(&mut terminal, LookPurpose::Replay)
        .expect("the replay look is armed")();
    assert!(
        rig.queued_extension_action(&mut terminal).is_none(),
        "the replay look's answer queues nothing for a wizard that is gone"
    );
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_none(),
            "nothing opens: the shell still holds no wizard"
        );
    });
}

#[gpui::test]
fn extension_page_run_setup_again_shows_the_page_after_a_skip(cx: &mut gpui::TestAppContext) {
    // OE-w2, headless: the flag is true and the Shell says off, so
    // the replay look runs (PE1) and its offer joins the page as
    // settled — Skip on the summon page meets it, and Turn on
    // renders there.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        true,
        true,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard opens over the shell"
        );
    });

    rig.next_look(&mut terminal, LookPurpose::Replay)
        .expect("the replay look consults the Shell despite the flag")();
    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the offer is queued for the standing wizard");
    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();

    click_selector(&mut terminal, "onboarding-forward");
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the page shows as settled after a Skip"
    );
    // Settled earlier: skipping it writes nothing — an open page's
    // Skip would write the flag, so an untouched store is the
    // settled join's evidence.
    click_selector(&mut terminal, "onboarding-forward");
    assert_eq!(
        rig.asked_in_the_store(),
        None,
        "the page joined settled, so its Skip wrote nothing"
    );
}

#[gpui::test]
fn extension_page_a_replay_look_retires_as_the_boots_does(cx: &mut gpui::TestAppContext) {
    // The Shell says the extension is already on: the replay look's
    // Retire writes the flag as the boot's does (R5).
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(1),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay);
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard opens over the shell"
        );
    });
    terminal.run_until_parked();

    rig.next_look(&mut terminal, LookPurpose::Replay)
        .expect("the replay look consults the Shell")();
    terminal.update(|_window, cx| rig.shell.update(cx, Shell::pump));
    terminal.run_until_parked();

    assert_eq!(
        rig.asked_in_the_store(),
        Some(true),
        "the replay look's retire wrote the key"
    );
}

#[gpui::test]
fn an_offer_reaches_a_standing_wizard_and_the_page_joins_in_place(cx: &mut gpui::TestAppContext) {
    // R6: the answer that lands while the wizard stands joins the
    // page into that session and opens no second wizard: the
    // record still names the same view. The wizard stands on the
    // final page, so the joined page shows — from the summon page
    // the same offer joins ahead of the cursor without moving it
    // (the model's pin).
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun);
    });
    terminal.run_until_parked();
    // Skip through the walk's three question pages, so the wizard
    // stands on the final page when the answer lands: once a later
    // question page is current the offer inserts nothing (the
    // model's pin), and the page would wait for a later cold start.
    for _ in 0..3 {
        click_selector(&mut terminal, "onboarding-forward");
    }
    let before = terminal.update(|_, cx| standing_wizard_id(&rig.shell, cx));

    rig.next_look(&mut terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();
    let action = rig
        .queued_extension_action(&mut terminal)
        .expect("the offer is queued for the standing wizard");
    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();

    assert_eq!(
        terminal.update(|_, cx| standing_wizard_id(&rig.shell, cx)),
        before,
        "no second wizard opens: the same one stands"
    );
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page shows in the standing wizard"
    );
}

/// The standing wizard's entity id, `None` while none stands: the
/// one-wizard pins compare ids.
fn standing_wizard_id(shell: &Entity<Shell>, cx: &App) -> Option<gpui::EntityId> {
    shell.read(cx).wizard_view().map(|view| view.entity_id())
}

/// Every Rust source under `dir`, recursively, in a stable order.
fn rust_sources_under(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the source tree reads") {
        let path = entry.expect("a source entry").path();
        if path.is_dir() {
            rust_sources_under(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    found.sort();
}

/// No window-close watcher remains (onboarding-popup spec, POP8):
/// the wizard was the last view the shell tracked that owned a
/// window, and it is a popup now, so nothing registers the App's
/// single-subscriber close slot. A tripwire on the whole source
/// tree, the `the_nav_click_writes_nothing` shape. The two names
/// are spelled in two parts here, so the gate never finds itself.
#[test]
fn the_app_has_no_window_close_watcher() {
    let names = [
        ["on_window_", "closed"].concat(),
        ["register_settings_close_", "watcher"].concat(),
    ];
    let mut sources = Vec::new();
    rust_sources_under(
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
        &mut sources,
    );
    let naming: Vec<String> = sources
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            let hits: Vec<&str> = names
                .iter()
                .filter(|name| text.contains(*name))
                .map(String::as_str)
                .collect();
            (!hits.is_empty()).then(|| format!("{} names {}", path.display(), hits.join(" and ")))
        })
        .collect();
    assert!(
        naming.is_empty(),
        "dropterm/src must register no window-close watcher:\n{}",
        naming.join("\n")
    );
}

#[gpui::test]
fn one_wizard_stands_a_settings_opener_replaces_the_standing_one(cx: &mut gpui::TestAppContext) {
    // PE2: a second opener closes the standing wizard before
    // opening its own; one wizard stands, and the record names it.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    let first = terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    let second = terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::Replay)
    });
    terminal.run_until_parked();

    assert_ne!(
        first.entity_id(),
        second.entity_id(),
        "the second opener opens its own"
    );
    terminal.update(|_, cx| {
        assert_eq!(
            standing_wizard_id(&rig.shell, cx),
            Some(second.entity_id()),
            "one wizard stands, and the record names the standing one"
        );
    });
}

#[gpui::test]
fn closing_the_wizard_clears_the_record(cx: &mut gpui::TestAppContext) {
    // PE2: the record clears through the one close, so the drain
    // never offers to a wizard that is gone.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_some(),
            "the wizard stands"
        );
    });

    click_selector(&mut terminal, "onboarding-header-close");
    terminal.run_until_parked();

    terminal.update(|_, cx| {
        assert!(
            rig.shell.read(cx).wizard_view().is_none(),
            "the record cleared"
        );
    });
}

/// Opens the wizard on the summon page, skips the summon,
/// suggestions, and plugins pages, and joins the extension page
/// into the standing wizard the way a Shell answer lands: the
/// answer lands on the final page, which joins the page before it
/// and shows it (extension criterion 7's first sentence; once a
/// later question page is current the offer inserts nothing — the
/// model's pin — so the walk must stand at the tail when it
/// lands). The wizard stands on the extension page in `terminal`'s
/// window when this answers.
fn wizard_with_the_extension_page(rig: &AskRig, terminal: &mut gpui::VisualTestContext) {
    terminal.update(|_, cx| {
        crate::onboarding::open_onboarding(cx, &rig.shell, crate::onboarding::Origin::FirstRun)
    });
    terminal.run_until_parked();
    for _ in 0..3 {
        click_selector(terminal, "onboarding-forward");
    }
    rig.next_look(terminal, LookPurpose::Boot)
        .expect("the boot needs the Shell's answer")();
    let action = rig
        .queued_extension_action(terminal)
        .expect("the offer is queued for the standing wizard");
    terminal.update(|_window, cx| apply_action(cx, &rig.shell, action));
    terminal.run_until_parked();
    // The wizard stands on the final page, so the joined page
    // shows.
    assert!(
        terminal
            .debug_bounds("onboarding-extension-turn-on")
            .is_some(),
        "the extension page stands"
    );
}

#[gpui::test]
fn extension_page_turn_on_writes_the_key_and_switches_the_extension_on(
    cx: &mut gpui::TestAppContext,
) {
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    wizard_with_the_extension_page(&rig, &mut terminal);

    click_selector(&mut terminal, "onboarding-extension-turn-on");

    assert_eq!(rig.asked_in_the_store(), Some(true), "the key is true");
    assert_eq!(
        rig.switched_on(),
        vec![dropterm::core::shell_extension::uuid().to_string()],
        "the switch-on ran once, with the uuid"
    );
}

#[gpui::test]
fn extension_page_skip_writes_the_key_and_switches_nothing_on(cx: &mut gpui::TestAppContext) {
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    wizard_with_the_extension_page(&rig, &mut terminal);

    // Skip on the extension page: the footer's forward press
    // settles it and calls nothing.
    click_selector(&mut terminal, "onboarding-forward");

    assert_eq!(rig.asked_in_the_store(), Some(true), "the key is true");
    assert_eq!(
        rig.switched_on(),
        Vec::<String>::new(),
        "nothing is switched on"
    );
}

#[gpui::test]
fn extension_page_the_headers_close_sets_nothing(cx: &mut gpui::TestAppContext) {
    // The header's close is the leave door the compositor's close
    // gesture was for the wizard's window (onboarding-popup spec,
    // R2, R3): the page stays owed, so the close writes no key and
    // switches nothing on — the store's false, if any, is the
    // summon Skip's whole-config write.
    let (rig, _) = ask_rig(
        cx,
        Verdict::PlainWindow,
        false,
        false,
        Seen::State(2),
        Some(true),
    );
    let mut terminal = terminal_window(&rig.shell, cx);
    wizard_with_the_extension_page(&rig, &mut terminal);

    click_selector(&mut terminal, "onboarding-header-close");

    assert_ne!(
        rig.asked_in_the_store(),
        Some(true),
        "the close writes no key — the store's false, if any, is the summon Skip's whole-config write"
    );
    assert_eq!(
        rig.switched_on(),
        Vec::<String>::new(),
        "nothing is switched on"
    );
}

// --- the output channels through the shell (output-channels, OC2) ---

/// The seats the shell's channel store holds, in creation order.
fn output_seats(shell: &Shell) -> Vec<(String, String)> {
    shell
        .output_channels
        .sections()
        .map(|section| (section.plugin.to_owned(), section.name.to_owned()))
        .collect()
}

/// Drain the shell's host the way the pump does until `settled`
/// holds, or the deadline passes (returns whether it held). A
/// channel event has no reply to wait for, so each fixture ends
/// by opening a sentinel channel: the host is serial and the drain
/// reads in arrival order, so once the sentinel stands every
/// earlier event has landed.
fn drain_until(
    cx: &mut gpui::TestAppContext,
    shell: &Entity<Shell>,
    mut settled: impl FnMut(&Shell) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let held = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                settled(shell)
            })
        });
        if held || Instant::now() >= deadline {
            return held;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A Shell over a plugins dir holding the given plugins — each an
/// (id, script) pair, the script the port line plus its body —
/// with the host's first work item sent: the loads run on the
/// host's own thread from here, in id order. The plugins dir comes
/// back for the pins that edit it.
fn shell_over_output_plugins(
    plugins: &[(&str, &str)],
    cx: &mut gpui::TestAppContext,
) -> (Entity<Shell>, std::path::PathBuf) {
    let dir = ScratchDir::new("output-channels");
    let root = dir.0.join("plugins");
    for (id, script) in plugins {
        std::fs::create_dir_all(root.join(id)).expect("the plugin dir");
        std::fs::write(
            root.join(id).join("plugin.lua"),
            format!("local d = require('dropterm')\n{script}"),
        )
        .expect("the fixture writes");
    }
    keep_scratch(dir);
    let shell = shell_over_plugins(root.clone(), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    (shell, root)
}

// --- plugin rows in the terminal's menu (context-menu-rows, CM4) ---

use dropterm::core::context_menu::{Item, MenuEntry, MenuSite, Row};

/// A plugins dir with one plugin, `ops`, loaded at startup: it
/// declares the commands `upper` and `lower`, puts `upper` on the
/// menu always and `lower` on it with a selection, and each
/// handler writes the ctx it saw to a channel.
fn menu_plugins(tag: &str) -> std::path::PathBuf {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let ops = root.join("ops");
    std::fs::create_dir_all(&ops).expect("the plugin dir");
    std::fs::write(
        ops.join("plugin.json"),
        r#"{ "activation": ["on_startup"], "commands": [
                { "id": "upper", "description": "Upper case" },
                { "id": "lower", "description": "Lower case" }
            ], "menu": [
                { "label": "Upper case", "command": "upper" },
                { "label": "Lower case", "command": "lower", "when": "selection" }
            ] }"#,
    )
    .expect("the manifest");
    std::fs::write(
            ops.join("plugin.lua"),
            "local d = require('dropterm')\n\
             local function show(p)\n\
             d.output('ctx'):line(tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
             end\n\
             d.command('upper', 'Upper case', show)\n\
             d.command('lower', 'Lower case', show)\n\
             d.output('zz-sentinel')",
        )
        .expect("the script");
    keep_scratch(dir);
    root
}

/// The `(plugin, label)` of every plugin row in a composed menu.
fn menu_plugin_rows(menu: &[MenuEntry]) -> Vec<(String, String)> {
    menu.iter()
        .filter_map(|entry| match entry {
            MenuEntry::Plugin(row) => Some((row.plugin.clone(), row.row.label.clone())),
            MenuEntry::Host(_) => None,
        })
        .collect()
}

/// A site with a selection and nothing else.
fn selected_site() -> MenuSite {
    MenuSite {
        selection: Some("git status".to_owned()),
        ..MenuSite::default()
    }
}

/// A menu row's pick of `ops/upper` over a site with all three
/// values set.
fn upper_pick() -> crate::context_menu::Pick {
    crate::context_menu::Pick::Command(crate::context_menu::CommandPick {
        plugin: "ops".to_owned(),
        command: "upper".to_owned(),
        site: MenuSite {
            selection: Some("git status".to_owned()),
            word: Some("status".to_owned()),
            cwd: Some("/tmp/menu".to_owned()),
        },
    })
}

/// Send the host its first work item, so the thread boots and the
/// startup plugins load.
fn wake_host(cx: &mut App, shell: &Entity<Shell>) {
    shell.update(cx, |shell, _| {
        shell
            .lua_host
            .send(dropterm::core::lua_host::HostCommand::Emit {
                event: "wake".to_owned(),
                payload: serde_json::json!({}),
            });
    });
}

#[gpui::test]
fn the_menu_composes_from_the_live_scan_and_the_configured_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let root = menu_plugins("menu-compose");
    let shell = shell_over_plugins(root.clone(), cx);
    // The shell's own scan fills the live list the menu composes
    // from.
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    let compose = |cx: &mut gpui::TestAppContext, site: &MenuSite| {
        cx.update(|cx| shell.read(cx).menu_entries(site, None))
    };
    // Unset: every row whose `when` holds, around the host rows.
    let (menu, undeclared) = compose(cx, &MenuSite::default());
    assert!(undeclared.is_empty(), "{undeclared:?}");
    assert_eq!(
        menu_plugin_rows(&menu),
        [("ops".to_owned(), "Upper case".to_owned())]
    );
    assert!(
        matches!(menu.first(), Some(MenuEntry::Host(Row::Item(Item::NewTab)))),
        "the host rows lead: {menu:?}"
    );
    assert!(
        matches!(menu.last(), Some(MenuEntry::Host(Row::Item(Item::Quit)))),
        "Quit stays last: {menu:?}"
    );
    let settings = menu.len() - 2;
    assert!(
        matches!(menu[settings], MenuEntry::Host(Row::Item(Item::Settings))),
        "Settings stays just above Quit: {menu:?}"
    );
    let (menu, undeclared) = compose(cx, &selected_site());
    assert!(undeclared.is_empty(), "{undeclared:?}");
    assert_eq!(
        menu_plugin_rows(&menu),
        [
            ("ops".to_owned(), "Upper case".to_owned()),
            ("ops".to_owned(), "Lower case".to_owned())
        ]
    );
    // Set: the list's order, exactly.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.context_menu_rows = Some(vec![
                "ops/lower".to_owned(),
                "ops/upper".to_owned(),
                "ghost/x".to_owned(),
            ]);
        });
    });
    let (menu, undeclared) = compose(cx, &selected_site());
    assert_eq!(
        menu_plugin_rows(&menu),
        [
            ("ops".to_owned(), "Lower case".to_owned()),
            ("ops".to_owned(), "Upper case".to_owned())
        ]
    );
    assert_eq!(undeclared, ["ghost/x".to_owned()]);
    // A listed row whose `when` does not hold is absent, and its
    // address is not one "nothing declares".
    let (menu, undeclared) = compose(cx, &MenuSite::default());
    assert_eq!(
        menu_plugin_rows(&menu),
        [("ops".to_owned(), "Upper case".to_owned())]
    );
    assert_eq!(undeclared, ["ghost/x".to_owned()]);
    // A rescan over a manifest that stopped declaring a listed
    // address leaves the address in the second item.
    cx.update(|cx| {
        std::fs::write(
            root.join("ops").join("plugin.json"),
            r#"{ "activation": ["on_startup"], "commands": [
                    { "id": "upper", "description": "Upper case" }
                ], "menu": [ { "label": "Upper case", "command": "upper" } ] }"#,
        )
        .expect("the manifest without the lower row");
        shell.update(cx, Shell::rescan_manifests);
    });
    let (menu, undeclared) = compose(cx, &selected_site());
    assert_eq!(
        menu_plugin_rows(&menu),
        [("ops".to_owned(), "Upper case".to_owned())]
    );
    assert_eq!(undeclared, ["ops/lower".to_owned(), "ghost/x".to_owned()]);
}

#[gpui::test]
fn a_menu_row_pick_reaches_the_host_with_its_site(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let root = menu_plugins("menu-pick");
    let (shell, _signals, tab, cx) = shell_with_standing_panel(cx);
    // The one-tab shell over a live host, `shell_over_plugins`'
    // own: the dormant host the scaffold builds is swapped out.
    cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            shell.lua_host = dropterm::core::lua_host::LuaHost::new(root);
        });
    });
    cx.update(|_window, cx| {
        wake_host(cx, &shell);
    });
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.context_menu_pick(upper_pick(), window, cx);
        });
    });
    let landed =
        |shell: &Shell| output_lines(shell, "ops", "ctx").is_some_and(|lines| lines.len() == 1);
    assert!(
        drain_until(cx, &shell, landed),
        "the pick's run lands one line on the live host"
    );
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_lines(shell, "ops", "ctx"),
            Some(vec![format!("{}|git status|status|/tmp/menu", tab.0)]),
            "the handler saw the pick's site beside the active tab"
        );
    });
}

#[gpui::test]
fn a_menu_row_pick_with_no_tab_is_dropped(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let root = menu_plugins("menu-pick-no-tab");
    let shell = shell_over_plugins(root, cx);
    let cx = cx.add_empty_window();
    cx.update(|_window, cx| {
        wake_host(cx, &shell);
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the host is up and the plugin loaded"
    );
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.context_menu_pick(upper_pick(), window, cx);
        });
    });
    // A bounded quiet window: nothing lands.
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        cx.update(|_window, cx| shell.update(cx, Shell::drain_lua_host));
        std::thread::sleep(Duration::from_millis(20));
    }
    cx.update(|_window, cx| {
        assert_eq!(
            output_lines(shell.read(cx), "ops", "ctx"),
            None,
            "a paneless session hands the pick to nobody"
        );
    });
}

// --- plugin rows on a tab's own menu (plugin-tab-menu, PTM-3) ---

/// A plugins dir with one plugin, `ops`, loaded at startup: it
/// declares the command `pin-this`, puts it on a tab's menu, and the
/// handler writes the ctx it ran with to a channel: its keys sorted,
/// then the tab.
fn tab_menu_plugins(tag: &str) -> std::path::PathBuf {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let ops = root.join("ops");
    std::fs::create_dir_all(&ops).expect("the plugin dir");
    std::fs::write(
        ops.join("plugin.json"),
        r#"{ "activation": ["on_startup"], "commands": [
                { "id": "pin-this", "description": "Pin or unpin" }
            ], "tab-menu": [
                { "label": "Pin or unpin", "command": "pin-this" }
            ] }"#,
    )
    .expect("the manifest");
    std::fs::write(
        ops.join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.command('pin-this', 'Pin or unpin', function(p)\n\
             local names = {}\n\
             for key in pairs(p) do names[#names + 1] = key end\n\
             table.sort(names)\n\
             d.output('ctx'):line(table.concat(names, ',') .. '|' .. tostring(p.tab))\n\
             end)\n\
             d.output('zz-sentinel')",
    )
    .expect("the script");
    keep_scratch(dir);
    root
}

/// A pick on a plugin's tab-menu row (plugin-tab-menu spec) runs
/// the command on the tab the menu opened on, the inactive one, and
/// activates nothing: the handler's ctx is `settings` and `tab`, the
/// clicked tab's id, and the active tab stands.
#[gpui::test]
fn a_tab_menu_pick_runs_its_command_on_the_clicked_tab_and_activates_it_not(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let root = tab_menu_plugins("tab-menu-pick");
    let shell = shell_over_plugins(root, cx);
    let cx = cx.add_empty_window();
    // Two tab records: the menu opens on the first, and the second
    // is the active tab, since a spawn activates the tab it adds.
    let (clicked, active) = cx.update(|_window, cx| {
        shell.update(cx, |shell, _| {
            (shell.tabs.spawn(false), shell.tabs.spawn(false))
        })
    });
    cx.update(|_window, cx| wake_host(cx, &shell));
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the host is up and the plugin loaded"
    );
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.tab_menu_pick(
                clicked,
                tab_bar::TabMenuPick::Command("pin-this".to_owned()),
                window,
                cx,
            );
        });
    });
    let landed =
        |shell: &Shell| output_lines(shell, "ops", "ctx").is_some_and(|lines| lines.len() == 1);
    assert!(
        drain_until(cx, &shell, landed),
        "the pick's run lands one line on the live host"
    );
    cx.update(|_window, cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_lines(shell, "ops", "ctx"),
            Some(vec![format!("settings,tab|{}", clicked.0)]),
            "the handler ran on the clicked tab with a chord run's ctx"
        );
        assert_eq!(
            shell.tabs.active_id(),
            Some(active),
            "the pick activates nothing"
        );
    });
}

/// Each tab's plugin rows are its own: the shell composes them under
/// that tab's plugin scope, so a tab whose profile leaves the
/// declaring plugin out has none (plugin-tab-menu spec).
#[gpui::test]
fn each_tab_s_plugin_rows_compose_under_that_tab_s_own_scope(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("tab-menu-rows");
    let ops = dir.0.join("plugins").join("ops");
    std::fs::create_dir_all(&ops).expect("the plugin dir");
    std::fs::write(
        ops.join("plugin.json"),
        r#"{ "commands": [
                { "id": "pin-this", "description": "Pin" }
            ], "tab-menu": [
                { "label": "Pin or unpin", "command": "pin-this" }
            ] }"#,
    )
    .expect("the manifest");
    let shell = shell_over_plugins(dir.0.join("plugins"), cx);
    keep_scratch(dir);
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    // Three tabs: the first under a profile that lets only `ops`
    // reach its tabs, the second plain, the third under one that
    // lets only `nvim`.
    let ids = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![
                plugin_profile("ssh", "ssh web-prod", &["ops"]),
                plugin_profile("web", "htop", &["nvim"]),
            ];
            [Some("ssh"), None, Some("web")].map(|profile| {
                let id = shell.tabs.spawn(false);
                shell
                    .tabs
                    .note_spawn_facts(id, profile.map(str::to_owned), false);
                id
            })
        })
    });
    let rows = cx.update(|cx| shell.read(cx).tab_plugin_rows());
    let row = || {
        vec![dropterm::core::context_menu::PluginTabMenuRow {
            plugin: "ops".to_owned(),
            row: dropterm::core::plugins_manifest::DeclaredTabMenuRow {
                label: "Pin or unpin".to_owned(),
                command: "pin-this".to_owned(),
            },
        }]
    };
    assert_eq!(
        rows.get(&ids[0]),
        Some(&row()),
        "the `ssh` profile lists `ops`"
    );
    assert_eq!(
        rows.get(&ids[1]),
        Some(&row()),
        "a plain tab reaches every plugin"
    );
    assert_eq!(
        rows.get(&ids[2]),
        None,
        "the `web` profile leaves `ops` out, so its tab shows no row"
    );
}

/// The sentinel every channel fixture opens last.
const OUTPUT_SENTINEL: &str = "zz-sentinel";

fn sentinel_stands(shell: &Shell) -> bool {
    output_seats(shell)
        .iter()
        .any(|(_, name)| name == OUTPUT_SENTINEL)
}

#[gpui::test]
fn the_drain_gives_a_channel_one_seat_however_often_the_script_reaches_for_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.output('build')\n\
                 d.output('build')\n\
                 d.output('deploy')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the sentinel's open lands once the load ran"
    );
    cx.update(|cx| {
            let shell = shell.read(cx);
            assert_eq!(
                output_seats(shell),
                vec![
                    ("toolkit".to_owned(), "build".to_owned()),
                    ("toolkit".to_owned(), "deploy".to_owned()),
                    ("toolkit".to_owned(), OUTPUT_SENTINEL.to_owned())
                ],
                "one seat per channel the script reached for, in creation order"
            );
            assert!(
                !shell.config.panel_rail_enabled,
                "the rail's gate stands off by default: the seats are the host's whatever the rail shows"
            );
        });
}

/// The open's one log line rides the first creation only.
#[gpui::test]
fn an_open_costs_its_creation_line_only_on_the_first_creation(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("output-open-lines");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            // The gate stands on: the lines an open costs here are
            // the creation's alone — the gate-off notice has its
            // own pin.
            shell.config.panel_rail_enabled = true;
            assert_eq!(
                shell.open_output_channel("toolkit", "build", None),
                vec!["dropterm: plugins: output channel 'build' opened by 'toolkit'".to_owned()],
                "the first open says so"
            );
            assert!(
                shell
                    .open_output_channel("toolkit", "build", None)
                    .is_empty(),
                "a standing seat costs no second line"
            );
            assert_eq!(
                shell.open_output_channel("toolkit", "deploy", None).len(),
                1,
                "another channel is another creation"
            );
        });
    });
}

/// One channel's lines as the store holds them — `None` when no
/// such channel stands.
fn output_lines(shell: &Shell, plugin: &str, name: &str) -> Option<Vec<String>> {
    shell
        .output_channels
        .sections()
        .find(|section| section.plugin == plugin && section.name == name)
        .map(|section| section.lines.to_vec())
}

/// Lines and clears cross the drain into the store, under the
/// identities fixed at the open — the docs' first example, a
/// second handle, a number, and a cleared channel that writes on.
#[gpui::test]
fn lines_and_clears_reach_the_channel_store_through_the_drain(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "local build = d.output('build')\n\
                 build:line('compile started')\n\
                 build:line('compile done in 12.4s')\n\
                 d.output('build'):line('via a second handle')\n\
                 local deploy = d.output('deploy')\n\
                 deploy:line(42)\n\
                 deploy:clear()\n\
                 deploy:line('after the clear')\n\
                 local cleared = d.output('cleared')\n\
                 cleared:line('goes away')\n\
                 cleared:clear()\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the sentinel's open lands once the load ran"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_seats(shell),
            vec![
                ("toolkit".to_owned(), "build".to_owned()),
                ("toolkit".to_owned(), "deploy".to_owned()),
                ("toolkit".to_owned(), "cleared".to_owned()),
                ("toolkit".to_owned(), OUTPUT_SENTINEL.to_owned())
            ],
            "one seat per channel, however many handles reached for it"
        );
        assert_eq!(
            output_lines(shell, "toolkit", "build"),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned(),
                "via a second handle".to_owned()
            ]),
            "a second handle writes into the same channel"
        );
        assert_eq!(
            output_lines(shell, "toolkit", "deploy"),
            Some(vec!["after the clear".to_owned()]),
            "the clear emptied the channel — the 42 is gone — and the seat took a line again"
        );
        assert_eq!(
            output_lines(shell, "toolkit", "cleared"),
            Some(Vec::new()),
            "clear empties; the seat stands"
        );
        assert!(
            !shell.config.panel_rail_enabled,
            "the rail's gate stands off: the lines accumulate host-side anyway"
        );
    });
}

// --- the rail's channel sections (output-channels, OC3) ---

/// A window root that paints one Shell's rail column around an
/// empty column — the rail's headless render proof, since a real
/// Shell render needs a live pane and every pane carries a PTY
/// reader thread. The root and the column carry the selectors the
/// pins read the column's bounds from.
struct RailProbe {
    shell: Entity<Shell>,
    /// Whether the floating Panels paint over the rail, the way
    /// `Shell::render` composes them (panel-float).
    floating: bool,
}

impl gpui::Render for RailProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let column = div()
            .size_full()
            .debug_selector(|| "probe-column".to_string());
        let bounds = window.bounds();
        let with_floating = self.floating;
        let rail_column = self.shell.update(cx, |shell, cx| {
            // The shell's own head step (panel-controls): the
            // fields follow the content before the rail paints.
            shell.mount_panel_fields(window, cx);
            let column = shell.rail_column(column, cx);
            if !with_floating {
                return column;
            }
            // `Shell::render` stamps the surface before its tail
            // composes; the probe stamps it the same way.
            shell.last_bounds = Some(bounds);
            shell.floating_overlay(column, cx)
        });
        div()
            .size_full()
            .debug_selector(|| "probe-root".to_string())
            .child(rail_column)
    }
}

/// Paint the probe window once, so the selectors' bounds are the
/// frame's.
fn draw_a_frame(visual: &mut gpui::VisualTestContext) {
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// Open a probe window over the shell and paint one frame.
fn draw_rail_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe(shell, cx, false)
}

/// The rail's probe with the floating Panels over it (panel-float).
fn draw_float_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe(shell, cx, true)
}

fn draw_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    floating: bool,
) -> gpui::VisualTestContext {
    let probe = cx.update(|cx| {
        cx.new(|_| RailProbe {
            shell: shell.clone(),
            floating,
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |_window, _cx| probe.clone(),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    visual
}

/// A Shell over one plugin that docks a view and opens a channel
/// of two lines, drained until both stand — the rail's two tenants
/// for the render pins.
fn shell_with_a_view_and_a_channel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 build:line('compile done in 12.4s')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    // The view's content comes from the host's ask, which the
    // paneless shell has no pump to send: the registry's report
    // arms the boot ask, and this is the tick that sends it.
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "tasks")
        }),
        "the view's answer lands"
    );
    shell
}

/// A Shell over one plugin that docks a view on each rail and
/// opens two channels, nothing drained: the registry's report has
/// not reached the shell yet (left-rail spec).
fn shell_over_views_on_each_rail(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 d.panel_view('notes', { container = 'left-rail', title = 'Notes' }, function()\n\
                 return { rows = { { text = 'water the plant' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    shell
}

/// The same shell, drained until all stand - the registry carrying
/// both rails for the render pins (left-rail spec).
fn shell_with_a_view_on_each_rail(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let shell = shell_over_views_on_each_rail(cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "notes")
        }),
        "the registry's report lands, the left view on it"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "notes")
        }),
        "the left view's answer lands"
    );
    shell
}

/// A left-seated view lays nothing on the right rail (left-rail
/// spec): with the right gate on, the right rail paints its own
/// view and its channels alone, right of the column, while the
/// left view keeps its seat and its content.
#[gpui::test]
fn a_left_seated_view_lays_nothing_on_the_right_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let rail_left = column.origin.x + column.size.width;
    for selector in ["panel-view-tasks", "output-channel-build"] {
        let section = visual
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted in the right rail"));
        assert!(
            section.origin.x >= rail_left,
            "{selector} stands in the right rail: {section:?} {column:?}"
        );
    }
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "the left view paints nowhere on the right rail"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell
                .panel_views
                .iter()
                .any(|view| view.id == "notes" && view.container == "left-rail"),
            "the left view keeps its seat: {:?}",
            shell.panel_views
        );
        assert!(
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "notes"),
            "the left view keeps its content"
        );
    });
}

// --- the left rail stands (left-rail spec) ---

/// Each rail lays at exactly its container's width: with the right
/// rail alone the column is the root's width less 280, and with the
/// left rail on the rail is 280 px from the root's left edge and
/// the column takes the rest. Both are `flex_none()`, so the flex
/// row shrinks neither under the width the docs promise. The
/// measurement of the width finding, read first on the right rail,
/// the one that laid narrower.
#[gpui::test]
fn each_rail_lays_at_its_container_s_width(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        column.origin.x, root.origin.x,
        "no left rail: the column begins at the root's left edge: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(280.),
        "with the right rail alone the column is the root's width less 280: {column:?} in {root:?}"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = false;
            shell.config.left_rail_enabled = true;
        });
    });
    draw_a_frame(&mut visual);
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        left.origin.x, root.origin.x,
        "the left rail begins at the root's left edge: {left:?} in {root:?}"
    );
    assert_eq!(
        left.size.width,
        px(280.),
        "the left rail lays at its container's width: {left:?}"
    );
    assert_eq!(
        column.origin.x,
        root.origin.x + px(280.),
        "the column begins at the standing left rail's width: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(280.),
        "and takes the rest: {column:?}"
    );
}

/// With the left rail on and the right gate off, the column stands
/// right of the rail, the left view paints inside it, and no
/// channel paints there.
#[gpui::test]
fn with_the_left_rail_on_the_column_stands_right_of_the_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        left.origin.x, root.origin.x,
        "the rail at the root's left edge"
    );
    assert_eq!(left.size.width, px(280.), "280 px wide: {left:?}");
    assert_eq!(
        column.origin.x,
        root.origin.x + px(280.),
        "the column begins 280 px into the root: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(280.),
        "and is the root's width less 280: {column:?}"
    );
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("the left view painted");
    assert!(
        inside(notes, left),
        "the left view paints inside the left rail: {notes:?} in {left:?}"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_none(),
        "the right gate is off: the right view paints nowhere"
    );
    for selector in ["output-channel-build", "output-channel-zz-sentinel"] {
        assert!(
            visual.debug_bounds(selector).is_none(),
            "no channel paints on the left rail: {selector}"
        );
    }
}

/// With both gates on, both rails stand and the column sits between
/// them: `notes` left of it, `tasks` and its channel right of it.
#[gpui::test]
fn with_both_rails_on_the_column_stands_between_them(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(left.size.width, px(280.), "the left rail: {left:?}");
    assert_eq!(
        column.origin.x,
        root.origin.x + px(280.),
        "the column begins after the left rail: {column:?}"
    );
    assert_eq!(
        column.size.width,
        root.size.width - px(560.),
        "the root's width less 280 at each end: {column:?}"
    );
    let column_right = column.origin.x + column.size.width;
    assert_eq!(
        root.origin.x + root.size.width - column_right,
        px(280.),
        "the right rail lays at 280 too"
    );
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("the left view painted");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the right view painted");
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the channel painted");
    assert!(
        notes.origin.x + notes.size.width <= column.origin.x,
        "notes stands left of the column: {notes:?} {column:?}"
    );
    for (selector, bounds) in [("panel-view-tasks", tasks), ("output-channel-build", build)] {
        assert!(
            bounds.origin.x >= column_right,
            "{selector} stands right of the column: {bounds:?} {column:?}"
        );
    }
}

/// With the right rail alone the tree is what it was before the
/// left rail: the column at the root's left edge, both sections
/// right of it and the channel below the view, and the left view
/// nowhere. The regression guard.
#[gpui::test]
fn with_the_right_rail_alone_the_tree_is_today_s(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let view = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let channel = visual
        .debug_bounds("output-channel-build")
        .expect("the channel section painted");
    assert_eq!(column.origin.x, root.origin.x, "no rail left of the column");
    assert!(
        column.size.width < root.size.width,
        "the rail takes its width from the column: {column:?} inside {root:?}"
    );
    let rail_left = column.origin.x + column.size.width;
    assert!(
        view.origin.x >= rail_left && channel.origin.x >= rail_left,
        "both sections stand in the rail, right of the column: {view:?} {channel:?} {column:?}"
    );
    assert!(
        channel.origin.y >= view.origin.y + view.size.height,
        "the channel section lays out below the view section: {channel:?} under {view:?}"
    );
    assert!(
        visual.debug_bounds("panel-rail-left").is_none(),
        "the left gate is off: no left rail"
    );
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "the left view paints nowhere"
    );
}

/// With the left gate off a left view paints nowhere while its
/// seat, its content, and its place in the ask stand; the gate
/// back on paints it again.
#[gpui::test]
fn with_the_left_gate_off_a_left_view_paints_nowhere_and_keeps_its_seat(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut visual = draw_rail_probe(&shell, cx);
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "the gate off: the left view paints nowhere"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell.panel_views.iter().any(|view| view.id == "notes"),
            "its seat stands: {:?}",
            shell.panel_views
        );
        assert!(
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "notes"),
            "its content stands"
        );
        assert!(
            shell.panel_rail.due_views().contains(&"notes".to_owned()),
            "the ask still names it"
        );
    });
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-notes").is_some(),
        "the gate back on paints it again"
    );
}

/// With the left gate off, the left list changes nothing in the
/// composition: a set list under the gate off is the gate-off tree.
#[gpui::test]
fn with_the_left_gate_off_the_left_list_changes_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(column, root, "gate off: the column is the whole root");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = Some(vec!["ghost".to_owned()]);
        });
    });
    draw_a_frame(&mut visual);
    assert_eq!(
        visual.debug_bounds("probe-column"),
        Some(column),
        "the list under the gate off moves nothing"
    );
    assert!(
        visual.debug_bounds("panel-rail-left").is_none(),
        "no left rail"
    );
    assert!(
        visual.debug_bounds("panel-view-notes").is_none(),
        "and no left view"
    );
}

/// A field on the left rail paints there and loses the keyboard
/// with its gate: CTL4's rule one rail over. The field's selector
/// resolves inside the left rail's bounds; the gate switched off
/// between frames leaves no field holding the keyboard; back on,
/// the field and its text return.
#[gpui::test]
fn a_field_on_the_left_rail_paints_and_loses_the_keyboard_with_the_gate(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_seated_view(cx, "left-rail", ASKING_VIEW);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    let mut visual = draw_rail_probe_rooted(&shell, cx);
    let key = field_key();
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    assert!(
        inside(frame, left),
        "the field paints inside the left rail: {frame:?} in {left:?}"
    );
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "the click gives the field the keyboard"
    );

    // The gate off between frames: the left rail leaves.
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-search").is_none(),
        "the left rail left"
    );
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "the keyboard went with the rail"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = true));
    draw_a_frame(&mut visual);
    assert!(section_paints(&mut visual), "the left rail is back");
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some("bra".to_owned()),
            "with its text"
        );
    });
}

/// A view paints exactly when its rail's gate is on and that
/// rail's order names it: each rail's gate and list are its own.
#[gpui::test]
fn view_paints_reads_each_rail_s_gate_and_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    let paints = |cx: &mut gpui::TestAppContext, view: &str| {
        cx.update(|cx| shell.read(cx).view_paints(view))
    };
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
        });
    });
    assert!(
        paints(cx, "notes") && paints(cx, "tasks"),
        "both gates on: both paint"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    assert!(!paints(cx, "notes"), "the left gate off: notes does not");
    assert!(paints(cx, "tasks"), "and tasks does");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.left_rail_sections = Some(Vec::new());
        });
    });
    assert!(!paints(cx, "notes"), "the left list empty: notes does not");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_sections = None;
            shell.config.panel_rail_sections = Some(Vec::new());
        });
    });
    assert!(!paints(cx, "tasks"), "the right list empty: tasks does not");
    assert!(paints(cx, "notes"), "and notes does");
}

/// A Panel standing on the left rail alone reads as paintable
/// behind the left gate (panel-float, the both-rails note): its
/// reveal flashes its member instead of falling back to a float,
/// though the right gate is off.
#[gpui::test]
fn a_summon_reads_a_left_rail_panel_as_paintable_behind_its_own_gate(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = false;
        });
    });
    let decision = cx.update(|cx| {
        let shell = shell.read(cx);
        let panel = shell
            .panels
            .row("toolkit")
            .expect("the auto-Panel stands")
            .clone();
        shell.summon_decision(&panel)
    });
    assert_eq!(
        decision,
        Summon::Flash(vec!["notes".to_owned()]),
        "the left member would paint, so the reveal flashes it"
    );
}

/// A floating window gathers the left rail's members as it does
/// the right's (panel-float, the both-rails note): once the Panel
/// floats, its left view paints in the window and no longer in
/// the left rail.
#[gpui::test]
fn a_floating_window_gathers_the_left_rail_s_members(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
            shell.pop_out("toolkit", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let left = visual
        .debug_bounds("panel-rail-left")
        .expect("the left rail painted");
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("the left member paints in the window");
    assert!(
        !inside(notes, left),
        "and no longer in the left rail: {notes:?} in {left:?}"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_some(),
        "the right member paints in the window, as before"
    );
}

/// The reveal's scroll answers the rail (panel-float, the
/// both-rails note): the first member among the rails' painted
/// children names its rail, the left read first; a rail whose gate
/// is off contributes nothing.
#[gpui::test]
fn reveal_scroll_index_names_the_rail_it_scrolls(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_on_each_rail(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.panel_rail_enabled = true;
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).reveal_scroll_index("toolkit")),
        Some((PanelSeat::LeftRail, 0)),
        "both gates on: the left rail's first member"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.left_rail_enabled = false));
    assert_eq!(
        cx.update(|cx| shell.read(cx).reveal_scroll_index("toolkit")),
        Some((PanelSeat::RightRail, 0)),
        "the left gate off: the right rail's"
    );
}

/// The surface pin (output-channels spec): with the gate on, one
/// registered view and one channel, the channel's section lays
/// out below the view's, both in the rail beside the column.
#[gpui::test]
fn the_channel_section_lays_out_below_the_view_section(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let view = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let channel = visual
        .debug_bounds("output-channel-build")
        .expect("the channel section painted");
    assert!(
        column.size.width < root.size.width,
        "the rail takes its width from the column: {column:?} inside {root:?}"
    );
    let rail_left = column.origin.x + column.size.width;
    assert!(
        view.origin.x >= rail_left && channel.origin.x >= rail_left,
        "both sections stand in the rail, right of the column: {view:?} {channel:?} {column:?}"
    );
    assert!(
        channel.origin.y >= view.origin.y + view.size.height,
        "the channel section lays out below the view section: {channel:?} under {view:?}"
    );
}

/// Each line is one row of plain wrapping text, in order, inside
/// its section: a line longer than the rail is wide wraps to a
/// taller row instead of running past the rail.
#[gpui::test]
fn a_channel_line_wraps_inside_the_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "local wide = d.output('wide')\n\
                 wide:line('short')\n\
                 wide:line(string.rep('w', 300))\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let section = visual
        .debug_bounds("output-channel-wide")
        .expect("the section painted");
    let short = visual
        .debug_bounds("output-line-wide-0")
        .expect("the first line painted");
    let long = visual
        .debug_bounds("output-line-wide-1")
        .expect("the second line painted");
    assert!(
        long.origin.y >= short.origin.y + short.size.height,
        "the lines lay out in order, one row each: {long:?} under {short:?}"
    );
    assert!(
        long.size.height > short.size.height,
        "a line past the rail's width wraps to a taller row: {long:?} vs {short:?}"
    );
    for row in [short, long] {
        assert!(
            row.origin.x >= section.origin.x
                && row.origin.x + row.size.width <= section.origin.x + section.size.width,
            "a row stays inside its section: {row:?} in {section:?}"
        );
    }
}

/// With the gate off (output-channels spec), `rail_column`
/// returns the column unchanged — the early return — so no
/// section paints, while the channels keep accumulating
/// host-side.
#[gpui::test]
fn with_the_rail_off_the_column_passes_through_unchanged(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        column, root,
        "gate off: the column comes back as the whole root"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_none(),
        "no view section paints"
    );
    assert!(
        visual.debug_bounds("output-channel-build").is_none(),
        "no channel section paints"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(!shell.config.panel_rail_enabled, "the gate stands off");
        assert_eq!(
            output_lines(shell, "toolkit", "build"),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned()
            ]),
            "the lines accumulated host-side anyway"
        );
    });
}

// --- the rail's fields (panel-controls, CTL1) ---

/// A view's answer holding two fields between two text rows: the
/// rail's field fixtures, the walk fixture's shape.
const FIELD_VIEW: &str = "return { rows = {\n\
         { field = 'q', placeholder = 'Filter…' },\n\
         { text = 'alpha' },\n\
         { field = 'go', placeholder = 'Jump to a number' },\n\
         { text = 'bravo' },\n\
       } }";

/// A Shell over one plugin whose `search` view answers `view`
/// (the body of its handler), drained until the answer lands in
/// the rail: the registry's report, the ask, the reply.
fn shell_with_a_view(cx: &mut gpui::TestAppContext, view: &str) -> Entity<Shell> {
    shell_with_a_seated_view(cx, "right-rail", view)
}

/// The same shell over the `search` view seated in `container`
/// (left-rail spec: the field pins run over either rail).
fn shell_with_a_seated_view(
    cx: &mut gpui::TestAppContext,
    container: &str,
    view: &str,
) -> Entity<Shell> {
    let script = format!(
        "d.panel_view('search', {{ container = '{container}', title = 'Search' }}, function()\n\
             {view}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let (shell, _plugins) = shell_over_output_plugins(&[("toolkit", &script)], cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "search")
        }),
        "the view's answer lands"
    );
    shell
}

/// A field paints its own frame in the rail, in row order
/// (panel-controls): under its own selector, inside its section.
/// The lay gives a field no press id (the rail's own pin), so no
/// `panel-row-` target stands for it.
#[gpui::test]
fn a_field_paints_its_frame_inside_the_rail_in_row_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let section = visual
        .debug_bounds("panel-view-search")
        .expect("the view section painted");
    let first = visual
        .debug_bounds("panel-input-search-q")
        .expect("the first field painted");
    let second = visual
        .debug_bounds("panel-input-search-go")
        .expect("the second field painted");
    for frame in [first, second] {
        assert!(
            frame.size.width > px(0.),
            "a field takes the rail's width: {frame:?}"
        );
        assert!(
            frame.origin.x >= section.origin.x
                && frame.origin.x + frame.size.width <= section.origin.x + section.size.width,
            "a field paints inside its section: {frame:?} in {section:?}"
        );
    }
    assert!(
        second.origin.y >= first.origin.y + first.size.height,
        "the fields lay in row order: {second:?} after {first:?}"
    );
}

/// A Shell over the `toolkit` plugin, whose `search` view answers
/// a chip and a text row, and the `neighbor` plugin, which opens
/// a channel naming every `press` it hears and one more on each
/// `wake`; drained until the view's answer lands.
fn shell_with_a_chipped_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let toolkit = format!(
        "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             return {{ rows = {{ {{ chip = 'clock', text = '◷ 12:30' }}, {{ text = 'after' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let neighbor = "d.on('slot-event', function(p)\n\
             if p.kind == 'press' then d.output('saw-press-' .. p.element_id) end\n\
             end)\n\
             d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)";
    let (shell, _plugins) =
        shell_over_output_plugins(&[("toolkit", &toolkit), ("neighbor", neighbor)], cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_rail
            .sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .iter()
            .any(|section| section.id == "search")),
        "the view's answer lands"
    );
    shell
}

/// Queue a wake behind whatever the test just did. The host is
/// serial and the drain reads in arrival order, so once the wake's
/// channel stands everything queued before it was served.
fn wake_the_host(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({ "n": n }),
                });
        });
    });
}

/// A chip in a rail view paints as a text row and is no press
/// target (panel-bands): its text stands inside its section, a
/// click on it emits no `press`, the text row after it numbers as
/// the entry it is, and the render-head pass builds no input for
/// it.
#[gpui::test]
fn a_chip_in_the_rail_paints_as_text_and_is_no_press_target(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_chipped_view(cx);
    let mut visual = rail_on(&shell, cx);
    let section = visual
        .debug_bounds("panel-view-search")
        .expect("the view section painted");
    let chip = visual
        .debug_bounds("panel-chip-search-clock")
        .expect("the chip painted as text");
    assert!(
        chip.size.width > px(0.) && chip.size.height > px(0.),
        "the chip takes room: {chip:?}"
    );
    assert!(
        chip.origin.x >= section.origin.x
            && chip.origin.x + chip.size.width <= section.origin.x + section.size.width,
        "the chip paints inside its section: {chip:?} in {section:?}"
    );
    assert!(
        cx.update(|cx| shell.read(cx).panel_inputs.is_empty()),
        "the render-head pass builds no input for a chip"
    );

    visual.simulate_click(
        gpui::point(
            chip.origin.x + chip.size.width / 2.,
            chip.origin.y + chip.size.height / 2.,
        ),
        gpui::Modifiers::default(),
    );
    visual.run_until_parked();
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "neighbor", "woke-1"
        )),
        "the wake behind the click is served"
    );
    let heard: Vec<String> = cx.update(|cx| {
        output_seats(shell.read(cx))
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| name.starts_with("saw-press"))
            .collect()
    });
    assert_eq!(
        heard,
        Vec::<String>::new(),
        "a click on a chip emits no press"
    );

    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_row_pressed("search", "1")));
    wake_the_host(&shell, cx, 2);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell,
            "neighbor",
            "saw-press-1"
        )),
        "the text row after the chip is the press target 1: the chip took the first place"
    );
}

// --- the field's store (panel-controls, CTL2) ---

/// The same view with its field carrying a constant `value` and
/// `set`, and a text row counting the asks: the row's text says
/// when a reply landed, which an unchanged field cannot.
const ASKING_VIEW: &str = "asks = (asks or 0) + 1\n\
         local query, set = '', 0\n\
         return { rows = {\n\
           { field = 'q', placeholder = 'Filter…', value = query, set = set },\n\
           { text = 'ask ' .. asks },\n\
         } }";

/// The fixtures' one field.
fn field_key() -> FieldKey {
    FieldKey {
        view: "search".to_owned(),
        field: "q".to_owned(),
    }
}

/// The field's text as its input holds it; `None` when no input
/// stands.
fn field_text(shell: &Shell, cx: &gpui::App, key: &FieldKey) -> Option<String> {
    shell
        .panel_inputs
        .get(key)
        .map(|input| input.state.read(cx).value().to_string())
}

/// The last text row the `search` view paints: the ask counter,
/// or `bravo`.
fn last_text_row(shell: &Shell) -> Option<String> {
    let laid = shell
        .panel_rail
        .sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let section = laid.iter().find(|section| section.id == "search")?;
    let text = laid_text_row(section.rows.last()?).runs[0].text.clone();
    Some(text)
}

/// The shell's rail, gated on and painted once.
fn rail_on(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_rail_probe(shell, cx)
}

/// Click the field's frame: the pointer gives it the keyboard by
/// the toolkit's own rule.
fn click_the_field(visual: &mut gpui::VisualTestContext) {
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    visual.simulate_click(
        gpui::point(
            frame.origin.x + frame.size.width / 2.,
            frame.origin.y + frame.size.height / 2.,
        ),
        gpui::Modifiers::default(),
    );
    visual.run_until_parked();
}

/// Press Enter as the Wayland backend delivers it: the named
/// key with no `key_char`, since a control character never carries
/// one (gpui-pre-linux, `keystroke_from_xkb`). `simulate_keystrokes`
/// would parse one, and the window feeds a `key_char` to the
/// focused input once the key propagates: a newline the single-line
/// field normalizes away and still reports as a change.
fn press_enter(visual: &mut gpui::VisualTestContext) {
    let mut keystroke = gpui::Keystroke::parse("enter").expect("'enter' parses");
    keystroke.key_char = None;
    visual.simulate_event(gpui::KeyDownEvent {
        keystroke,
        is_held: false,
        prefer_character_input: false,
    });
    visual.run_until_parked();
}

/// Whether the field's input holds the keyboard.
fn field_holds(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    key: &FieldKey,
) -> bool {
    visual.update(|window, cx| {
        shell
            .read(cx)
            .panel_inputs
            .get(key)
            .is_some_and(|input| input.state.read(cx).focus_handle(cx).is_focused(window))
    })
}

/// Apply a reply for the `search` view by hand: the call the
/// drain makes after a fresh ask.
fn apply_view_reply(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    rows: Vec<dropterm::core::slots::PanelItem>,
) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            let token = shell
                .panel_rail
                .requery_due(Instant::now(), true, None)
                .expect("a dirty rail asks");
            shell.panel_rail.apply_reply(
                token,
                false,
                vec![dropterm::core::lua_host::PanelAnswerRow {
                    id: "search".to_owned(),
                    content: Some(dropterm::core::slots::PanelContent::Rows { rows }),
                }],
            );
        });
    });
}

/// A field row: `q`, hinted, with `value` and `set` together or
/// neither.
fn seeded_field(value: Option<&str>, set: Option<u64>) -> dropterm::core::slots::PanelItem {
    dropterm::core::slots::PanelItem::Field(dropterm::core::slots::PanelField {
        field: "q".to_owned(),
        placeholder: Some("Filter…".to_owned()),
        value: value.map(str::to_owned),
        set,
    })
}

/// The field takes the Kit's input, seeded and hinted, and typed
/// text stands across an applied reply carrying the same `value`
/// and `set` (panel-controls).
#[gpui::test]
fn typed_text_stands_across_an_applied_reply_carrying_the_same_value_and_set(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, ASKING_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    assert!(
        frame.size.height > px(0.),
        "the Kit input gives the frame its height: {frame:?}"
    );
    let (value, placeholder) = cx.update(|cx| {
        let state = &shell.read(cx).panel_inputs[&key].state;
        (
            state.read(cx).value().to_string(),
            state.read(cx).presentation().placeholder().to_string(),
        )
    });
    assert_eq!(value, "", "the input is seeded from the script's value");
    assert_eq!(placeholder, "Filter…", "and hinted");

    click_the_field(&mut visual);
    assert!(
        field_holds(&mut visual, &shell, &key),
        "the click gives the field the keyboard"
    );
    visual.simulate_input("bra");
    visual.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key).as_deref(),
            Some("bra"),
            "the input holds the typed text"
        );
    });

    // An applied reply carrying the same `value` and `set`: the
    // ask counter row says it landed. The surface is shown first,
    // as a re-ask needs it (panel-bands ruling 20).
    show_the_surface(&shell, cx);
    for ask in 2..=3 {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.note_dirty();
                shell.panel_ask_tick();
            });
        });
        assert!(
            drain_until(&mut visual, &shell, |shell| last_text_row(shell).as_deref()
                == Some(format!("ask {ask}").as_str())),
            "reply {ask} landed; the last row reads {:?}",
            cx.update(|cx| last_text_row(shell.read(cx)))
        );
        draw_a_frame(&mut visual);
        assert_eq!(
            cx.update(|cx| field_text(shell.read(cx), cx, &key)),
            Some("bra".to_owned()),
            "the typed text stands across applied reply {ask}"
        );
    }
}

/// A reply with a changed `set` replaces the text and the ledger
/// takes the script's; the same `set` again leaves what was typed
/// since (panel-controls).
#[gpui::test]
fn a_reply_with_a_changed_set_replaces_the_text_and_the_same_set_again_leaves_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();

    apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some("cha".to_owned()),
            "a changed set replaces the text"
        );
    });

    visual.simulate_input("r");
    visual.run_until_parked();
    apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some("char".to_owned()),
            "the same set again leaves what was typed since"
        );
    });
}

/// A dropped field leaves the store, and one that held the
/// keyboard no longer holds it (panel-controls). No code hands the
/// keyboard on here: the input's handle dies with the input, and
/// the toolkit blurs the window itself (gpui-pre 0.3.12,
/// `Window::focused` reads a dropped handle as no holder). The pin
/// holds the outcome, so a repair added here would have to earn it.
#[gpui::test]
fn a_dropped_field_leaves_the_store_and_no_longer_holds_the_keyboard(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    assert!(
        field_holds(&mut visual, &shell, &key),
        "the field holds the keyboard before the drop"
    );

    // The script's answer no longer carries the field.
    apply_view_reply(
        &shell,
        cx,
        vec![dropterm::core::slots::PanelItem::Row(
            dropterm::core::slots::PanelRow {
                spans: vec![dropterm::core::slots::Span {
                    text: "alpha".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                }],
                id: None,
                class: None,
                style: Vec::new(),
            },
        )],
    );
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(!shell.panel_inputs.contains_key(&key), "the input is gone");
    });
    // The ledger forgot the field too: answering with it again is
    // a first sight, seeded from the script, not the typed text.
    apply_view_reply(&shell, cx, vec![seeded_field(None, None)]);
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some(String::new()),
            "the field is back empty: its typed text died with the entry"
        );
    });
    assert!(
        visual.update(|window, cx| window.focused(cx).is_none()),
        "no handle holds the keyboard: the dropped field's blurred"
    );
}

/// The show's reset parks the inputs; the next frame builds the
/// window its own, from the text the ledger kept (panel-controls).
#[gpui::test]
fn a_parked_field_rebuilds_with_its_text(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    let before = cx.update(|cx| {
        shell.read(cx).panel_inputs[&key]
            .state
            .read(cx)
            .value()
            .to_string()
    });
    assert_eq!(before, "bra");
    let before = cx.update(|cx| shell.read(cx).panel_inputs[&key].state.entity_id());

    cx.update(|cx| reset_show_watch(cx, &shell));
    cx.update(|cx| {
        assert!(
            shell.read(cx).panel_inputs.is_empty(),
            "the show's reset parks the inputs"
        );
    });
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        let shell = shell.read(cx);
        let after = shell.panel_inputs[&key].state.entity_id();
        assert_ne!(
            before, after,
            "the next frame builds the window its own input"
        );
        assert_eq!(
            shell.panel_inputs[&key].state.read(cx).value().to_string(),
            "bra",
            "from the text the ledger kept"
        );
    });
}

// --- the field's events through the shell (panel-controls, CTL3) ---

/// The neighbor every field pin watches: a plugin with no view,
/// opening one channel per `slot-event` kind it hears.
const NEIGHBOR: &str = "d.on('slot-event', function(p)\n\
         if p.kind == 'press' then d.output('neighbor-saw-press')\n\
         elseif p.kind == 'input:change' or p.kind == 'input:submit' then d.output('neighbor-saw-input') end\n\
         end)";

/// A Shell over the `owner` plugin (the `search` view with its
/// field and a text row, the slot-event echo, a `ping` command
/// opening a channel, and the sentinel) and `others`, drained
/// until the view's answer lands.
fn shell_over_field_owner(cx: &mut gpui::TestAppContext, others: &[(&str, &str)]) -> Entity<Shell> {
    let owner = format!(
        "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }}, {{ text = 'alpha' }} }} }}\n\
             end)\n\
             d.command('ping', 'Ping', function() d.output('pinged') end)\n\
             {SLOT_ECHO}\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let mut plugins: Vec<(&str, &str)> = others.to_vec();
    plugins.push(("owner", owner.as_str()));
    let (shell, _plugins) = shell_over_output_plugins(&plugins, cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "search")
        }),
        "the view's answer lands"
    );
    shell
}

/// Drain until an echo's title that is not among `seen` stands as
/// the shell's pending dialog, then take it, so the next echo is
/// told apart. `None` at the deadline.
fn next_echo(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    seen: &[String],
) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let fresh = visual.update(|_window, cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                let title = shell.pending_dialog.as_ref().map(|spec| spec.title.clone());
                if title.as_ref().is_some_and(|title| !seen.contains(title)) {
                    shell.pending_dialog = None;
                    title
                } else {
                    None
                }
            })
        });
        if fresh.is_some() || Instant::now() >= deadline {
            return fresh;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Whether the shell's host drained a channel named `name` open.
fn channel_stands(shell: &Shell, plugin: &str, name: &str) -> bool {
    output_seats(shell)
        .iter()
        .any(|(owner, channel)| owner == plugin && channel == name)
}

/// Send the owner's `ping` command: a sentinel for the serial
/// host, served after everything sent before it.
fn ping(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: "ping".to_owned(),
                    tab: 1,
                });
        });
    });
}

/// Typing and Enter over a real host reach the owner alone
/// (panel-controls): one `input:change` echo per keystroke with
/// exactly five keys, then one `input:submit`, and no echo beyond
/// those; the neighbor hears none of them and does hear a row
/// press of the same view.
#[gpui::test]
fn typing_and_enter_reach_the_owner_alone_and_a_row_press_stays_on_the_bus(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_field_owner(cx, &[("neighbor", NEIGHBOR)]);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    assert!(
        field_holds(&mut visual, &shell, &key),
        "the click gives the field the keyboard"
    );

    let mut seen = Vec::new();
    for (input, expected) in [
        (
            "a",
            "element_id kind slot surface value | input:change | q | - | a",
        ),
        (
            "b",
            "element_id kind slot surface value | input:change | q | - | ab",
        ),
        (
            "enter",
            "element_id kind slot surface value | input:submit | q | - | ab",
        ),
    ] {
        if input == "enter" {
            press_enter(&mut visual);
        } else {
            visual.simulate_input(input);
            visual.run_until_parked();
        }
        let echo = next_echo(&mut visual, &shell, &seen)
            .unwrap_or_else(|| panic!("the echo of {input:?} lands"));
        assert_eq!(echo, expected, "after {input:?}");
        seen.push(echo);
    }
    assert!(
        field_holds(&mut visual, &shell, &key),
        "Enter moves no focus: the field keeps the keyboard"
    );

    // Exactly those three: the serial host serves a command sent
    // now after anything the typing queued, and then no echo
    // stands.
    ping(&shell, cx);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "owner", "pinged"
        )),
        "the command behind the typing was served"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).pending_dialog.is_none(),
            "no echo beyond the three"
        );
    });

    // The neighbor proof: a row press of the same view is bus-wide,
    // and once the neighbor's channel for it stands, anything it
    // would have opened for the field's events stands too.
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_row_pressed("search", "1")));
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell,
            "neighbor",
            "neighbor-saw-press"
        )),
        "the neighbor hears the row press"
    );
    cx.update(|cx| {
        assert!(
            !channel_stands(shell.read(cx), "neighbor", "neighbor-saw-input"),
            "the neighbor never heard the field: {:?}",
            output_seats(shell.read(cx))
        );
    });
}

/// A script's set replaces the text and emits no `input:change`
/// (panel-controls): once a command sent after the set is served,
/// no echo stands.
#[gpui::test]
fn a_scripts_set_replaces_the_text_and_emits_no_input_change(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_field_owner(cx, &[]);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    visual.simulate_input("x");
    visual.run_until_parked();
    let first = next_echo(&mut visual, &shell, &[]).expect("the keystroke's echo lands");
    assert_eq!(
        first,
        "element_id kind slot surface value | input:change | q | - | x"
    );

    apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
    draw_a_frame(&mut visual);
    assert_eq!(
        cx.update(|cx| field_text(shell.read(cx), cx, &key)),
        Some("cha".to_owned()),
        "the set replaced the text"
    );

    ping(&shell, cx);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "owner", "pinged"
        )),
        "the command behind the set was served"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).pending_dialog.is_none(),
            "the set emitted no input:change: no echo stands"
        );
    });
}
// --- the field's keyboard (panel-controls, CTL4) ---

/// Open a probe window over the shell under the Kit Root, the
/// production wrap, and paint one frame. The Root's own Tab
/// traversal is live here, so a Tab claim is proven against it;
/// the harness binds the field's keys as the boot does.
fn draw_rail_probe_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe_rooted(shell, cx, false)
}

/// The shell's gate on, and its rail and floating Panels painted
/// once under the Kit Root (panel-float): the keyboard pins'
/// harness.
fn float_on_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_probe_rooted(shell, cx, true)
}

fn draw_probe_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    floating: bool,
) -> gpui::VisualTestContext {
    let probe = cx.update(|cx| {
        bind_panel_input_keys(cx);
        cx.new(|_| RailProbe {
            shell: shell.clone(),
            floating,
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| gpui_component::Root::new(probe.clone(), window, cx)),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    visual
}

/// The shell's gate on, and its rail painted once under the Kit
/// Root.
fn rail_on_rooted(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_rail_probe_rooted(shell, cx)
}

/// A window root that paints one Shell's rail column beside a
/// column holding one focusable tab stop of its own: the Tab pins'
/// harness. With the two fields a window's only stops, the Kit
/// Root's own traversal cycles them and a claim cannot be told
/// from it; a stop outside the rail is what an unclaimed Tab
/// reaches.
struct FieldKeysProbe {
    shell: Entity<Shell>,
    outside: gpui::FocusHandle,
}

impl gpui::Render for FieldKeysProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let outside = self.outside.clone();
        let column = div()
            .size_full()
            .debug_selector(|| "probe-column".to_string())
            .child(
                div()
                    .id("probe-outside")
                    .tab_stop(true)
                    .track_focus(&outside)
                    .debug_selector(|| "probe-outside".to_string())
                    .w_full()
                    .h(gpui::px(24.)),
            );
        self.shell.update(cx, |shell, cx| {
            shell.mount_panel_fields(window, cx);
            shell.rail_column(column, cx)
        })
    }
}

/// The shell's gate on, and its rail painted once beside an
/// outside tab stop, under the Kit Root.
fn field_keys_on_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let probe = cx.update(|cx| {
        bind_panel_input_keys(cx);
        cx.new(|cx| FieldKeysProbe {
            shell: shell.clone(),
            outside: cx.focus_handle().tab_stop(true),
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| gpui_component::Root::new(probe.clone(), window, cx)),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    visual
}

/// The fixtures' second field.
fn go_key() -> FieldKey {
    FieldKey {
        view: "search".to_owned(),
        field: "go".to_owned(),
    }
}

/// Who holds the keyboard: `"q"`, `"go"`, or `"none"` when no
/// field does. Any other holder, a field twice, or the two at once
/// is named too, so a pin never mistakes a stranger for a field.
fn holder(visual: &mut gpui::VisualTestContext, shell: &Entity<Shell>) -> &'static str {
    visual.update(|window, cx| {
        let holds = |key: &FieldKey| {
            shell
                .read(cx)
                .panel_inputs
                .get(key)
                .is_some_and(|input| input.state.read(cx).focus_handle(cx).is_focused(window))
        };
        let (q, go) = (holds(&field_key()), holds(&go_key()));
        match (q, go, window.focused(cx).is_some()) {
            (true, false, _) => "q",
            (false, true, _) => "go",
            (true, true, _) => "both fields",
            (false, false, true) => "another handle",
            (false, false, false) => "none",
        }
    })
}

/// Whether the `search` section paints in the last frame.
fn section_paints(visual: &mut gpui::VisualTestContext) -> bool {
    visual.debug_bounds("panel-view-search").is_some()
}

/// Tab and Shift-Tab move among one view's fields and never out of
/// the rail (panel-controls): ten rounds either way under the Kit
/// Root with a tab stop standing outside it, the list wrapping at
/// its end, and no handle outside the two ever holding the
/// keyboard.
#[gpui::test]
fn tab_and_shift_tab_cycle_a_views_fields_and_never_leave_the_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = field_keys_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "the click gives the first field the keyboard"
    );
    for round in 1..=10 {
        visual.simulate_keystrokes("tab");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "go",
            "round {round}: Tab moves to the view's next field"
        );
        visual.simulate_keystrokes("shift-tab");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "round {round}: Shift-Tab moves back"
        );
    }
    visual.simulate_keystrokes("tab");
    visual.run_until_parked();
    visual.simulate_keystrokes("tab");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "the list wraps: Tab from the last field returns to the first"
    );
    visual.simulate_keystrokes("shift-tab");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "go",
        "and Shift-Tab from the first returns to the last"
    );
}

/// A view with one field keeps it under Tab (panel-controls).
#[gpui::test]
fn a_views_only_field_keeps_the_keyboard_under_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, ASKING_VIEW);
    let mut visual = field_keys_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    assert_eq!(holder(&mut visual, &shell), "q");
    for key in ["tab", "shift-tab"] {
        visual.simulate_keystrokes(key);
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "{key} on a view's only field leaves the keyboard there"
        );
    }
}

/// Enter leaves the field holding the keyboard and emits one
/// submit under the Kit Root (panel-controls).
#[gpui::test]
fn enter_keeps_the_keyboard_and_emits_one_submit_under_the_kit_root(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_field_owner(cx, &[]);
    let mut visual = rail_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    visual.simulate_input("ab");
    visual.run_until_parked();
    let change = next_echo(&mut visual, &shell, &[]).expect("the keystrokes' echo lands");
    assert_eq!(
        change,
        "element_id kind slot surface value | input:change | q | - | ab"
    );
    press_enter(&mut visual);
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "Enter moves no focus: the field keeps the keyboard"
    );
    assert_eq!(
        next_echo(&mut visual, &shell, std::slice::from_ref(&change)).as_deref(),
        Some("element_id kind slot surface value | input:submit | q | - | ab"),
        "one Enter, one submit"
    );
    ping(&shell, cx);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "owner", "pinged"
        )),
        "the command behind the Enter was served"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).pending_dialog.is_none(),
            "no echo beyond the submit"
        );
    });
}

/// Escape leaves no field holding the keyboard, and keeps the text
/// (panel-controls): a paneless shell has no pane to hand it to,
/// so the keyboard blurs.
#[gpui::test]
fn escape_leaves_no_field_holding_the_keyboard_and_keeps_the_text(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    assert_eq!(holder(&mut visual, &shell), "q");
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "Escape hands the keyboard off the rail"
    );
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &field_key()),
            Some("bra".to_owned()),
            "and the text stands"
        );
    });
}

/// A focused field whose view stops painting hands the keyboard on
/// and keeps its text (panel-controls): the rail's gate off between
/// frames, and a view the section list hides.
#[gpui::test]
fn a_focused_field_whose_view_stops_painting_hands_the_keyboard_on_and_keeps_its_text(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    assert_eq!(holder(&mut visual, &shell), "q");

    // The gate off between frames: the rail leaves.
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    draw_a_frame(&mut visual);
    assert!(!section_paints(&mut visual), "the rail left");
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "the keyboard went with the rail"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_a_frame(&mut visual);
    assert!(section_paints(&mut visual), "the rail is back");

    // A view the section list hides.
    click_the_field(&mut visual);
    assert_eq!(holder(&mut visual, &shell), "q");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(Vec::new());
        });
    });
    draw_a_frame(&mut visual);
    assert!(!section_paints(&mut visual), "the list hides the view");
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "the keyboard went with the section"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_sections = None));
    draw_a_frame(&mut visual);
    assert!(section_paints(&mut visual), "the section is back");
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &field_key()),
            Some("bra".to_owned()),
            "with its text"
        );
    });
}
/// A click anywhere in a field gives it the keyboard
/// (panel-controls), the Kit frame's padding included: the Kit's
/// frame tracks a focus handle of its own, so a click on its
/// padding would leave the field looking focused and taking no
/// text.
#[gpui::test]
fn a_click_on_a_fields_frame_padding_still_gives_the_field_the_keyboard(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    let mut typed = String::new();
    for (name, corner) in [
        ("top-left", gpui::point(px(2.), px(2.))),
        (
            "bottom-right",
            gpui::point(frame.size.width - px(2.), frame.size.height - px(2.)),
        ),
        (
            "left edge, mid-height",
            gpui::point(px(2.), frame.size.height / 2.),
        ),
        (
            "right edge, mid-height",
            gpui::point(frame.size.width - px(2.), frame.size.height / 2.),
        ),
    ] {
        visual.simulate_click(
            gpui::point(frame.origin.x + corner.x, frame.origin.y + corner.y),
            gpui::Modifiers::default(),
        );
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "a click two pixels in from the {name} gives the field the keyboard"
        );
        visual.simulate_input("a");
        visual.run_until_parked();
        typed.push('a');
        assert_eq!(
            cx.update(|cx| field_text(shell.read(cx), cx, &key)),
            Some(typed.clone()),
            "and the typing lands ({name})"
        );
    }
}

// --- the rail's section list (rail-sections, RS2) ---

/// The user's section list, set.
fn section_list(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|entry| (*entry).to_owned()).collect()
}

/// The text row a laid entry holds: every entry of these pins'
/// answers is one.
fn laid_text_row(item: &LaidItem) -> &LaidRow {
    match item {
        LaidItem::Row(row) => row,
        LaidItem::Field(_) | LaidItem::Chip(_) => panic!("the entry is a text row"),
    }
}

/// The shell's resolved rail order, read the way the paint and the
/// log lines read it: over the rail's own rows, handed to `read`.
fn with_rail_order(shell: &Shell, read: impl FnOnce(&crate::panels::RailOrder<'_>)) {
    let views = shell.panel_rail.rail_views();
    read(&order_rail_sections(
        &views,
        shell.output_channels.sections(),
        shell.config.panel_rail_sections.as_deref(),
    ));
}

/// The ordered rail (rail-sections spec): a set list lays exactly
/// the listed standing sections, in list order, a channel above a
/// view when the list says so.
#[gpui::test]
fn a_set_list_lays_the_rail_in_list_order_with_a_channel_above_a_view(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&[
                "toolkit/build",
                "tasks",
                "toolkit/zz-sentinel",
            ]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the build section painted");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let sentinel = visual
        .debug_bounds("output-channel-zz-sentinel")
        .expect("the sentinel section painted");
    assert!(
        column.size.width < root.size.width,
        "the rail takes its width from the column: {column:?} inside {root:?}"
    );
    let rail_left = column.origin.x + column.size.width;
    for section in [build, tasks, sentinel] {
        assert!(
            section.origin.x >= rail_left,
            "the section stands in the rail, right of the column: {section:?} {column:?}"
        );
    }
    assert!(
        tasks.origin.y >= build.origin.y + build.size.height,
        "the list's order, the channel above the view: {build:?} above {tasks:?}"
    );
    assert!(
        sentinel.origin.y >= tasks.origin.y + tasks.size.height,
        "the list's order, the view above the sentinel: {tasks:?} above {sentinel:?}"
    );
}

/// Hiding is on the paint side (rail-sections spec): an unlisted
/// view paints no section while its seat, its content, and the
/// ask that refreshes it stand, and an unlisted channel keeps its
/// lines; listing them again paints them, in list order.
#[gpui::test]
fn an_unlisted_view_paints_no_section_and_keeps_its_seat_and_content(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&["toolkit/build"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    assert!(
        visual.debug_bounds("output-channel-build").is_some(),
        "the listed channel paints"
    );
    assert!(
        visual.debug_bounds("panel-view-tasks").is_none(),
        "the unlisted view paints no section"
    );
    assert!(
        visual.debug_bounds("output-channel-zz-sentinel").is_none(),
        "the unlisted channel paints no section"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let laid = shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default());
            assert_eq!(
                laid.len(),
                1,
                "the unlisted view keeps its seat and its content: {laid:?}"
            );
            assert_eq!(laid[0].id, "tasks");
            assert_eq!(
                laid_text_row(&laid[0].rows[0]).runs[0].text,
                "ship the review",
                "the content it keeps"
            );
            assert_eq!(
                shell.panel_rail.due_views(),
                vec!["tasks".to_owned()],
                "the ask still names the hidden view"
            );
            // The store takes the line the drain would hand an
            // unlisted channel.
            shell.output_channels.line(
                "toolkit",
                OUTPUT_SENTINEL,
                "a line written while hidden".to_owned(),
            );
            shell.config.panel_rail_sections = Some(section_list(&[
                "toolkit/zz-sentinel",
                "tasks",
                "toolkit/build",
            ]));
        });
    });
    draw_a_frame(&mut visual);
    let sentinel = visual
        .debug_bounds("output-channel-zz-sentinel")
        .expect("listed again, the sentinel paints");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("listed again, the view paints");
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the listed channel paints");
    assert!(
        visual.debug_bounds("output-line-zz-sentinel-0").is_some(),
        "the line written while hidden shows"
    );
    assert!(
        tasks.origin.y >= sentinel.origin.y + sentinel.size.height,
        "the list's order, the sentinel above the view: {sentinel:?} above {tasks:?}"
    );
    assert!(
        build.origin.y >= tasks.origin.y + tasks.size.height,
        "the list's order, the view above the build channel: {tasks:?} above {build:?}"
    );
}

/// The gate stands above the list (rail-sections spec): with the
/// rail off, a set list changes nothing in the composition. The
/// column is the whole root and no section paints.
#[gpui::test]
fn with_the_rail_off_a_set_list_changes_nothing_in_the_composition(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections =
                Some(section_list(&["toolkit/zz-sentinel", "tasks"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let root = visual
        .debug_bounds("probe-root")
        .expect("the probe painted");
    let column = visual
        .debug_bounds("probe-column")
        .expect("the column painted");
    assert_eq!(
        column, root,
        "gate off: the column comes back as the whole root, whatever the list says"
    );
    for selector in [
        "panel-view-tasks",
        "output-channel-build",
        "output-channel-zz-sentinel",
    ] {
        assert!(
            visual.debug_bounds(selector).is_none(),
            "no section paints: {selector}"
        );
    }
}

/// A listed view that stands without content paints nothing and
/// sits in neither gap list (rail-sections spec): the registry
/// says what stands, never the laid sections, so a nil answer
/// hides a section for a round without a line.
#[gpui::test]
fn a_listed_view_without_content_paints_nothing_and_sits_in_neither_gap_list(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "local asked = false\n\
                 d.panel_view('quiet', { container = 'right-rail', title = 'Quiet' }, function()\n\
                   if asked then return nil end\n\
                   asked = true\n\
                   return { rows = { { text = 'once' } } }\n\
                 end)\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the sentinel's open lands once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "quiet")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "quiet")
        }),
        "the first answer lands, with its row"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&["quiet"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    assert!(
        visual.debug_bounds("panel-view-quiet").is_some(),
        "the listed view paints while it has content"
    );
    // The second ask rides the status-refresh pull, so no real
    // interval has to pass; the surface is shown first, as a
    // re-ask needs it (panel-bands ruling 20).
    show_the_surface(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            shell.panel_ask_tick();
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .all(|section| section.id != "quiet")
        }),
        "the nil answer lands: the content is gone"
    );
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-quiet").is_none(),
        "a listed view with no content paints nothing"
    );
    cx.update(|cx| {
        with_rail_order(shell.read(cx), |order| {
            assert_eq!(
                order.sections,
                [RailSectionRef::View("quiet")],
                "the registry lists the view, so it stands"
            );
            assert!(
                order.absent.is_empty() && order.repeated.is_empty(),
                "and it sits in neither gap list: {order:?}"
            );
            assert_eq!(
                order.hidden,
                ["toolkit/zz-sentinel"],
                "the unlisted channel alone is hidden"
            );
        });
    });
}

// --- the rail's two gap lines (rail-sections, RS3) ---

/// The latch (rail-sections spec): before the registry's first
/// report lands nothing is said, whatever the list names, because
/// the tick loop starts before the plugin host has loaded. Once
/// the registry has reported, the same set says its lines.
#[gpui::test]
fn a_set_list_says_nothing_until_the_registry_reports(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_plugins(
        &[(
            "toolkit",
            "d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
                 return { rows = { { text = 'ship the review' } } }\n\
                 end)\n\
                 local build = d.output('build')\n\
                 build:line('compile started')\n\
                 d.output('zz-sentinel')",
        )],
        cx,
    );
    // Nothing has been drained, so the registry's report cannot
    // have reached the shell.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["toolkit/build", "ghost"]));
            assert!(
                shell.panel_views.is_empty(),
                "the registry has not reported"
            );
            assert!(
                shell.note_rail_sections().is_empty(),
                "no line before the registry's first report"
            );
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channel's events land once the load ran"
    );
    assert!(
        drain_until(cx, &shell, |shell| {
            shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the registry's report lands"
    );
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the report latched, and the gaps are news"
                );
            });
        });
}

/// A listed id nothing stands behind costs one line, and a
/// standing section the list leaves out costs one line beside it
/// (rail-sections spec): both on the first evaluation, in that
/// order, and neither again.
#[gpui::test]
fn a_listed_id_nothing_stands_behind_costs_one_line_and_no_second(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections =
                    Some(section_list(&["toolkit/build", "ghost"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "the not standing line, then the not listed line"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "the next evaluation is quiet"
                );
            });
        });
}

/// The hidden set follows the live state (rail-sections spec): a
/// channel opening unlisted says the longer list once, and a sweep
/// that empties the set says nothing but stores it, so the next
/// unlisted opening is news again.
#[gpui::test]
fn a_channel_opening_unlisted_is_named_once_and_a_sweep_updates_the_set(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["tasks"]));
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/build\", \"toolkit/zz-sentinel\"]"],
                    "the two unlisted channels, in creation order"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy", None),
                    vec!["dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()],
                    "the opening says its own line"
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/build\", \"toolkit/zz-sentinel\", \"toolkit/deploy\"]"],
                    "the longer list is said once"
                );
                assert!(shell.note_rail_sections().is_empty());
                // Every plugin left the scan (the sweep pin's shape):
                // the channels go, and the hidden set with them.
                shell.plugin_manifests.clear();
                assert_eq!(
                    shell.sweep_output_channels().as_deref(),
                    Some("dropterm: plugins: 3 output channels swept: their plugins left the scan"),
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "a gap that empties is stored, never said"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy", None),
                    vec!["dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()],
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    ["dropterm: plugins: rail sections standing but not listed: [\"toolkit/deploy\"]"],
                    "the emptied set was stored: the one channel back is news again"
                );
            });
        });
}

/// A list that arrives through the config echo lands in the running
/// config and says its lines once (rail-sections spec): the first
/// evaluation after the reload says them, and the same reload again
/// says nothing.
#[gpui::test]
fn a_reloaded_list_lands_and_says_its_lines_once(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view_and_a_channel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                shell.config.panel_rail_sections.is_none(),
                "the list is unset"
            );
            assert!(shell.note_rail_sections().is_empty(), "and quiet");
        });
    });
    let store = ScratchDir::new("rail-sections-reload");
    let config = DropTermConfig {
        panel_rail_enabled: true,
        panel_rail_sections: Some(section_list(&["toolkit/build", "ghost"])),
        ..DropTermConfig::default()
    };
    dropterm::core::config::store::save_atomic(&store.0.join("config.ron"), &config)
        .expect("the editor saves the list");

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.apply_config_reload(&store.0, &mut Vec::new());
        });
    });
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.config.panel_rail_sections.as_deref(),
                    Some(section_list(&["toolkit/build", "ghost"]).as_slice()),
                    "the list lands in the running config"
                );
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"toolkit/zz-sentinel\"]",
                    ],
                    "said once, on the evaluation after the reload"
                );
                assert!(shell.note_rail_sections().is_empty(), "and not again");
            });
        });

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.apply_config_reload(&store.0, &mut Vec::new());
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                shell.note_rail_sections().is_empty(),
                "the same reload says nothing"
            );
        });
    });
}

// --- the walk fixture, verified headlessly (rail-sections) ---

/// The owner's walk fixture: one plugin, `rail-walk`, that
/// activates at startup (a manifest's empty `activation` is lazy,
/// and the view and both channels must stand at launch). It
/// registers the view `tasks` with two rows, opens the channels
/// `build` and `test`, and prints `press` with the row's
/// `element_id` on a `slot-event`. Both consts are the walk
/// handoff's files, byte for byte.
const RAIL_WALK_MANIFEST: &str = r#"{ "name": "Rail walk", "activation": ["on_startup"] }"#;

const RAIL_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
\n\
d.panel_view('tasks', { container = 'right-rail', title = 'Tasks' }, function()\n\
  return { rows = { { text = 'ship the review' }, { text = 'walk the rows' } } }\n\
end)\n\
\n\
local build = d.output('build')\n\
build:line('compile started')\n\
local test = d.output('test')\n\
test:line('42 passed')\n\
\n\
d.on('slot-event', function(p)\n\
  if p.slot == 'tasks' then print('press', p.element_id) end\n\
end)";

/// A Shell over the walk fixture with its load landed whole: both
/// channels open, the registry reported, and the view's answer in.
fn shell_over_rail_walk(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let dir = ScratchDir::new("rail-walk");
    let plugins = dir.0.join("plugins");
    let plugin = plugins.join("rail-walk");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(plugin.join("plugin.json"), RAIL_WALK_MANIFEST).expect("the manifest writes");
    std::fs::write(plugin.join("plugin.lua"), RAIL_WALK_SCRIPT).expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "rail-walk", "test").is_some()
                && shell.panel_views.iter().any(|view| view.id == "tasks")
        }),
        "the load lands: both channels open and the registry reports"
    );
    // The view's content comes from the host's ask, which the
    // paneless shell has no pump to send.
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "tasks")
        }),
        "the view's answer lands"
    );
    shell
}

/// The walk's two rows, headless, over the exact files the handoff
/// shows (rail-sections spec). Row 1: the list lays `build` above
/// `tasks` with no `test`, the hidden line is said once, and a
/// press of the second row reaches the fixture's own handler. Row
/// 2: the hand-edited list lands through the config echo, repaints
/// the probe with `tasks` above `test`, and says its two lines
/// once. Only the walk shows the real screen, the pointer, the
/// watcher's signal, and the real log.
#[gpui::test]
fn the_walk_fixture_orders_the_rail_and_applies_a_hand_edited_list(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_rail_walk(cx);

    // Row 1: the list orders and hides.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            shell.config.panel_rail_sections = Some(section_list(&["rail-walk/build", "tasks"]));
        });
    });
    let mut visual = draw_rail_probe(&shell, cx);
    let build = visual
        .debug_bounds("output-channel-build")
        .expect("the build section painted");
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    assert!(
        tasks.origin.y >= build.origin.y + build.size.height,
        "build above Tasks: {build:?} above {tasks:?}"
    );
    assert!(
        visual.debug_bounds("output-channel-test").is_none(),
        "no test section"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert_eq!(
                shell.note_rail_sections(),
                ["dropterm: plugins: rail sections standing but not listed: [\"rail-walk/test\"]"],
                "the one hidden line"
            );
            assert!(shell.note_rail_sections().is_empty(), "and no second");
        });
    });
    // The second row is the section's last child and the section
    // carries no padding, so a click just inside the section's
    // bottom edge lands on that row.
    visual.simulate_click(
        gpui::point(
            tasks.origin.x + px(10.),
            tasks.origin.y + tasks.size.height - px(4.),
        ),
        gpui::Modifiers::default(),
    );
    let lines = shell_lua_lines_until(&shell, &mut visual, |line| line.contains("press"));
    assert!(
        lines.iter().any(|line| line.contains("press\t1")),
        "the press reaches the fixture's own handler with the second row's id: {lines:?}"
    );

    // Row 2: a hand-edited list, landed through the config echo.
    let store = ScratchDir::new("rail-walk-reload");
    let config = DropTermConfig {
        panel_rail_enabled: true,
        panel_rail_sections: Some(section_list(&["tasks", "rail-walk/test", "ghost"])),
        ..DropTermConfig::default()
    };
    dropterm::core::config::store::save_atomic(&store.0.join("config.ron"), &config)
        .expect("the editor saves the list");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.apply_config_reload(&store.0, &mut Vec::new());
        });
    });
    draw_a_frame(&mut visual);
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("the view section painted");
    let test = visual
        .debug_bounds("output-channel-test")
        .expect("the test section painted");
    assert!(
        test.origin.y >= tasks.origin.y + tasks.size.height,
        "Tasks above test: {tasks:?} above {test:?}"
    );
    assert!(
        visual.debug_bounds("output-channel-build").is_none(),
        "build is gone"
    );
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert_eq!(
                    shell.note_rail_sections(),
                    [
                        "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
                        "dropterm: plugins: rail sections standing but not listed: [\"rail-walk/build\"]",
                    ],
                    "the two lines, once"
                );
                assert!(
                    shell.note_rail_sections().is_empty(),
                    "and not again"
                );
            });
        });
}

/// A channel opening while the rail is off costs one notice per
/// session: the section stands where nothing shows it.
#[gpui::test]
fn a_channel_opening_with_the_rail_off_says_so_once_a_session(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("output-rail-off");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    cx.update(|cx| {
            shell.update(cx, |shell, _| {
                assert!(!shell.config.panel_rail_enabled, "the gate stands off");
                assert_eq!(
                    shell.open_output_channel("toolkit", "build", None),
                    vec![
                        "dropterm: plugins: output channel 'build' opened by 'toolkit'".to_owned(),
                        "dropterm: plugins: output channels are not visible: the rail is off (panel_rail_enabled)".to_owned(),
                    ],
                    "the creation line, then the notice"
                );
                assert_eq!(
                    shell.open_output_channel("toolkit", "deploy", None),
                    vec![
                        "dropterm: plugins: output channel 'deploy' opened by 'toolkit'".to_owned()
                    ],
                    "the next creation says its line; the notice is spent"
                );
                assert!(
                    shell.open_output_channel("toolkit", "build", None).is_empty(),
                    "a standing seat costs nothing"
                );
            });
        });
}

/// The rescan sweeps the channels of a plugin that left the scan —
/// the survivor keeps its seat and lines — and says so in one line
/// when any dropped.
#[gpui::test]
fn a_rescan_sweeps_the_channels_of_a_plugin_that_left(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, plugins) = shell_over_output_plugins(
        &[
            ("a", "local log = d.output('a-log')\nlog:line('a wrote')"),
            (
                "b",
                "local log = d.output('b-log')\n\
                     log:line('b wrote')\n\
                     d.output('zz-sentinel')",
            ),
        ],
        cx,
    );
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the channels land once the loads ran"
    );
    cx.update(|cx| {
        assert_eq!(
            output_seats(shell.read(cx)),
            vec![
                ("a".to_owned(), "a-log".to_owned()),
                ("b".to_owned(), "b-log".to_owned()),
                ("b".to_owned(), OUTPUT_SENTINEL.to_owned())
            ]
        );
    });
    std::fs::remove_dir_all(plugins.join("b")).expect("b leaves the plugins dir");
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            output_seats(shell),
            vec![("a".to_owned(), "a-log".to_owned())],
            "b's two channels left with b; a's stands"
        );
        assert_eq!(
            output_lines(shell, "a", "a-log"),
            Some(vec!["a wrote".to_owned()]),
            "the survivor keeps its lines"
        );
    });
    // The line a sweep costs, by the count of channels it took.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.plugin_manifests.clear();
            shell.open_output_channel("a", "deploy", None);
            assert_eq!(
                shell.sweep_output_channels().as_deref(),
                Some("dropterm: plugins: 2 output channels swept: their plugins left the scan"),
                "a's two channels, one line"
            );
            assert!(
                shell.sweep_output_channels().is_none(),
                "a sweep with nothing to drop is quiet"
            );
        });
    });
}

// --- the walk fixture, verified headlessly (output-channels) ---

/// The owner's walk fixture: one plugin, `walk`, that activates at
/// startup (a manifest's empty `activation` is lazy, and the
/// channel must open at launch), opens `build` as it loads, writes
/// two lines, and registers the commands `deploy` (opens `deploy`,
/// writes a line) and `reset` (clears `deploy`).
const OUTPUT_WALK_MANIFEST: &str = r#"{ "name": "Output walk",
  "commands": [
    { "id": "deploy", "description": "Output walk: deploy" },
    { "id": "reset", "description": "Output walk: reset" }
  ],
  "activation": ["on_startup"] }"#;

const OUTPUT_WALK_SCRIPT: &str = "local d = require('dropterm')\n\
local build = d.output('build')\n\
build:line('compile started')\n\
build:line('compile done in 12.4s')\n\
d.command('deploy', 'Output walk: deploy', function()\n\
  local log = d.output('deploy')\n\
  log:line('deploying')\n\
end)\n\
d.command('reset', 'Output walk: reset', function()\n\
  d.output('deploy'):clear()\n\
end)";

/// A Shell over the walk fixture, its load under way on the host's
/// own thread.
fn shell_over_output_walk(cx: &mut gpui::TestAppContext) -> (Entity<Shell>, std::path::PathBuf) {
    let dir = ScratchDir::new("output-walk");
    let plugins = dir.0.join("plugins");
    let plugin = plugins.join("walk");
    std::fs::create_dir_all(&plugin).expect("the plugin dir");
    std::fs::write(plugin.join("plugin.json"), OUTPUT_WALK_MANIFEST).expect("the manifest writes");
    std::fs::write(plugin.join("plugin.lua"), OUTPUT_WALK_SCRIPT).expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins.clone(), cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    (shell, plugins)
}

/// The walk fixture's load-time lines, as the store holds them.
fn build_lines(shell: &Shell) -> Option<Vec<String>> {
    output_lines(shell, "walk", "build")
}

/// Press one of the walk fixture's commands.
fn press_output_command(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, name: &str) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: name.to_owned(),
                    tab: 1,
                });
        });
    });
}

/// Lines written before a hot reload are still there after it (the
/// spec's success criterion 3). The reload re-creates the
/// interpreter and the script runs again as it loads, so its
/// load-time lines append below the ones that survived; the rescan
/// that rides a watcher reload sweeps nothing, the plugin standing.
#[gpui::test]
fn channel_lines_survive_an_interpreter_reload(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_walk(cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            build_lines(shell).is_some_and(|lines| lines.len() == 2)
        }),
        "the load writes its two lines"
    );
    cx.update(|cx| {
        assert_eq!(
            build_lines(shell.read(cx)),
            Some(vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned()
            ])
        );
    });
    // The watcher's reload, both halves: the host re-creates the
    // interpreter, the shell rescans.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Reload);
            shell.rescan_manifests(cx);
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| {
            build_lines(shell).is_some_and(|lines| lines.len() == 4)
        }),
        "the reloaded script's lines land"
    );
    cx.update(|cx| {
        let lines = build_lines(shell.read(cx)).expect("the channel stands");
        assert_eq!(
            lines,
            vec![
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned(),
                "compile started".to_owned(),
                "compile done in 12.4s".to_owned()
            ],
            "the first two never left; the reloaded script's own two follow them"
        );
    });
}

/// A channel opened inside a command handler reaches the store as
/// its own section, and a later handler's `clear()` empties it
/// without closing it (the handler's half of the spec's success
/// criterion 2, and the walk's second row).
#[gpui::test]
fn a_handlers_channel_reaches_the_store_and_a_handler_clears_it(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (shell, _plugins) = shell_over_output_walk(cx);
    assert!(
        drain_until(cx, &shell, |shell| {
            build_lines(shell).is_some_and(|lines| lines.len() == 2)
        }),
        "the load lands"
    );
    assert!(
        cx.update(|cx| output_lines(shell.read(cx), "walk", "deploy").is_none()),
        "no deploy channel before the command runs"
    );
    press_output_command(&shell, cx, "deploy");
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "walk", "deploy").is_some_and(|lines| lines == ["deploying"])
        }),
        "the handler's channel opens with its line"
    );
    press_output_command(&shell, cx, "reset");
    assert!(
        drain_until(cx, &shell, |shell| {
            output_lines(shell, "walk", "deploy").is_some_and(|lines| lines.is_empty())
        }),
        "the handler's clear empties the channel"
    );
    cx.update(|cx| {
        assert_eq!(
            output_seats(shell.read(cx)),
            vec![
                ("walk".to_owned(), "build".to_owned()),
                ("walk".to_owned(), "deploy".to_owned())
            ],
            "a clear is not a close"
        );
    });
}

// --- the offered profiles on the Plugins page (profile-contrib PR3) ---

/// The docs' example manifest (docs/docs/plugins.md, "Profiles"):
/// `Ops helpers` offering `web-prod`.
const OFFER_MANIFEST: &str = r#"{ "name": "Ops helpers", "profiles": [
        { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod",
          "env": { "TERM": "xterm-256color" } } ] }"#;

/// The profile the example offer adds: every declared field, and
/// nothing the declaration did not carry.
fn offered_profile() -> dropterm::core::profile::Profile {
    dropterm::core::profile::Profile {
        name: "web-prod".to_owned(),
        command: "ssh web-prod".to_owned(),
        cwd: None,
        color_scheme: None,
        env: Some(std::collections::BTreeMap::from([(
            "TERM".to_owned(),
            "xterm-256color".to_owned(),
        )])),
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

/// The scan of one plugins dir built from `(id, manifest)` pairs.
fn scan_of_plugins(
    tag: &str,
    manifests: &[(&str, &str)],
) -> Vec<dropterm::core::plugins_manifest::ScannedPlugin> {
    let dir = ScratchDir::new(tag);
    for (id, manifest) in manifests {
        let plugin = dir.0.join(id);
        std::fs::create_dir_all(&plugin).expect("plugin dir");
        std::fs::write(plugin.join("plugin.json"), manifest).expect("write manifest");
    }
    dropterm::core::plugins_manifest::scan(&dir.0).plugins
}

/// The Plugins page of a settings window over a shell whose scan
/// holds `manifests` and whose profile list is `profiles`, drawn
/// once — the offered-profile cards' render pins.
fn plugins_page_over(
    cx: &mut gpui::TestAppContext,
    manifests: Vec<dropterm::core::plugins_manifest::ScannedPlugin>,
    profiles: Vec<dropterm::core::profile::Profile>,
) -> (Entity<Shell>, gpui::VisualTestContext) {
    let ((shell, _verbs, _signals, _phase), empty) = shell_with_signal_wire(cx);
    empty.update(|_window, cx| shell.update(cx, Shell::pump));
    empty.update(|_window, cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_manifests = manifests;
            shell.config.profiles = profiles;
            cx.notify();
        });
    });
    let mut page = settings_rig_over(&shell, cx, dropterm::core::settings::SettingsPage::Plugins);
    draw_a_frame(&mut page);
    (shell, page)
}

/// Every hook that must not draw, each resolving to nothing.
fn assert_no_hook(page: &mut gpui::VisualTestContext, hooks: &[&'static str], because: &str) {
    for hook in hooks {
        assert!(
            page.debug_bounds(hook).is_none(),
            "{hook} rendered: {because}"
        );
    }
}

#[gpui::test]
fn an_addable_offer_renders_its_command_and_the_add_button(cx: &mut gpui::TestAppContext) {
    // The offer is a thing the user reads before anything runs:
    // the card names it, carries the command and each declared
    // line, and offers the one button that makes it the user's.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-addable", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    for hook in [
        "plugin-offers-ops",
        "plugin-offer-ops-web-prod",
        "plugin-offer-name-ops-web-prod",
        "plugin-offer-command-ops-web-prod",
        "plugin-offer-env-ops-web-prod-TERM",
        "plugin-offer-add-ops-web-prod",
    ] {
        page.debug_bounds(hook).expect(hook);
    }
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-cwd-ops-web-prod",
            "plugin-offer-added-ops-web-prod",
            "plugin-offer-update-ops-web-prod",
            "plugin-offer-update-hint-ops-web-prod",
            "plugin-offer-refused-ops-web-prod",
        ],
        "an addable offer carries Add alone, and no line it did not declare",
    );
}

#[gpui::test]
fn an_added_offer_renders_its_label_and_no_button(cx: &mut gpui::TestAppContext) {
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-added", &[("ops", OFFER_MANIFEST)]),
        vec![offered_profile()],
    );
    page.debug_bounds("plugin-offer-added-ops-web-prod")
        .expect("the Added label");
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-add-ops-web-prod",
            "plugin-offer-update-ops-web-prod",
            "plugin-offer-update-hint-ops-web-prod",
            "plugin-offer-refused-ops-web-prod",
        ],
        "an added offer carries no button",
    );
}

#[gpui::test]
fn an_update_available_offer_renders_update_and_the_hint_naming_the_profile(
    cx: &mut gpui::TestAppContext,
) {
    let mut theirs = offered_profile();
    theirs.command = "ssh web-prod-old".to_owned();
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-update", &[("ops", OFFER_MANIFEST)]),
        vec![theirs],
    );
    page.debug_bounds("plugin-offer-update-ops-web-prod")
        .expect("the Update button");
    page.debug_bounds("plugin-offer-update-hint-ops-web-prod")
        .expect("the hint");
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-add-ops-web-prod",
            "plugin-offer-added-ops-web-prod",
            "plugin-offer-refused-ops-web-prod",
        ],
        "an update carries Update alone",
    );
}

#[gpui::test]
fn a_refused_offer_renders_its_reason_and_no_button(cx: &mut gpui::TestAppContext) {
    // The form's planner rejects the declaration (a font size
    // outside the band): the card shows why and offers nothing.
    let refusing = r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
            "command": "ssh web-prod", "font-size": 40 } ] }"#;
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-refused", &[("ops", refusing)]),
        vec![],
    );
    page.debug_bounds("plugin-offer-refused-ops-web-prod")
        .expect("the refusal's reason");
    assert_no_hook(
        &mut page,
        &[
            "plugin-offer-add-ops-web-prod",
            "plugin-offer-added-ops-web-prod",
            "plugin-offer-update-ops-web-prod",
            "plugin-offer-update-hint-ops-web-prod",
        ],
        "a refused offer carries no button",
    );
}

#[gpui::test]
fn a_plugin_that_only_offers_renders_a_card_and_no_empty_state(cx: &mut gpui::TestAppContext) {
    // The spec's assumption 8, on the page: offers and no settings
    // rows still make a card, and the page is not the empty state.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-only", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    page.debug_bounds("plugin-offers-ops")
        .expect("the Offered profiles block");
    page.debug_bounds("plugin-offer-ops-web-prod")
        .expect("the card");
    assert_no_hook(&mut page, &["plugins-empty"], "a plugin with only offers");
}

#[gpui::test]
fn the_empty_state_alone_carries_the_open_folder_button(cx: &mut gpui::TestAppContext) {
    // The empty page's one action: the button that opens the
    // plugins folder in the system's file manager. Any card makes
    // the page not-empty, and a not-empty page carries no button.
    let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
    page.debug_bounds("plugins-empty").expect("the empty state");
    page.debug_bounds("plugins-empty-open-folder")
        .expect("the open-folder button");

    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-folder", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    assert_no_hook(
        &mut page,
        &["plugins-empty-open-folder"],
        "a page with a card is not the empty state",
    );
}

#[gpui::test]
fn an_offer_with_a_working_directory_renders_it(cx: &mut gpui::TestAppContext) {
    let with_cwd = r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
            "command": "ssh web-prod", "cwd": "/srv/web" } ] }"#;
    let (_shell, mut page) =
        plugins_page_over(cx, scan_of_plugins("pr-cwd", &[("ops", with_cwd)]), vec![]);
    page.debug_bounds("plugin-offer-cwd-ops-web-prod")
        .expect("the working directory");
}

#[gpui::test]
fn a_long_command_wraps_inside_its_card(cx: &mut gpui::TestAppContext) {
    // The command is on the card in full, always: a long one wraps
    // to taller rows inside the card instead of truncating or
    // running past it — whether it is many arguments or one
    // unbroken token that offers no break. All three sit on one
    // page so their bounds compare.
    let three = format!(
        r#"{{ "profiles": [
                {{ "id": "short", "name": "short", "command": "htop" }},
                {{ "id": "long", "name": "long", "command": "ssh {}" }},
                {{ "id": "token", "name": "token", "command": "{}end" }}
            ] }}"#,
        "argument ".repeat(40).trim_end(),
        "t".repeat(240)
    );
    let (_shell, mut page) =
        plugins_page_over(cx, scan_of_plugins("pr-long", &[("ops", &three)]), vec![]);
    let short = page
        .debug_bounds("plugin-offer-command-ops-short")
        .expect("the short command line");
    let long_card = page
        .debug_bounds("plugin-offer-ops-long")
        .expect("the long offer's card");
    let long = page
        .debug_bounds("plugin-offer-command-ops-long")
        .expect("the long command line");
    let token_card = page
        .debug_bounds("plugin-offer-ops-token")
        .expect("the token offer's card");
    let token = page
        .debug_bounds("plugin-offer-command-ops-token")
        .expect("the token command line");
    for (what, command, card) in [
        ("many arguments", long, long_card),
        ("one unbroken token", token, token_card),
    ] {
        assert!(
            command.origin.x + command.size.width <= card.origin.x + card.size.width,
            "{what}: the command stays inside its card: {command:?} in {card:?}"
        );
        assert!(
            command.size.height > short.size.height,
            "{what}: a long command wraps to taller rows: {command:?} vs {short:?}"
        );
    }
}

#[gpui::test]
fn the_page_reads_the_live_list_on_every_render(cx: &mut gpui::TestAppContext) {
    // The config echo's effect on the cards. The echo's own reload
    // (`drain_config_changes`) reads the real store and is not
    // driven here; one line later it assigns the shell's list, and
    // that assignment is what this pin gives it. The page holds no
    // status of its own, so its next frame reads the new list.
    let (shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-echo", &[("ops", OFFER_MANIFEST)]),
        vec![],
    );
    page.debug_bounds("plugin-offer-add-ops-web-prod")
        .expect("addable against the empty list");
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.config.profiles = vec![offered_profile()];
            cx.notify();
        });
    });
    cx.run_until_parked();
    draw_a_frame(&mut page);
    page.debug_bounds("plugin-offer-added-ops-web-prod")
        .expect("added against the echoed list");
    assert_no_hook(
        &mut page,
        &["plugin-offer-add-ops-web-prod"],
        "the echoed list moved the card past Add",
    );
}

/// A plugin declaring one settings row and no profile.
const ROWS_ONLY_MANIFEST: &str = r#"{ "settings": [
        { "key": "enabled", "type": "boolean", "label": "Enabled" } ] }"#;

#[gpui::test]
fn the_trust_sentence_stands_above_the_first_offer_and_only_when_one_does(
    cx: &mut gpui::TestAppContext,
) {
    // The chunk's placement: above the first offer on the page, not
    // at the page's top — a plugin with rows but no offers stands
    // first here, and the sentence comes after it, before the card
    // it warns about.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins(
            "pr-trust",
            &[("loud", ROWS_ONLY_MANIFEST), ("ops", OFFER_MANIFEST)],
        ),
        vec![],
    );
    let rows_group = page
        .debug_bounds("plugin-group-loud")
        .expect("the rows-only plugin's heading");
    let trust = page
        .debug_bounds("plugin-offers-trust")
        .expect("the trust sentence");
    let card = page
        .debug_bounds("plugin-offer-ops-web-prod")
        .expect("the first offer's card");
    assert!(
        rows_group.origin.y + rows_group.size.height <= trust.origin.y,
        "the sentence follows the rows-only plugin: {rows_group:?} then {trust:?}"
    );
    assert!(
        trust.origin.y + trust.size.height <= card.origin.y,
        "the sentence stands above the first offer: {trust:?} over {card:?}"
    );

    // Rows and no offer anywhere: no sentence.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins("pr-trust-rows", &[("loud", ROWS_ONLY_MANIFEST)]),
        vec![],
    );
    page.debug_bounds("plugin-group-loud")
        .expect("the rows render");
    assert_no_hook(
        &mut page,
        &["plugin-offers-trust"],
        "a page with no offer carries no trust sentence",
    );

    // Nothing declared: the empty state, and no sentence.
    let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
    page.debug_bounds("plugins-empty").expect("the empty state");
    assert_no_hook(
        &mut page,
        &["plugin-offers-trust"],
        "the empty page carries no trust sentence",
    );
}

/// A plugin declaring the `clipboard-watch` permission and
/// nothing else: no settings row, no profile.
const PERMISSION_ONLY_MANIFEST: &str = r#"{ "permissions": ["clipboard-watch"] }"#;

#[gpui::test]
fn a_permission_only_plugin_renders_its_card_and_its_line(cx: &mut gpui::TestAppContext) {
    // The user is shown the ask: a plugin that declares only a
    // permission still gets a card, and the card says what it
    // asked for, under its name. A plugin with rows and no
    // permission carries no permission line.
    let (_shell, mut page) = plugins_page_over(
        cx,
        scan_of_plugins(
            "pr-permission",
            &[
                ("clip", PERMISSION_ONLY_MANIFEST),
                ("loud", ROWS_ONLY_MANIFEST),
            ],
        ),
        vec![],
    );
    let name = page.debug_bounds("plugin-group-clip").expect("the card");
    let line = page
        .debug_bounds("plugin-permission-clip-clipboard-watch")
        .expect("the permission's line");
    assert!(
        name.origin.y + name.size.height <= line.origin.y,
        "the line stands under the plugin's name: {name:?} then {line:?}"
    );
    page.debug_bounds("plugin-group-loud")
        .expect("the rows-only plugin's card");
    assert_no_hook(
        &mut page,
        &["plugin-permission-loud-clipboard-watch", "plugins-empty"],
        "a plugin with rows and no permission carries no permission line, and a page \
             with a permission is not the empty state",
    );

    // Nothing declared: still the empty state. Its lead's sentence
    // is pinned as text in settings.rs.
    let (_shell, mut page) = plugins_page_over(cx, vec![], vec![]);
    page.debug_bounds("plugins-empty").expect("the empty state");
}

/// The spec's Never-entry, against the source the way the nav
/// click's pin is: the accept gesture plans through the core
/// against the live scan and list before anything else, and it
/// writes through `Shell::write_profile` and through nothing else
/// — the form's Save's two calls, no persist, no store path, no
/// second write path.
#[test]
fn the_offer_accept_writes_through_write_profile_alone() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app_shell.rs"))
        .expect("the shell source beside the crate root");
    let start = source
        .find("fn profile_offer_accept(")
        .expect("the gesture beside its doc");
    let end = start
        + source[start..]
            .find("\n    }\n")
            .expect("the gesture's closing brace");
    let body = &source[start..end];
    let planned_at = body
        .find("offer_plan(")
        .expect("the gesture plans through the core");
    let first_write = body
        .find("self.write_profile(")
        .expect("the gesture writes through the one profile write path");
    assert!(
        planned_at < first_write,
        "the plan against the live list comes before any write:\n{body}"
    );
    assert_eq!(
        body.matches("self.write_profile(").count(),
        2,
        "the form's Save's two calls, and no third:\n{body}"
    );
    for other in ["store_dir", ".persist(", "write_settings", "store::save"] {
        assert!(
            !body.contains(other),
            "the gesture must write through `Shell::write_profile` alone; found {other}:\n{body}"
        );
    }
}

// --- the clipboard watch's feed: boot, rescan (clipboard-signal, CS4) ---

/// The bin's clipboard-watch fake: a session whose `open` counts,
/// whose `next` parks on a channel until the stop, and which says
/// each of those two moments on `notes` (`"open"`, `"ended"`). The
/// lib's own fake is `#[cfg(test)]` there and does not reach the
/// bin, as `RecordingExecutor` is core tests' own.
struct ParkingSession {
    opens: Arc<std::sync::atomic::AtomicUsize>,
    stops: Arc<std::sync::atomic::AtomicUsize>,
    notes: std::sync::mpsc::Sender<&'static str>,
    /// The parked `next`'s own wake, sent by `stop`.
    wake: std::sync::mpsc::Sender<()>,
    parked: Mutex<std::sync::mpsc::Receiver<()>>,
    stopped: std::sync::atomic::AtomicBool,
}

impl dropterm::core::clipboard::WatchSession for ParkingSession {
    fn open(&self) -> Result<(), String> {
        self.opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let _ = self.notes.send("open");
        Ok(())
    }

    fn next(&self) -> dropterm::core::clipboard::WatchStep {
        use dropterm::core::clipboard::WatchStep;
        if self.stopped.load(std::sync::atomic::Ordering::SeqCst) {
            return WatchStep::Stopped;
        }
        // Park until the stop wakes it, as the crate's call parks
        // until a change or its cancel.
        let _ = self.parked.lock().expect("test state").recv();
        let _ = self.notes.send("ended");
        WatchStep::Stopped
    }

    fn stop(&self) {
        self.stops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.wake.send(());
    }
}

/// The fake's factory with its two counters (opens, stops).
fn parking_sessions(
    notes: std::sync::mpsc::Sender<&'static str>,
) -> (
    dropterm::core::clipboard::SessionFactory,
    Arc<std::sync::atomic::AtomicUsize>,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    let opens = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let factory: dropterm::core::clipboard::SessionFactory = {
        let (opens, stops) = (Arc::clone(&opens), Arc::clone(&stops));
        Box::new(move || {
            let (wake, parked) = std::sync::mpsc::channel();
            Box::new(ParkingSession {
                opens: Arc::clone(&opens),
                stops: Arc::clone(&stops),
                notes: notes.clone(),
                wake,
                parked: Mutex::new(parked),
                stopped: std::sync::atomic::AtomicBool::new(false),
            })
        })
    };
    (factory, opens, stops)
}

/// Rescan a shell's manifests, the watcher's wake shape.
fn rescan(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| shell.update(cx, Shell::rescan_manifests));
}

#[gpui::test]
fn the_boot_scan_and_the_rescan_feed_the_clipboard_permitted_set(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("clipboard-feed");
    let plugins = dir.0.join("plugins");
    let watcher = r#"{ "permissions": ["clipboard-watch"], "activation": ["on_startup"] }"#;
    let plain = r#"{ "activation": ["on_startup"] }"#;
    write_manifest(&plugins, "clip", watcher);
    let (notes, moments) = std::sync::mpsc::channel::<&'static str>();
    let (sessions, opens, stops) = parking_sessions(notes);
    let mut host = dropterm::core::lua_host::LuaHost::new(plugins.clone());
    host.watch_clipboard(sessions);
    let shell = shell_over_host(host, &absent_panels_state(), cx);
    let wait = |moment: &'static str| {
        assert_eq!(
            moments.recv_timeout(Duration::from_secs(5)),
            Ok(moment),
            "the watch's thread reaches {moment}"
        );
    };
    let permitted = |shell: &Entity<Shell>, cx: &mut gpui::TestAppContext| {
        cx.update(|cx| {
            dropterm::core::plugins_manifest::clipboard_watchers(&shell.read(cx).plugin_manifests)
        })
    };
    // Construction alone opens one watch: the boot scan's feed.
    wait("open");
    assert_eq!(opens.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        permitted(&shell, cx),
        ["clip"].into_iter().map(str::to_owned).collect(),
        "the boot scan holds the permission"
    );
    // A rescan that keeps the permission opens none: no thread
    // reaches its open, and the one watch stands (never stopped).
    rescan(&shell, cx);
    assert!(
        moments.recv_timeout(Duration::from_millis(50)).is_err(),
        "a rescan that keeps the permission opens none"
    );
    assert_eq!(opens.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(stops.load(std::sync::atomic::Ordering::SeqCst), 0);
    // The permission leaves the manifest: the rescan stops the
    // watch once, and the thread ends.
    write_manifest(&plugins, "clip", plain);
    rescan(&shell, cx);
    assert_eq!(
        stops.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the rescan that drops the permission stops the watch"
    );
    wait("ended");
    assert!(
        permitted(&shell, cx).is_empty(),
        "the fresh scan holds none"
    );
    // And it returns: a rescan opens a second.
    write_manifest(&plugins, "clip", watcher);
    rescan(&shell, cx);
    wait("open");
    assert_eq!(
        opens.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "the rescan that restores the permission opens a second"
    );
    // The pin leaves no thread standing.
    write_manifest(&plugins, "clip", plain);
    rescan(&shell, cx);
    assert_eq!(stops.load(std::sync::atomic::Ordering::SeqCst), 2);
    wait("ended");

    // The same construction over an unarmed host: the inert
    // default. The door it calls is the lib's own pin
    // (`an_unarmed_host_ignores_the_clipboard_permitted_set`); what
    // the bin can see is that the feed's input is the same scan.
    let plain_shell = shell_over_plugins(plugins.clone(), cx);
    assert!(permitted(&plain_shell, cx).is_empty());
    write_manifest(&plugins, "clip", watcher);
    rescan(&plain_shell, cx);
    assert_eq!(permitted(&plain_shell, cx).len(), 1);
}

// --- floating Panels (panel-float, PF4) ---

/// A Shell over the `toolkit` plugin, whose `search` view carries
/// the one field `q` and names the Panel `review`; drained until
/// the answer lands, the rail's gate on.
fn shell_with_a_field_in_a_panel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let script = format!(
        "d.panel_view('search', {{ container = 'right-rail', title = 'Search', panel = 'review' }}, function()\n\
             return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let (shell, _plugins) = shell_over_output_plugins(&[("toolkit", &script)], cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_rail
            .sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .iter()
            .any(|section| section.id == "search")),
        "the view's answer lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    shell
}

/// The rail's three sections' bounds in the last frame.
fn three_sections(visual: &mut gpui::VisualTestContext) -> Vec<gpui::Bounds<gpui::Pixels>> {
    ["panel-view-tasks", "panel-view-notes", "panel-view-loose"]
        .map(|selector| {
            visual
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} painted"))
        })
        .to_vec()
}

/// Whether `inner` lies whole inside `outer`.
fn inside(inner: gpui::Bounds<gpui::Pixels>, outer: gpui::Bounds<gpui::Pixels>) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
}

/// Move the pointer onto `selector`'s center, and paint what
/// follows: two frames, since the hover's notify repaints.
fn hover(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    visual.simulate_mouse_move(bounds.center(), None, gpui::Modifiers::default());
    visual.run_until_parked();
    draw_a_frame(visual);
    draw_a_frame(visual);
}

/// Whether `panel` floats, read off the shell.
fn floats(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, panel: &str) -> bool {
    cx.update(|cx| shell.read(cx).floating.floats(panel))
}

/// Every Panel is docked at construction (ruling 10), the Panels
/// that stand are the declared one and the loose view's auto-Panel,
/// and the rail shows every view with no icon until a hover.
#[gpui::test]
fn nothing_floats_at_construction_and_the_rail_shows_every_view(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        let ids: Vec<&str> = shell
            .panels
            .rows()
            .iter()
            .map(|row| row.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["review", "walk"],
            "the declared, and the auto-Panel"
        );
        let review = shell.panels.row("review").expect("review stands");
        assert_eq!(review.title, "review", "a bare Panel, titled by its id");
        assert_eq!(review.members.len(), 2, "tasks and notes");
        assert!(shell.floating.is_empty(), "every Panel is docked");
    });
    let mut visual = draw_float_probe(&shell, cx);
    for selector in ["panel-view-tasks", "panel-view-notes", "panel-view-loose"] {
        assert!(
            visual.debug_bounds(selector).is_some(),
            "{selector} paints in the rail"
        );
    }
    assert!(visual.debug_bounds("panel-float-review").is_none());
    assert!(
        visual.debug_bounds("panel-pop-out-tasks").is_none(),
        "no pointer over the section, no icon"
    );
}

/// The pop-out icon stands on its section's title row while the
/// pointer is over that section alone, and takes no space (the
/// spec's open question 10).
#[gpui::test]
fn the_pop_out_icon_paints_only_while_its_section_is_hovered_and_nothing_moves(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    let before = three_sections(&mut visual);
    hover(&mut visual, "panel-view-tasks");
    let icon = visual
        .debug_bounds("panel-pop-out-tasks")
        .expect("the icon paints under the pointer");
    let after = three_sections(&mut visual);
    assert_eq!(before, after, "no section's bounds move");
    assert!(
        inside(icon, after[0]),
        "the icon stands on its section: {icon:?} in {:?}",
        after[0]
    );
    assert!(
        visual.debug_bounds("panel-pop-out-notes").is_none(),
        "and on no other section"
    );
    hover(&mut visual, "probe-column");
    assert!(
        visual.debug_bounds("panel-pop-out-tasks").is_none(),
        "the icon leaves with the pointer"
    );
}

/// The icon's press floats the whole Panel: its members leave the
/// rail while the rail's state keeps their content and the ask
/// still names them, the loose view stays, and a window paints at
/// the anchor with the two in order and the dock button, whose
/// press returns both where they stood.
#[gpui::test]
fn the_icon_s_press_floats_the_panel_and_the_dock_button_returns_it(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    let before = three_sections(&mut visual);
    hover(&mut visual, "panel-view-tasks");
    click_selector(&mut visual, "panel-pop-out-tasks");
    draw_a_frame(&mut visual);
    draw_a_frame(&mut visual);
    assert!(floats(cx, &shell, "review"), "the press floats the Panel");

    let window = visual
        .debug_bounds("panel-float-review")
        .expect("the window paints");
    assert_eq!(
        (
            window.origin.x,
            window.origin.y,
            window.size.width,
            window.size.height
        ),
        (px(504.), px(48.), px(480.), px(320.)),
        "at the anchor, 16 in from the right of the 1000-wide window and 48 down: {window:?}"
    );
    let loose = visual
        .debug_bounds("panel-view-loose")
        .expect("the loose view still paints in the rail");
    assert_eq!(
        loose.origin.y, before[0].origin.y,
        "the two members take no room in the rail: the loose view lays where the first did: {loose:?}"
    );
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("tasks paints in the window");
    let notes = visual
        .debug_bounds("panel-view-notes")
        .expect("notes paints in the window");
    assert!(
        inside(tasks, window) && inside(notes, window),
        "both members inside the window: {tasks:?} {notes:?} in {window:?}"
    );
    assert!(
        notes.origin.y >= tasks.origin.y + tasks.size.height,
        "Tasks above Notes: {tasks:?} {notes:?}"
    );
    let dock = visual
        .debug_bounds("panel-float-dock-review")
        .expect("the dock button paints");
    assert!(
        inside(dock, window),
        "the dock button inside the window: {dock:?}"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(
            shell.panel_rail.has_content("tasks") && shell.panel_rail.has_content("notes"),
            "the rail's state keeps their content"
        );
        let asked = shell.panel_rail.due_views();
        assert!(
            asked.iter().any(|view| view == "tasks") && asked.iter().any(|view| view == "notes"),
            "and the ask still names them: {asked:?}"
        );
    });

    click_selector(&mut visual, "panel-float-dock-review");
    draw_a_frame(&mut visual);
    draw_a_frame(&mut visual);
    assert!(
        cx.update(|cx| shell.read(cx).floating.is_empty()),
        "the dock button docks it"
    );
    assert_eq!(
        three_sections(&mut visual),
        before,
        "both sections stand in the rail where they stood"
    );
}

/// A row press inside the window reaches the owner as the rail's
/// own does: the `slot-event` is unchanged.
#[gpui::test]
fn a_row_press_inside_the_window_reaches_the_owner_as_the_rail_s_does(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-float-review").is_some(),
        "the window paints"
    );
    // A row carries an element id and no debug selector (the
    // standing pins reach the owner through `panel_row_pressed`);
    // the row is its section's last child, so a point just above
    // the section's bottom edge lands on it.
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("tasks paints in the window");
    visual.simulate_click(
        gpui::point(
            tasks.origin.x + tasks.size.width / 2.,
            tasks.origin.y + tasks.size.height - px(4.),
        ),
        gpui::Modifiers::default(),
    );
    visual.run_until_parked();
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "neighbor", "woke-1"
        )),
        "the wake behind the click is served"
    );
    let heard: Vec<String> = cx.update(|cx| {
        output_seats(shell.read(cx))
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| name.starts_with("saw-press"))
            .collect()
    });
    assert_eq!(
        heard,
        vec!["saw-press-0".to_owned()],
        "the row's press carries its element id, the rail's own event"
    );
}

/// The two gap lines and the Side panel page's rows are the same
/// with a member floating as with it docked (decision 11, success
/// criterion 13): both read the unfiltered order.
#[gpui::test]
fn the_gap_lines_and_the_side_panel_page_do_not_change_when_a_panel_floats(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["loose", "ghost"]));
        });
    });
    let gap_lines = |shell: &Shell| {
        let mut lines = Vec::new();
        with_rail_order(shell, |order| {
            let mut notices = RailSectionNotices::default();
            notices.note_registry_report();
            lines = notices.note(order);
        });
        lines
    };
    let (docked, rows_docked) = cx.update(|cx| {
        let shell_ref = shell.read(cx);
        (
            gap_lines(shell_ref),
            shell_ref.rail_setting_rows(PanelSeat::RightRail),
        )
    });
    assert_eq!(docked.len(), 2, "a gap line each: {docked:?}");
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    let (floating, rows_floating) = cx.update(|cx| {
        let shell_ref = shell.read(cx);
        (
            gap_lines(shell_ref),
            shell_ref.rail_setting_rows(PanelSeat::RightRail),
        )
    });
    assert_eq!(docked, floating, "the two gap lines do not change");
    assert_eq!(
        rows_docked, rows_floating,
        "the Side panel page's rows are the same"
    );
}

/// A focused field whose view floats keeps the keyboard (the
/// window claims no focus, decision 12), and one whose view
/// neither floats nor paints hands it on.
#[gpui::test]
fn a_focused_field_whose_view_floats_keeps_the_keyboard_and_one_that_paints_nowhere_hands_it_on(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_field_in_a_panel(cx);
    let mut visual = float_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    assert_eq!(holder(&mut visual, &shell), "q");

    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-float-review").is_some(),
        "the view paints in the window"
    );
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "a focused field whose view floats keeps the keyboard"
    );

    // Docked while the rail's gate is off, the view paints nowhere.
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    cx.update(|cx| shell.update(cx, |shell, cx| shell.dock_panel("review", cx)));
    draw_a_frame(&mut visual);
    assert!(
        visual.debug_bounds("panel-view-search").is_none(),
        "the view paints nowhere"
    );
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "and hands the keyboard on"
    );
}

/// The floating layer is its own `if` between the band and the
/// dialog (decision 11), so the palette and every dialog cover it,
/// and it stands outside the palette's `else if` chain: a Panel
/// stays under a palette the way the rail does.
#[test]
fn the_floating_layer_sits_between_the_band_and_the_dialog() {
    let source = include_str!("../app_shell.rs");
    let production = source
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    let render = production
        .split("impl gpui::Render for Shell {\n")
        .nth(1)
        .expect("the Shell's render")
        .split("\nimpl Shell {\n")
        .next()
        .expect("the render's own");
    let band = render
        .find("        band = self.slide(band);\n")
        .expect("the slid band");
    let floating = render
        .find("            band = self.floating_overlay(band, cx);\n")
        .expect("the floating layer stands");
    let dialog = render
        .find("            band = self.dialog_overlay(band);\n")
        .expect("the dialog layer");
    let palette = render
        .find("            band = self.palette_overlay(band);\n")
        .expect("the palette layer");
    assert!(
        band < floating && floating < dialog && dialog < palette,
        "band, then the floating layer, then the dialog, then the palette"
    );
    assert_eq!(
        render[band..floating].trim(),
        "band = self.slide(band);\n        if !self.floating.is_empty() {",
        "the floating layer is its own `if`, on the slid band, on anything floating"
    );
    assert_eq!(
        render[floating..dialog].trim(),
        "band = self.floating_overlay(band, cx);\n        }\n        if self.dialog.is_some() {",
        "and it closes before the dialog's `if`: not in the palette's `else if` chain"
    );
}

/// A views report that brings the views back leaves the Panel
/// floating (decision 5); a report, or a sweep, that takes its
/// last member removes it (ruling 9); `reset_show_watch` leaves it
/// floating (ruling 22).
#[gpui::test]
fn a_floating_panel_stays_through_a_report_that_keeps_a_member_and_leaves_with_the_last(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let rows = cx.update(|cx| shell.read(cx).panel_views.clone());
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.note_panel_views(rows, cx);
        });
    });
    assert!(
        floats(cx, &shell, "review"),
        "the same rows again leave it floating"
    );
    cx.update(|cx| reset_show_watch(cx, &shell));
    assert!(
        floats(cx, &shell, "review"),
        "and so does the drop-down's hide and show"
    );

    // A sweep alone takes no member while the views stand.
    cx.update(|cx| shell.update(cx, |shell, _| shell.sweep_output_channels()));
    assert!(floats(cx, &shell, "review"));
    // The report that takes the last member.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.note_panel_views(Vec::new(), cx)));
    assert!(
        !floats(cx, &shell, "review"),
        "it leaves with its last member"
    );

    // A channel's Panel, floated, leaves with the sweep that takes it.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.open_output_channel("walk", "log", Some("review".to_owned()));
            shell.pop_out("review", cx);
        });
    });
    assert!(
        floats(cx, &shell, "review"),
        "the channel keeps it standing"
    );
    // The plugin leaves the scan, as a rescan sees: the sweep
    // that drops its channel drops the Panel.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.plugin_manifests.retain(|plugin| plugin.id != "walk");
            shell.sweep_output_channels();
        });
    });
    assert!(
        !floats(cx, &shell, "review"),
        "and the sweep that drops the channel drops the Panel"
    );
}

/// A declared Panel with no member, floated, shows the Kit's empty
/// state and its line (decision 10, the spec's open question 12).
#[gpui::test]
fn a_declared_memberless_panel_floated_shows_the_empty_state(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("panel-float-empty");
    let root = dir.0.join("plugins");
    let inbox = root.join("inbox");
    std::fs::create_dir_all(&inbox).expect("the plugin dir");
    std::fs::write(
        inbox.join("plugin.json"),
        r#"{ "activation": ["on_startup"], "panels": [{ "id": "inbox", "title": "Inbox" }] }"#,
    )
    .expect("the manifest writes");
    std::fs::write(inbox.join("plugin.lua"), "local d = require('dropterm')")
        .expect("the script writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(root, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panels
            .row("inbox")
            .is_some_and(|row| row.declared && row.members.is_empty())),
        "the declared Panel stands from its manifest, with no member"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("inbox", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    let window = visual
        .debug_bounds("panel-float-inbox")
        .expect("the window paints");
    assert!(
        visual.debug_bounds("panel-float-content-inbox").is_some()
            && visual
                .debug_bounds("panel-float-empty-inbox")
                .is_some_and(|empty| inside(empty, window)),
        "the content area shows the empty state inside the window"
    );
}
// --- a floating window drags, resizes, raises, and is remembered
// (panel-float, PF5) ---

/// The plugins dir of `shell_with_a_panel`, for the pins that
/// build their Shell over a chosen state file.
fn panel_plugins(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let walk = format!(
        "local d = require('dropterm')\n\
             d.panel_view('tasks', {{ container = 'right-rail', title = 'Tasks', panel = 'review' }}, function()\n\
             return {{ rows = {{ {{ text = 'ship the review' }} }} }}\n\
             end)\n\
             d.panel_view('notes', {{ container = 'right-rail', title = 'Notes', panel = 'review' }}, function()\n\
             return {{ rows = {{ {{ text = 'a note' }} }} }}\n\
             end)\n\
             d.panel_view('loose', {{ container = 'right-rail', title = 'Loose' }}, function()\n\
             return {{ rows = {{ {{ text = 'loose row' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let neighbor = "local d = require('dropterm')\n\
                         d.on('slot-event', function(p)\n\
                         if p.kind == 'press' then d.output('saw-press-' .. p.element_id) end\n\
                         end)\n\
                         d.on('wake', function(p)\n\
                         if p.n then d.output('woke-' .. tostring(p.n)) end\n\
                         end)";
    for (id, script) in [("neighbor", neighbor), ("walk", &walk)] {
        let plugin = root.join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join("plugin.lua"), script).expect("the fixture writes");
    }
    // `walk` declares its own Panel `float` (the loose view joins
    // it, its auto-Panel's id being the plugin's) and a command,
    // so the palette lists a script row before the Panel rows.
    std::fs::write(
        root.join("walk").join("plugin.json"),
        r#"{
                "activation": ["on_startup"],
                "commands": [{ "id": "greet", "description": "Greet" }],
                "panels": [{ "id": "walk", "title": "Walk", "on_summon": "float" }]
            }"#,
    )
    .expect("the manifest writes");
    (dir, root)
}

/// The `walk` and `neighbor` plugins' Shell over a chosen state
/// file, drained until every answer lands, the rail's gate on.
fn shell_over_panel_plugins(
    root: &std::path::Path,
    state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let shell = shell_over_plugins_with_state(root.to_path_buf(), state, cx);
    // The boot's wake carries nothing, as the output plugins'
    // helper's does: the listener names a wake only by its `n`.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 3),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            ["tasks", "notes", "loose"]
                .iter()
                .all(|view| shell.panel_rail.has_content(view))
        }),
        "the views' answers land"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    shell
}

/// A Shell over the `walk` and `neighbor` plugins and no state
/// file.
fn shell_with_a_panel(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (dir, root) = panel_plugins("panel-float");
    keep_scratch(dir);
    shell_over_panel_plugins(&root, &absent_panels_state(), cx)
}

/// The pointer's press on a left button, and a frame.
fn left_down(visual: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    visual.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(visual);
}

/// The pressed pointer's move to `to`, and a frame.
fn left_move(visual: &mut gpui::VisualTestContext, to: gpui::Point<gpui::Pixels>) {
    visual.simulate_mouse_move(
        to,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    draw_a_frame(visual);
}

/// The pointer's release at `at`, and a frame.
fn left_up(visual: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    visual.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(visual);
}

/// A window's painted bounds as `(x, y, w, h)`.
fn xywh(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
) -> (gpui::Pixels, gpui::Pixels, gpui::Pixels, gpui::Pixels) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    (
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.width,
        bounds.size.height,
    )
}

/// Whether a header drag is armed.
fn drag_armed(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> bool {
    cx.update(|cx| shell.read(cx).floating.drag().is_some())
}

/// The state file as it stands, parsed.
fn written_file(state: &std::path::Path) -> crate::panels::PanelsFile {
    let text = std::fs::read_to_string(state).expect("the file stands");
    crate::panels::PanelsFile::parse(&text).expect("the file parses")
}

/// The press, the moves, and the release of a header drag on
/// `selector`'s window: the press `press_in` from its origin, each
/// move a step of `travel`, the release at the last. The frames
/// between are painted.
fn drag_window(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
    press_in: gpui::Point<gpui::Pixels>,
    travel: &[(f32, f32)],
) {
    let (x, y, _, _) = xywh(visual, selector);
    let press = gpui::point(x + press_in.x, y + press_in.y);
    left_down(visual, press);
    let mut at = press;
    for (dx, dy) in travel {
        at = gpui::point(at.x + px(*dx), at.y + px(*dy));
        left_move(visual, at);
    }
    left_up(visual, at);
}

/// A header press, moves, and a release move the window by the
/// pointer's travel; the release writes `panels.ron` once, with
/// the entry and the bands; the other window never moves.
#[gpui::test]
fn a_header_drag_moves_the_window_and_its_release_writes_the_file_once(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-float-drag");
    let (dir, root) = panel_plugins("panel-float-drag");
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let review = xywh(&mut visual, "panel-float-review");
    let walk = xywh(&mut visual, "panel-float-walk");
    assert_eq!(
        (walk.0, walk.1),
        (px(480.), px(72.)),
        "the second first float, one cascade step in"
    );

    let press = gpui::point(walk.0 + px(100.), walk.1 + px(10.));
    left_down(&mut visual, press);
    assert!(drag_armed(cx, &shell), "the header's press arms the drag");
    let mid = gpui::point(press.x + px(30.), press.y + px(40.));
    left_move(&mut visual, mid);
    assert_eq!(
        (
            xywh(&mut visual, "panel-float-walk").0,
            xywh(&mut visual, "panel-float-walk").1
        ),
        (walk.0 + px(30.), walk.1 + px(40.)),
        "moves with no release move the window by the pointer's travel"
    );
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        review,
        "one window's drag never moves another"
    );
    assert!(!state.exists(), "and write nothing");

    left_up(&mut visual, mid);
    assert!(!drag_armed(cx, &shell), "the release ends the drag");
    assert!(
        !state.exists(),
        "the release queues the write; the tick performs it"
    );
    pump_panels(&shell, cx);
    let written = written_file(&state);
    assert_eq!(
        written.panels.get("walk").copied(),
        Some(crate::panels::PanelBounds {
            x: 510.,
            y: 112.,
            w: 480.,
            h: 320.
        }),
        "the entry, as the window stands"
    );
    assert_eq!(
        written.panels.len(),
        1,
        "the window that did not move is not written"
    );
    assert!(
        !written.bands.is_empty(),
        "and the bands ride the same file: {:?}",
        written.bands
    );
    let first = modified(&state);
    pump_panels(&shell, cx);
    assert_eq!(
        modified(&state),
        first,
        "nothing pending after it: no second write"
    );
}

/// A press on the dock button arms no drag: the Kit's Button stops
/// the press, and a press that slides off it is no click either.
#[gpui::test]
fn a_press_on_the_dock_button_arms_no_drag(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("walk", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    let before = xywh(&mut visual, "panel-float-walk");
    let dock = visual
        .debug_bounds("panel-float-dock-walk")
        .expect("the dock button paints");
    let press = dock.center();
    left_down(&mut visual, press);
    assert!(!drag_armed(cx, &shell), "the button's press arms nothing");
    let away = gpui::point(press.x - px(80.), press.y + px(60.));
    left_move(&mut visual, away);
    left_up(&mut visual, away);
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        before,
        "the window did not move"
    );
    assert!(
        floats(cx, &shell, "walk"),
        "and a press that slid off the button is no dock"
    );
}

/// The right edge's handle grows the width alone and the bottom
/// edge's the height alone, each clamped to the window's edge, and
/// each written at its release.
#[gpui::test]
fn the_right_edge_resizes_the_width_alone_and_the_bottom_edge_the_height_alone(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-float-resize");
    let (dir, root) = panel_plugins("panel-float-resize");
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    // One cascade step in, `walk` has the anchor's 16 px and its
    // own step of room to the right; at the anchor, the 16 alone.
    let (x, y, w, h) = xywh(&mut visual, "panel-float-walk");
    assert_eq!((x, y, w, h), (px(480.), px(72.), px(480.), px(320.)));

    // The right edge: the first move begins the drag where the
    // pointer stands; the next ones travel from there.
    let press = gpui::point(x + w - px(2.), y + px(100.));
    left_down(&mut visual, press);
    assert!(
        !drag_armed(cx, &shell),
        "a handle's press is no header drag"
    );
    left_move(&mut visual, gpui::point(press.x + px(10.), press.y));
    left_move(&mut visual, gpui::point(press.x + px(40.), press.y));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, w + px(30.), h),
        "the width alone, by the travel past the move that began the drag"
    );
    left_move(&mut visual, gpui::point(press.x + px(300.), press.y));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, px(520.), h),
        "and never past the drop-down's right edge: 1000 less the 480 it stands at"
    );
    assert!(!state.exists(), "a resize's moves write nothing");
    left_up(&mut visual, gpui::point(press.x + px(300.), press.y));
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("walk").copied(),
        Some(crate::panels::PanelBounds {
            x: 480.,
            y: 72.,
            w: 520.,
            h: 320.
        }),
        "written at its release"
    );

    // The bottom edge, from the window as it now stands.
    let (x, y, w, h) = xywh(&mut visual, "panel-float-walk");
    let press = gpui::point(x + px(100.), y + h - px(2.));
    left_down(&mut visual, press);
    left_move(&mut visual, gpui::point(press.x, press.y + px(10.)));
    left_move(&mut visual, gpui::point(press.x, press.y + px(60.)));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, w, h + px(50.)),
        "the height alone"
    );
    left_move(&mut visual, gpui::point(press.x, press.y - px(900.)));
    assert_eq!(
        xywh(&mut visual, "panel-float-walk"),
        (x, y, w, px(160.)),
        "and never under 160 tall"
    );
    left_up(&mut visual, gpui::point(press.x, press.y - px(900.)));
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("walk").copied(),
        Some(crate::panels::PanelBounds {
            x: 480.,
            y: 72.,
            w: 520.,
            h: 160.
        }),
        "written at its release"
    );
}

/// A press on the window behind brings it to the front, and still
/// reaches the row under the pointer.
#[gpui::test]
fn a_press_on_the_window_behind_brings_it_to_the_front_and_reaches_the_row(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let front = |cx: &mut gpui::TestAppContext| {
        cx.update(|cx| shell.read(cx).floating.floating().last().cloned())
    };
    assert_eq!(
        front(cx).as_deref(),
        Some("walk"),
        "the last floated stands in front"
    );
    // `review` stands at the anchor; `walk`, one step in, covers
    // all but its top and right strips. A press on `review`'s row
    // through the right strip reaches the window behind.
    let tasks = visual
        .debug_bounds("panel-view-tasks")
        .expect("review's tasks section paints");
    let walk = visual
        .debug_bounds("panel-float-walk")
        .expect("walk paints");
    let press = gpui::point(
        tasks.origin.x + tasks.size.width - px(12.),
        tasks.origin.y + tasks.size.height - px(4.),
    );
    assert!(
        press.x >= walk.origin.x + walk.size.width,
        "the press stands clear of the front window: {press:?} against {walk:?}"
    );
    left_down(&mut visual, press);
    left_up(&mut visual, press);
    assert_eq!(
        front(cx).as_deref(),
        Some("review"),
        "the press brought it to the front"
    );
    wake_the_host(&shell, cx, 1);
    assert!(drain_until(&mut visual, &shell, |shell| channel_stands(
        shell, "neighbor", "woke-1"
    )));
    let heard: Vec<String> = cx.update(|cx| {
        output_seats(shell.read(cx))
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| name.starts_with("saw-press"))
            .collect()
    });
    assert_eq!(
        heard,
        vec!["saw-press-0".to_owned()],
        "and reached the row under the pointer"
    );
}

/// A Shell built over a file with a stored entry floats that Panel
/// at the stored bounds, and floats nothing at construction.
#[gpui::test]
fn a_shell_over_a_file_with_a_stored_entry_floats_that_panel_at_the_stored_bounds(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-float-stored");
    let stored = crate::panels::PanelBounds {
        x: 100.,
        y: 120.,
        w: 400.,
        h: 300.,
    };
    let file = crate::panels::PanelsFile {
        version: crate::panels::PANELS_VERSION,
        bands: std::collections::BTreeMap::new(),
        panels: std::collections::BTreeMap::from([("review".to_owned(), stored)]),
    };
    std::fs::write(&state, file.encode()).expect("the file writes");
    let (dir, root) = panel_plugins("panel-float-stored");
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    assert!(
        cx.update(|cx| shell.read(cx).floating.is_empty()),
        "every Panel is docked at construction, whatever the file remembers"
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(100.), px(120.), px(400.), px(300.)),
        "at the stored bounds"
    );
}

/// A drag moves no focus and no drawer geometry: the active pane's
/// focus handle and the drop-down's inputs are the same before and
/// after, and the drawer's own drag never arms.
#[gpui::test]
fn a_drag_moves_no_focus_and_no_drawer_geometry(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("walk", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    let before = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.active_pane().map(|pane| pane.read(cx).focus_handle()),
            shell.inputs.geometry,
            shell
                .floating
                .live("walk", crate::panels::PanelSize { w: 1000., h: 800. }),
        )
    });
    drag_window(
        &mut visual,
        "panel-float-walk",
        gpui::point(px(100.), px(10.)),
        &[(60., 40.)],
    );
    let after = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.active_pane().map(|pane| pane.read(cx).focus_handle()),
            shell.inputs.geometry,
            shell
                .floating
                .live("walk", crate::panels::PanelSize { w: 1000., h: 800. }),
            shell.machine.drag.is_none(),
        )
    });
    assert_eq!(before.0, after.0, "the active pane's focus handle");
    assert_eq!(before.1, after.1, "the drawer's own geometry");
    assert_ne!(before.2, after.2, "while the window did move");
    assert!(after.3, "and the drawer's own drag never armed");
}
// --- the Panel rows, their chords, and the summon (panel-float, PF6) ---

/// The Panel rows of the shell's catalog, in catalog order.
fn catalog_panel_rows(
    cx: &mut gpui::TestAppContext,
    shell: &Entity<Shell>,
) -> Vec<dropterm::core::palette::Command> {
    cx.update(|cx| {
        shell
            .read(cx)
            .palette_catalog()
            .into_iter()
            .filter(|command| command.section == dropterm::core::palette::Section::PluginPanels)
            .collect()
    })
}

/// The Panel the reveal seat names, when one is set.
fn reveal_seat(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Option<String> {
    cx.update(|cx| {
        shell
            .read(cx)
            .reveal_flash
            .as_ref()
            .map(|(panel, _)| panel.clone())
    })
}

/// Whether `view`'s section wears the reveal ring, as the painters
/// read it.
fn wears(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, view: &str) -> bool {
    cx.update(|cx| shell.read(cx).section_flashes(view))
}

/// Summon `panel` through its row's door; the line it cost, if any.
fn summon(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, panel: &str) -> Option<String> {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.summon_panel(panel, cx)))
}

/// The catalog lists one row per standing Panel under `Plugin
/// panels`, titled with the Panel's title, unbound until bound, and
/// standing right after the script commands.
#[gpui::test]
fn the_catalog_lists_the_panel_rows_under_plugin_panels_after_the_script_commands(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let rows = catalog_panel_rows(cx, &shell);
    let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(ids, vec!["panel/review", "panel/walk"], "by Panel id");
    assert_eq!(
        labels,
        vec!["review", "Walk"],
        "the bare Panel by its id, the declared by its title"
    );
    assert!(
        rows.iter().all(|row| row.chord.is_none()),
        "unbound until the user binds one: {rows:?}"
    );
    for (row, panel) in rows.iter().zip(["review", "walk"]) {
        assert_eq!(
            row.verb,
            dropterm::core::palette::Verb::PanelSummon(panel.to_owned()),
            "the verb carries the Panel's own id"
        );
    }
    let catalog = cx.update(|cx| shell.read(cx).palette_catalog());
    let last_script = catalog
        .iter()
        .rposition(|command| command.section == dropterm::core::palette::Section::ScriptCommands)
        .expect("the script command stands");
    let first_panel = catalog
        .iter()
        .position(|command| command.section == dropterm::core::palette::Section::PluginPanels)
        .expect("the Panel rows stand");
    assert_eq!(
        first_panel,
        last_script + 1,
        "right after the script commands"
    );
}

/// A chord the user bound on `panel/<id>` shows on the row.
#[gpui::test]
fn a_bound_panel_row_shows_its_chord(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.custom_key_binds.insert(
                "panel/review".to_owned(),
                dropterm::core::keybinds::Binding {
                    modifiers: vec![
                        dropterm::core::keybinds::ModifierName::Ctrl,
                        dropterm::core::keybinds::ModifierName::Alt,
                    ],
                    key: "R".to_owned(),
                },
            );
        });
    });
    let rows = catalog_panel_rows(cx, &shell);
    assert_eq!(rows[0].chord.as_deref(), Some("Ctrl + Alt + R"));
    assert_eq!(rows[1].chord, None, "the other row stays unbound");
}

/// A `reveal` pick with the rail on flashes the Panel's members
/// alone, in the resolver's order, and no section's bounds move;
/// the rail scrolls the first flashing member into view.
#[gpui::test]
fn a_reveal_pick_with_the_rail_on_flashes_the_members_alone_and_nothing_moves(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(section_list(&["loose", "notes", "tasks"]));
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let before = three_sections(&mut visual);
    assert_eq!(
        summon(cx, &shell, "review"),
        None,
        "a standing Panel costs no line"
    );
    assert_eq!(reveal_seat(cx, &shell).as_deref(), Some("review"));
    assert!(
        !floats(cx, &shell, "review"),
        "the rail could show it, so it floats not"
    );
    assert!(
        wears(cx, &shell, "tasks") && wears(cx, &shell, "notes"),
        "the members wear the ring"
    );
    assert!(!wears(cx, &shell, "loose"), "and no other section does");
    draw_a_frame(&mut visual);
    assert_eq!(
        three_sections(&mut visual),
        before,
        "no section's bounds move"
    );
    // The painted children are `loose`, `notes`, `tasks`; the
    // first flashing member is `notes`, the second child, in the
    // right rail.
    assert_eq!(
        cx.update(|cx| shell.read(cx).reveal_scroll_index("review")),
        Some((PanelSeat::RightRail, 1)),
        "the rail scrolls the first member into view"
    );
}

/// The ring is gone once the instant passes: the tick clears the
/// seat with the rest of its flashes.
#[gpui::test]
fn the_ring_is_gone_once_the_instant_passes(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    summon(cx, &shell, "review");
    assert!(wears(cx, &shell, "tasks"));
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let until = &mut shell.reveal_flash.as_mut().expect("the seat stands").1;
            *until = Instant::now()
                .checked_sub(Duration::from_secs(1))
                .expect("now is more than a second past the epoch's clocks");
        });
    });
    cx.update(|cx| shell.update(cx, Shell::refresh_reveal_flash));
    assert_eq!(reveal_seat(cx, &shell), None, "the seat clears");
    assert!(!wears(cx, &shell, "tasks"), "and the ring with it");
}

/// With the rail off, a `reveal` pick floats the Panel and the
/// config is unchanged, field for field (ruling 24).
#[gpui::test]
fn with_the_rail_off_a_reveal_pick_floats_the_panel_and_the_config_is_unchanged(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let before = cx.update(|cx| shell.read(cx).config.clone());
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    let gated = cx.update(|cx| shell.read(cx).config.clone());
    summon(cx, &shell, "review");
    assert!(
        floats(cx, &shell, "review"),
        "nothing could show it, so it floats"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and nothing flashes");
    assert_eq!(
        cx.update(|cx| shell.read(cx).config.clone()),
        gated,
        "the config is unchanged, field for field"
    );
    assert_ne!(gated, before, "the fixture did turn the gate off");
}

/// The row toggles: a floating Panel's pick docks it, whatever its
/// act; a `float` Panel's pick floats it, the rail on or off.
#[gpui::test]
fn a_floating_panel_s_pick_docks_it_and_a_float_panel_s_pick_floats_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    summon(cx, &shell, "review");
    assert!(
        !floats(cx, &shell, "review"),
        "the pick docks a floating Panel"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and flashes nothing");

    summon(cx, &shell, "walk");
    assert!(
        floats(cx, &shell, "walk"),
        "a `float` Panel floats, the rail on"
    );
    summon(cx, &shell, "walk");
    assert!(!floats(cx, &shell, "walk"), "and its pick docks it again");

    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    summon(cx, &shell, "walk");
    assert!(
        floats(cx, &shell, "walk"),
        "the rail off, it floats the same"
    );
}

/// A row whose Panel is gone costs one line and moves nothing.
#[gpui::test]
fn a_row_whose_panel_is_gone_costs_one_line_and_moves_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    assert_eq!(
        summon(cx, &shell, "gone").as_deref(),
        Some("dropterm: panels: no panel 'gone' stands")
    );
    assert!(cx.update(|cx| shell.read(cx).floating.is_empty()));
    assert_eq!(reveal_seat(cx, &shell), None);
}

/// The chord's road: a `PanelSummon` the keyboard hands up lands in
/// `shell_verb`, whose arm is the summon, the funnel the pick rides
/// too (`palette::route` pins the pick's half).
#[gpui::test]
fn a_panel_summon_verb_reaches_the_summon_through_the_shell_verb_funnel(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    let mut visual = draw_float_probe(&shell, cx);
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(
                &crate::terminal::input::TermAction::PanelSummon("review".to_owned()),
                TabId(1),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        reveal_seat(cx, &shell).as_deref(),
        Some("review"),
        "the verb reached the summon"
    );
}

/// The numbered seat activates its own tab: seat 1 is the first
/// tab — 1-based, the registry labels' and the docs' contract —
/// and seat 3 the third. The dispatch once fed the 1-based slot
/// to the 0-based keybind helper, so every seat landed one tab
/// right of its own (the press the fold let through made it
/// visible).
#[gpui::test]
fn the_numbered_seat_activates_its_one_based_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "seat-one-based", 3);
    let mut visual = draw_float_probe(&shell, cx);
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(
                &crate::terminal::input::TermAction::ActivateTab(1),
                TabId(0),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.active_index()),
        0,
        "seat 1 activates the first tab"
    );
    visual.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.shell_verb(
                &crate::terminal::input::TermAction::ActivateTab(3),
                TabId(0),
                window,
                cx,
            );
        });
    });
    assert_eq!(
        cx.update(|cx| shell.read(cx).tabs.active_index()),
        2,
        "seat 3 activates the third tab"
    );
}

// --- the wake (panel-float, PF8) ---

/// A plugins dir holding three: the eager `boot`, whose sentinel
/// channel says its load ran; the `neighbor` wake marker; and the
/// lazy `inbox`, declaring the Panel `inbox` and seating one view
/// in it, which loads only once woken.
fn wake_plugins(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let root = dir.0.join("plugins");
    let write = |id: &str, file: &str, text: &str| {
        let plugin = root.join(id);
        std::fs::create_dir_all(&plugin).expect("the plugin dir");
        std::fs::write(plugin.join(file), text).expect("the fixture writes");
    };
    write(
        "boot",
        "plugin.lua",
        "local d = require('dropterm')\nd.output('zz-sentinel')",
    );
    write(
        "neighbor",
        "plugin.lua",
        "local d = require('dropterm')\nd.on('wake', function(p)\nif p.n then d.output('woke-' .. tostring(p.n)) end\nend)",
    );
    write(
        "inbox",
        "plugin.json",
        r#"{ "panels": [{ "id": "inbox", "title": "Inbox" }] }"#,
    );
    write(
        "inbox",
        "plugin.lua",
        "local d = require('dropterm')\n\
             d.panel_view('mail', { container = 'right-rail', title = 'Mail', panel = 'inbox' }, function()\n\
             return { rows = { { text = 'a letter' } } }\n\
             end)",
    );
    (dir, root)
}

/// A Shell over `wake_plugins`, drained past its boot report:
/// `inbox` stands declared and memberless, its plugin asleep, the
/// rail's gate on.
fn shell_over_a_sleeping_declarer(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (dir, root) = wake_plugins("panel-float-wake");
    keep_scratch(dir);
    shell_over_wake_plugins(&root, cx)
}

/// [`shell_over_a_sleeping_declarer`] over a plugins dir the pin
/// added to (panel-verbs): the same drains, the caller's load
/// riding the boot's.
fn shell_over_wake_plugins(root: &std::path::Path, cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let shell = shell_over_plugins(root.to_path_buf(), cx);
    wake_the_host(&shell, cx, 0);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the boot's load ran: the sentinel channel stands"
    );
    // The host is serial: once the marker's channel stands, the
    // boot's views report has landed too.
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "neighbor", "woke-1"
        )),
        "the boot's report landed behind the wake marker"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    cx.update(|cx| {
        let shell = shell.read(cx);
        let inbox = shell
            .panels
            .row("inbox")
            .expect("the declared Panel stands");
        assert!(
            inbox.declared && inbox.members.is_empty(),
            "memberless: {inbox:?}"
        );
        assert!(
            shell.panel_views.is_empty(),
            "its plugin is asleep: no view is registered"
        );
    });
    shell
}

/// The ids parked on a wake, read off the shell.
fn parked(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Vec<String> {
    cx.update(|cx| shell.read(cx).pending_summons.keys().cloned().collect())
}

/// Hand the shell a views report carrying the rows it already
/// holds: a bare report's shape.
fn bare_report(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) {
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let views = shell.panel_views.clone();
            shell.note_panel_views(views, cx);
        });
    });
}

/// The summon of a declared, memberless Panel parks and wakes its
/// declarer; the report that follows performs the summon once, with
/// the view the declarer seated, and the report after performs
/// nothing.
#[gpui::test]
fn a_memberless_panel_s_summon_wakes_its_declarer_and_performs_once_at_the_report(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_sleeping_declarer(cx);
    assert_eq!(
        summon(cx, &shell, "inbox"),
        None,
        "a standing Panel costs no line"
    );
    assert_eq!(
        parked(cx, &shell),
        vec!["inbox".to_owned()],
        "parked on the wake"
    );
    assert!(
        !floats(cx, &shell, "inbox") && reveal_seat(cx, &shell).is_none(),
        "and nothing moves before the report"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.pending_summons.is_empty()),
        "the report that follows the wake performs the parked summon"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.panels.row("inbox").map(|row| row.members.len()),
            Some(1),
            "the declarer's view joined the Panel"
        );
    });
    // The view's content comes from the ask, which a paneless
    // shell has no pump to send: nothing paints yet, so `reveal`
    // falls back to floating (ruling 24). The float is the one
    // performance; a second would dock it.
    assert!(
        floats(cx, &shell, "inbox"),
        "performed once: floated, its one view still without content"
    );
    bare_report(cx, &shell);
    assert!(
        floats(cx, &shell, "inbox"),
        "and not again at the report after: a second summon would have docked it"
    );
}

/// A Panel with members summons at once and sends no wake.
#[gpui::test]
fn a_panel_with_members_sends_no_wake(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel(cx);
    // The bare `review` and the declared `walk` alike: a declared
    // Panel with a member wakes nobody.
    summon(cx, &shell, "review");
    summon(cx, &shell, "walk");
    assert!(parked(cx, &shell).is_empty(), "nothing is parked");
    assert_eq!(
        reveal_seat(cx, &shell).as_deref(),
        Some("review"),
        "the first summoned at once"
    );
    assert!(
        floats(cx, &shell, "walk"),
        "and the second, a `float` Panel, floated at once"
    );
}

/// A report that brings no member, then the real one, still
/// performs one summon: the bare report floats the memberless Panel
/// once onto its empty state, and the real report after it performs
/// nothing more.
#[gpui::test]
fn a_panel_that_stays_memberless_floats_once_onto_its_empty_state(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_a_sleeping_declarer(cx);
    summon(cx, &shell, "inbox");
    assert_eq!(parked(cx, &shell), vec!["inbox".to_owned()]);
    // The bare report: nothing to paint, so the reveal floats.
    bare_report(cx, &shell);
    assert!(
        floats(cx, &shell, "inbox"),
        "floated once onto its empty state"
    );
    assert!(parked(cx, &shell).is_empty(), "and the summon is spent");
    assert!(reveal_seat(cx, &shell).is_none(), "floated, not flashed");
    // The real report, behind the wake the summon sent: the view
    // joins the floating Panel, and nothing performs a second time.
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panels
                .row("inbox")
                .is_some_and(|row| !row.members.is_empty())
        }),
        "the declarer's view joins"
    );
    assert!(floats(cx, &shell, "inbox"), "still the one float");
    assert!(reveal_seat(cx, &shell).is_none(), "and no flash after it");
    bare_report(cx, &shell);
    assert!(floats(cx, &shell, "inbox") && reveal_seat(cx, &shell).is_none());
}

// --- the Panel calls through the shell (panel-verbs spec) ---

/// `panel_plugins`' dir plus the eager `caller`, whose `go`
/// handler runs `body`.
fn panel_call_plugins(tag: &str, body: &str) -> (ScratchDir, std::path::PathBuf) {
    let (dir, root) = panel_plugins(tag);
    let caller = root.join("caller");
    std::fs::create_dir_all(&caller).expect("the plugin dir");
    std::fs::write(
        caller.join("plugin.lua"),
        format!("local d = require('dropterm')\nd.on('go', function(p)\n{body}\nend)"),
    )
    .expect("the fixture writes");
    (dir, root)
}

/// A Shell over `panel_plugins`' dir and no state file, the rail's
/// gate on, never told to `go`: the twin a pin moves by hand.
fn shell_with_a_panel_and_no_caller(tag: &str, cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let (dir, root) = panel_plugins(tag);
    keep_scratch(dir);
    shell_over_panel_plugins(&root, &absent_panels_state(), cx)
}

/// A Shell over `panel_call_plugins` and no state file, the rail's
/// gate on, drained past its load.
fn shell_with_a_panel_caller(
    tag: &str,
    body: &str,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let (dir, root) = panel_call_plugins(tag, body);
    keep_scratch(dir);
    shell_over_panel_plugins(&root, &absent_panels_state(), cx)
}

/// The `wake` event over the real host, with a payload: the boot's
/// first work item, so the loads run.
fn wake_the_host_with(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    payload: serde_json::Value,
) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload,
                });
        });
    });
}

/// The `go` event over the real host, with a payload.
fn go_with(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, payload: serde_json::Value) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "go".to_owned(),
                    payload,
                });
        });
    });
}

/// The floating list, front last.
fn floating_list(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> Vec<String> {
    cx.update(|cx| shell.read(cx).floating.floating().to_vec())
}

/// What a move leaves in the shell: the floating list, the
/// standing Panels, the rail's views with whether each has
/// content, and the rail's two gap lines as the next tick would
/// say them.
type MoveLeaves = (
    Vec<String>,
    crate::panels::PanelRegistry,
    Vec<(String, bool)>,
    Vec<String>,
);

fn after_a_move(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>) -> MoveLeaves {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let rail = shell
                .panel_rail
                .rail_views()
                .into_iter()
                .map(|view| {
                    let content = shell.panel_rail.has_content(&view.id);
                    (view.id, content)
                })
                .collect();
            (
                shell.floating.floating().to_vec(),
                shell.panels.clone(),
                rail,
                shell.note_rail_sections(),
            )
        })
    })
}

/// A `float` call leaves the shell as the pop-out icon's `pop_out`
/// does, and a `dock` call as the dock button's `dock_panel` does:
/// the floating list, the Panels, the rail's views and their
/// content, and the two gap lines all read the same on a twin
/// shell moved by hand.
#[gpui::test]
fn a_panel_call_leaves_the_shell_as_the_buttons_do(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let by_call = shell_with_a_panel_caller(
        "panel-call-twins-call",
        "if p.step == 'float' then d.panels.float('review'); d.panels.float('walk')\n\
             elseif p.step == 'dock' then d.panels.dock('walk') end",
        cx,
    );
    let by_hand = shell_with_a_panel_and_no_caller("panel-call-twins-hand", cx);
    for shell in [&by_call, &by_hand] {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.config.panel_rail_sections = Some(section_list(&["loose", "notes", "tasks"]));
                // The gap lines' first word, had before the move.
                shell.note_rail_sections();
            });
        });
    }
    // Each batch ends on a call whose effect only it leaves, so
    // the drain reads the batch whole.
    let float = || serde_json::json!({ "step": "float" });
    let dock = || serde_json::json!({ "step": "dock" });
    go_with(&by_call, cx, float());
    assert!(
        drain_until(cx, &by_call, |shell| shell.floating.floating().len() == 2),
        "the two floats landed"
    );
    go_with(&by_call, cx, dock());
    assert!(
        drain_until(cx, &by_call, |shell| shell.floating.floating().len() == 1),
        "and the dock behind them"
    );
    cx.update(|cx| {
        by_hand.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
            shell.dock_panel("walk", cx);
        });
    });
    assert_eq!(
        floating_list(cx, &by_call),
        vec!["review".to_owned()],
        "the calls float review and leave walk docked"
    );
    assert_eq!(
        floating_list(cx, &by_hand),
        vec!["review".to_owned()],
        "so do the buttons"
    );
    let called = after_a_move(cx, &by_call);
    let pressed = after_a_move(cx, &by_hand);
    assert_eq!(
        called, pressed,
        "the call and the button leave the same shell"
    );
    assert_eq!(called.3, Vec::<String>::new(), "a float is no gap");
}

/// `open` performs the declared act and never docks: with the rail
/// on, a `reveal` Panel flashes and a `float` Panel pops out; with
/// the rail off, the `reveal` Panel floats. On a floating Panel
/// `open` raises it and leaves it floating, where the row's summon
/// on the same state docks it.
#[gpui::test]
fn a_panel_call_open_performs_the_declared_act_and_never_docks(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel_caller(
        "panel-call-open",
        "if p.act == 'review' then d.panels.open('review')\n\
             elseif p.act == 'walk' then d.panels.open('walk') end",
        cx,
    );
    let review = || serde_json::json!({ "act": "review" });
    let walk = || serde_json::json!({ "act": "walk" });

    go_with(&shell, cx, review());
    assert!(
        drain_until(cx, &shell, |shell| shell.reveal_flash.is_some()),
        "the rail on, the call reveals"
    );
    assert_eq!(reveal_seat(cx, &shell).as_deref(), Some("review"));
    assert!(!floats(cx, &shell, "review"), "and floats nothing");
    // The reveal's seat outlives its ring; clear it so the next
    // half's "nothing flashes" reads this call alone.
    cx.update(|cx| shell.update(cx, |shell, _| shell.reveal_flash = None));

    go_with(&shell, cx, walk());
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("walk")),
        "a `float` Panel's call floats it, the rail on"
    );

    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    go_with(&shell, cx, review());
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the rail off, nothing could show it: the call floats"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and nothing flashes");

    // Both floating, `walk` in front: the call raises `review`
    // and docks nothing.
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("walk", cx);
            shell.reveal_flash = None;
        });
    });
    assert_eq!(
        floating_list(cx, &shell),
        vec!["review".to_owned(), "walk".to_owned()],
        "walk in front"
    );
    go_with(&shell, cx, review());
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .floating
                .floating()
                .last()
                .is_some_and(|front| front == "review")
        }),
        "the call raises review"
    );
    assert_eq!(
        floating_list(cx, &shell),
        vec!["walk".to_owned(), "review".to_owned()],
        "both floating, review in front: open never docks"
    );
    assert_eq!(reveal_seat(cx, &shell), None);

    // The row on the same state: its pick docks.
    summon(cx, &shell, "review");
    assert!(
        !floats(cx, &shell, "review") && floats(cx, &shell, "walk"),
        "where the row's summon docks it"
    );
}

/// `dock` on a docked Panel changes nothing and writes nothing: no
/// window, no reveal, and no state file.
#[gpui::test]
fn a_panel_call_dock_on_a_docked_panel_changes_nothing_and_writes_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-call-dock");
    let (dir, root) = panel_call_plugins(
        "panel-call-dock",
        "d.panels.dock('review')\nd.output('docked')",
    );
    keep_scratch(dir);
    let shell = shell_over_panel_plugins(&root, &state, cx);
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "caller", "docked"
        )),
        "the call landed behind the load"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(shell.floating.is_empty(), "nothing floats");
        assert!(shell.reveal_flash.is_none(), "nothing flashes");
        assert!(shell.bands_due.is_none(), "nothing is due to write");
    });
    assert!(!state.exists(), "and no state file was written");
}

/// A call from a `slot-event` handler (a row's press) and from a
/// panel view's handler (its ask) lands in the shell, where the
/// `send_text` beside each call has no ctx tab and drops: the
/// press floats the Panel, the ask docks it again.
#[gpui::test]
fn a_panel_call_from_a_press_handler_and_from_a_view_handler_lands(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (dir, root) = panel_plugins("panel-call-handlers");
    keep_scratch(dir);
    std::fs::create_dir_all(root.join("caller")).expect("the plugin dir");
    std::fs::write(
        root.join("caller").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('slot-event', function(p)\n\
             if p.kind == 'press' then\n\
             d.send_text('nope')\n\
             d.panels.float('review')\n\
             d.output('pressed')\n\
             end\n\
             end)\n\
             d.panel_view('asked', { container = 'right-rail', title = 'Asked' }, function()\n\
             d.send_text('nope')\n\
             d.panels.dock('review')\n\
             return { rows = { { text = 'asked row' } } }\n\
             end)",
    )
    .expect("the fixture writes");
    let shell = shell_over_plugins(root, cx);
    // The boot's wake, as `shell_over_panel_plugins` sends it.
    wake_the_host_with(&shell, cx, serde_json::json!({}));
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_views.len() == 4),
        "the registry's report lands: the fixture's three and the caller's"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell.panel_rail.has_content("asked")),
        "the boot ask ran the view's handler once, on a docked Panel"
    );
    assert!(!floats(cx, &shell, "review"));

    // A row's press, the rail's own event.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.emit_slot_event(&dropterm::core::slots::SlotEvent {
                surface: "rail".to_owned(),
                slot: "tasks".to_owned(),
                element_id: "0".to_owned(),
                kind: "press".to_owned(),
                request_id: None,
                value: None,
            });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell, "caller", "pressed"
        )),
        "the press's handler ran to its channel"
    );
    assert!(
        floats(cx, &shell, "review"),
        "and its call floated the Panel"
    );

    // The view's ask, on the next show.
    show_the_surface(&shell, cx);
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| !shell.floating.floats("review")),
        "the ask's call docks the Panel"
    );
}

/// `float` on a declared, memberless Panel parks the float and
/// wakes its sleeping declarer; the report that follows floats
/// the Panel, the rail on. `dock` on the same Panel parks nothing
/// and wakes nobody: the declarer stays asleep.
#[gpui::test]
fn a_panel_call_float_on_a_sleeping_declarer_s_panel_parks_the_float_and_wakes_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (dir, root) = wake_plugins("panel-call-wake");
    std::fs::create_dir_all(root.join("caller")).expect("the plugin dir");
    std::fs::write(
        root.join("caller").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('dock', function() d.panels.dock('inbox'); d.output('docked') end)\n\
             d.on('float', function() d.panels.float('inbox') end)",
    )
    .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_wake_plugins(&root, cx);

    let docked = |shell: &Shell| channel_stands(shell, "caller", "docked");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "dock".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(drain_until(cx, &shell, docked), "the dock call landed");
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(shell.pending_summons.is_empty(), "dock parks nothing");
        assert!(
            shell.panel_views.is_empty(),
            "and wakes nobody: the declarer is still asleep, no view reported"
        );
    });

    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "float".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| !shell.pending_summons.is_empty()),
        "the float parks on the wake"
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell
                .pending_summons
                .iter()
                .map(|(id, kind)| (id.clone(), *kind))
                .collect::<Vec<_>>(),
            vec![("inbox".to_owned(), Parked::Float(None))],
            "parked with its kind, and no suggestion"
        );
    });
    assert!(
        !floats(cx, &shell, "inbox"),
        "and nothing moves before the report"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.pending_summons.is_empty()),
        "the report that follows the wake performs the parked float"
    );
    assert!(
        floats(cx, &shell, "inbox"),
        "floated, the rail on: whatever the declared act"
    );
    assert_eq!(reveal_seat(cx, &shell), None, "and not flashed");
}

/// A call naming a Panel the registry lost costs one line and
/// moves nothing. The line goes to stdout, so the pin reads the
/// source, as the tab verbs' does.
#[gpui::test]
fn a_panel_call_naming_a_lost_panel_costs_one_line_and_moves_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_panel_and_no_caller("panel-call-lost", cx);
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            for call in [
                dropterm::core::lua_host::PanelCall::Float,
                dropterm::core::lua_host::PanelCall::Open,
                dropterm::core::lua_host::PanelCall::Dock,
            ] {
                shell.apply_panel_verb(call, "gone", None, cx);
            }
        });
    });
    assert!(cx.update(|cx| shell.read(cx).floating.is_empty()));
    assert_eq!(reveal_seat(cx, &shell), None);
    assert!(
        cx.update(|cx| shell.read(cx).pending_summons.is_empty()),
        "a lost Panel wakes nobody"
    );
    let production = include_str!("../app_shell.rs")
        .split("\nmod tests {")
        .next()
        .expect("the production half");
    assert!(
        production.contains("dropterm: panels: {} dropped: no panel '{id}' stands"),
        "the shell's one refusal is one line"
    );
}

/// The mirror's push sends the registry's ids, in row order, when
/// they changed, and nothing when they did not: a hand-fed carry
/// survives a push with no change, and a Shell whose registry is
/// empty never spawns the host over it.
#[gpui::test]
fn a_panel_call_mirror_push_sends_a_change_and_nothing_otherwise(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (empty_dir, root) = panel_call_plugins("panel-push-empty", "unused");
    std::fs::remove_dir_all(root.join("walk")).expect("the fixture's plugins leave");
    std::fs::remove_dir_all(root.join("neighbor")).expect("the fixture's plugins leave");
    let empty_shell = shell_over_plugins(root, cx);
    keep_scratch(empty_dir);
    for _ in 0..2 {
        cx.update(|cx| empty_shell.update(cx, |shell, _| Shell::push_panels_mirror(shell)));
    }
    assert!(
        !cx.update(|cx| empty_shell.read(cx).lua_host.spawned()),
        "an empty registry pushes nothing: the host stays dormant"
    );

    let (dir, root) = panel_call_plugins(
        "panel-push",
        "if d.panels.open('ghost') then d.output('ghost-stands') end",
    );
    std::fs::remove_dir_all(root.join("walk")).expect("the fixture's plugins leave");
    std::fs::remove_dir_all(root.join("neighbor")).expect("the fixture's plugins leave");
    std::fs::create_dir_all(root.join("dev")).expect("the plugin dir");
    std::fs::write(
        root.join("dev").join("plugin.json"),
        r#"{ "panels": [{ "id": "dev", "title": "Dev" }] }"#,
    )
    .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_plugins(root, cx);
    assert!(
        !cx.update(|cx| shell.read(cx).lua_host.spawned()),
        "nothing was sent at construction"
    );
    cx.update(|cx| shell.update(cx, |shell, _| Shell::push_panels_mirror(shell)));
    assert_eq!(
        cx.update(|cx| shell.read(cx).panels_mirror.clone()),
        vec!["dev".to_owned()],
        "the registry's ids, in row order: the declared Panel alone"
    );
    assert!(
        cx.update(|cx| shell.read(cx).lua_host.spawned()),
        "the change crossed: the push is the host's first work item"
    );
    // A carry fed by hand, with an id the registry never held.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::PanelsSync {
                    panels: vec!["dev".to_owned(), "ghost".to_owned()],
                });
            // The tick's push again: no change, so nothing crosses.
            Shell::push_panels_mirror(shell);
        });
    });
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| channel_stands(
            shell,
            "caller",
            "ghost-stands"
        )),
        "no redundant push replaced the carry: the hand-fed id still stands"
    );
}

// --- the suggestion through the shell (panel-verbs, PV3) ---

/// The caller's `go` body: a `float` of `review` with the bounds
/// `text` suggests.
fn suggesting(text: &str) -> String {
    format!("d.panels.float('review', {text})")
}

/// The suggested place of the pins: 40 by 48, 560 by 320.
const ASKED: crate::panels::PanelBounds = crate::panels::PanelBounds {
    x: 40.,
    y: 48.,
    w: 560.,
    h: 320.,
};

/// A Shell over `panel_call_plugins` and a chosen state file,
/// drained past its load.
fn shell_with_a_suggesting_caller(
    tag: &str,
    body: &str,
    state: &std::path::Path,
    cx: &mut gpui::TestAppContext,
) -> Entity<Shell> {
    let (dir, root) = panel_call_plugins(tag, body);
    keep_scratch(dir);
    shell_over_panel_plugins(&root, state, cx)
}

/// A call that floats a docked Panel opens the window at the
/// suggested bounds, and the state file is written once with the
/// entry; the same call after a dock writes nothing and floats
/// the Panel at the suggestion again.
#[gpui::test]
fn a_panel_call_suggestion_places_the_first_open_and_is_written_once(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-place");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-place",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(40.), px(48.), px(560.), px(320.)),
        "at the suggestion"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_some()),
        "the entry is due to write"
    );
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("review").copied(),
        Some(ASKED),
        "the file holds the suggestion"
    );
    let once = modified(&state);
    pump_panels(&shell, cx);
    assert_eq!(
        modified(&state),
        once,
        "nothing pending after it: written once"
    );

    // Docked by the button, then the same call again.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.dock_panel("review", cx)));
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "and floats it again"
    );
    draw_a_frame(&mut visual);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(40.), px(48.), px(560.), px(320.)),
        "at the suggestion again: its entry stands"
    );
    pump_panels(&shell, cx);
    assert_eq!(modified(&state), once, "and writes nothing");
}

/// A suggestion is clamped at paint, like every geometry, and the
/// file holds what the plugin asked.
#[gpui::test]
fn a_panel_call_suggestion_is_clamped_at_paint_and_the_file_holds_what_was_asked(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-clamp");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-clamp",
        &suggesting("{ x = -50, y = 48, width = 100, height = 320 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(0.), px(48.), px(240.), px(320.)),
        "a place off the left edge paints at 0, a width under the minimum at 240"
    );
    pump_panels(&shell, cx);
    assert_eq!(
        written_file(&state).panels.get("review").copied(),
        Some(crate::panels::PanelBounds {
            x: -50.,
            y: 48.,
            w: 100.,
            h: 320.
        }),
        "the file holds what was asked, unclamped"
    );
}

/// A suggestion on a floating Panel raises it and moves nothing:
/// the window stays where it was and nothing is written.
#[gpui::test]
fn a_panel_call_suggestion_on_a_floating_panel_raises_it_and_moves_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-floating");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-floating",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.pop_out("review", cx);
            shell.pop_out("walk", cx);
        });
    });
    let mut visual = draw_float_probe(&shell, cx);
    let before = xywh(&mut visual, "panel-float-review");
    assert_eq!(
        before,
        (px(504.), px(48.), px(480.), px(320.)),
        "the cascade's place, `walk` in front"
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell
            .floating
            .floating()
            .last()
            .is_some_and(|front| front == "review")),
        "raised to the front"
    );
    draw_a_frame(&mut visual);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        before,
        "and never moves"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "nothing to write"
    );
    assert!(!state.exists(), "and no file");
}

/// A suggestion loses to the file's entry: the window opens where
/// the file remembers and the file stands.
#[gpui::test]
fn a_panel_call_suggestion_loses_to_the_file_s_entry(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-filed");
    let remembered = crate::panels::PanelBounds {
        x: 100.,
        y: 120.,
        w: 400.,
        h: 300.,
    };
    let mut file = crate::panels::PanelsFile::default();
    file.panels.insert("review".to_owned(), remembered);
    std::fs::write(&state, file.encode()).expect("the state file writes");
    let before = modified(&state);
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-filed",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(100.), px(120.), px(400.), px(300.)),
        "the file's entry wins"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "nothing to write"
    );
    pump_panels(&shell, cx);
    assert_eq!(modified(&state), before, "and the file stands");
}

/// A suggestion loses to the user's drag: after a drag and a dock,
/// a call with a suggestion floats the Panel where the drag left
/// it.
#[gpui::test]
fn a_panel_call_suggestion_loses_to_the_user_s_drag(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-drag");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-drag",
        &suggesting("{ x = 40, y = 48, width = 560, height = 320 }"),
        &state,
        cx,
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.pop_out("review", cx)));
    let mut visual = draw_float_probe(&shell, cx);
    drag_window(
        &mut visual,
        "panel-float-review",
        gpui::point(px(100.), px(10.)),
        // 30 px right asks for x = 534; a 480-wide window in a
        // 1000-wide drop-down stops at 520.
        &[(30., 40.)],
    );
    cx.update(|cx| shell.update(cx, |shell, cx| shell.dock_panel("review", cx)));
    pump_panels(&shell, cx);
    let after_the_drag = modified(&state);
    assert_eq!(
        written_file(&state).panels.get("review").copied(),
        Some(crate::panels::PanelBounds {
            x: 520.,
            y: 88.,
            w: 480.,
            h: 320.
        }),
        "the drag's entry is the file's, the drag clamped at the window's edge"
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    draw_a_frame(&mut visual);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(520.), px(88.), px(480.), px(320.)),
        "where the drag left it, not at the suggestion"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "the suggestion wrote nothing"
    );
    assert_eq!(modified(&state), after_the_drag, "and the file stands");
}

/// A suggestion on a reveal is dropped: the members flash where
/// they stand and no file is written.
#[gpui::test]
fn a_panel_call_suggestion_on_a_reveal_writes_no_file(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-reveal");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-reveal",
        "d.panels.open('review', { x = 40, y = 48, width = 560, height = 320 })",
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.reveal_flash.is_some()),
        "the rail on, the call reveals"
    );
    assert!(!floats(cx, &shell, "review"), "and floats nothing");
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "the suggestion wrote nothing"
    );
    assert!(!state.exists(), "and no file");
}

/// A malformed suggestion floats the Panel where the cascade puts
/// it and writes nothing.
#[gpui::test]
fn a_panel_call_suggestion_that_is_malformed_floats_at_the_cascade_and_writes_nothing(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let (_dir, state) = band_state_scratch("panel-suggestion-malformed");
    let shell = shell_with_a_suggesting_caller(
        "panel-suggestion-malformed",
        &suggesting("{ x = 40 }"),
        &state,
        cx,
    );
    run_go(&shell, cx);
    assert!(
        drain_until(cx, &shell, |shell| shell.floating.floats("review")),
        "the call floats review"
    );
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-review"),
        (px(504.), px(48.), px(480.), px(320.)),
        "the cascade's first place"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_none()),
        "nothing to write"
    );
    assert!(!state.exists(), "and no file");
}

/// A parked `float` carries its suggestion, and the report's float
/// opens at it.
#[gpui::test]
fn a_panel_call_parked_float_carries_its_suggestion(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let (dir, root) = wake_plugins("panel-suggestion-parked");
    std::fs::create_dir_all(root.join("caller")).expect("the plugin dir");
    std::fs::write(
        root.join("caller").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('float', function()\n\
             d.panels.float('inbox', { x = 40, y = 48, width = 560, height = 320 })\n\
             end)",
    )
    .expect("the fixture writes");
    keep_scratch(dir);
    let shell = shell_over_wake_plugins(&root, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "float".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
    assert!(
        drain_until(cx, &shell, |shell| !shell.pending_summons.is_empty()),
        "the float parks on the wake"
    );
    let parked: Vec<(String, Parked)> = cx.update(|cx| {
        shell
            .read(cx)
            .pending_summons
            .iter()
            .map(|(id, parked)| (id.clone(), *parked))
            .collect()
    });
    assert_eq!(
        parked,
        vec![(
            "inbox".to_owned(),
            Parked::Float(Some(dropterm::core::lua_host::PanelSuggestion {
                x: 40.,
                y: 48.,
                w: 560.,
                h: 320.
            }))
        )],
        "parked with its kind and its suggestion"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell.pending_summons.is_empty()),
        "the report that follows the wake performs the parked float"
    );
    assert!(floats(cx, &shell, "inbox"), "floated");
    let mut visual = draw_float_probe(&shell, cx);
    assert_eq!(
        xywh(&mut visual, "panel-float-inbox"),
        (px(40.), px(48.), px(560.), px(320.)),
        "the report's float opens at the suggestion"
    );
    assert!(
        cx.update(|cx| shell.read(cx).bands_due.is_some()),
        "and the entry is due to write"
    );
}

// --- the pane's own profile on the options pass (per-profile
// settings, profile-pane-options O3) ---

/// A paneless Shell over one profile, `sh`, with three tabs: the
/// first under it, the second plain, the third under `ghost`, a
/// name the live config no longer carries (deleted, or
/// hand-edited away).
fn shell_with_a_profile_tab(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    let shell = shell_with_tabs(cx, tag, 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![sh_profile()];
            // The extended completions tier stays off: the echo's
            // reload reads the machine's installed table when it
            // is on, and its first parse runs to seconds — the pin
            // is the options pass, not the tier.
            shell.config.autosuggestions_completions_extended = false;
            let ids: [TabId; 3] = std::array::from_fn(|index| shell.tabs.records()[index].id);
            shell
                .tabs
                .note_spawn_facts(ids[0], Some("sh".to_owned()), false);
            shell
                .tabs
                .note_spawn_facts(ids[2], Some("ghost".to_owned()), false);
        });
    });
    shell
}

/// A `shell_with_a_profile_tab` fleet's ids, strip order: the tab
/// under `sh`, the plain tab, the tab under the dangling `ghost`.
fn profile_tab_ids(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> [TabId; 3] {
    cx.update(|cx| std::array::from_fn(|index| shell.read(cx).tabs.records()[index].id))
}

/// The echo's landed table: the tick's completion call, repeated
/// until the reload the echo armed has landed and the pass has
/// taken it. Bounded, because the load rides a real thread.
fn landed_table(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> SpecsTable {
    for _ in 0..2000 {
        cx.update(|cx| shell.update(cx, Shell::drain_completions));
        if let Some(table) = cx.update(|cx| shell.read(cx).specs.table.clone()) {
            return table;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the echo's reload never landed: ten seconds of the tick's call");
}

#[gpui::test]
fn profile_of_tab_answers_none_for_a_plain_tab_and_a_dangling_id(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_profile_tab(cx, "profile-of-tab");
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell
                .profile_of_tab(under)
                .map(|profile| profile.name.as_str()),
            Some("sh"),
            "a tab under a live profile answers the profile"
        );
        assert!(
            shell.profile_of_tab(plain).is_none(),
            "a plain tab answers no profile"
        );
        assert!(
            shell.profile_of_tab(dangling).is_none(),
            "a recorded id the list no longer carries answers no profile"
        );
    });
}

/// No pane boots here: a live PTY's reader thread cannot run in
/// the suite (docs/docs/research/pty-test-gate.md). The pin is
/// the options the pass hands each pane, through the pass's own
/// call, once a real echo of a profile edit has landed.
#[gpui::test]
fn after_an_echo_a_profiles_pane_carries_its_overrides_and_a_plain_pane_the_global(
    cx: &mut gpui::TestAppContext,
) {
    // The echo's source: the store's `sh` profile turns the ghost
    // and the images off and sets a delay, each against a live
    // config holding the global defaults.
    let shell = shell_with_a_profile_tab(cx, "pane-options-echo");
    let store = store_with_profiles(
        "pane-options-echo-store",
        vec![Profile {
            input_ghost: Some(false),
            images_enabled: Some(false),
            autosuggestions_delay_ms: Some(300),
            ..sh_profile()
        }],
    );
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    let standing: SpecsTable = Arc::from(vec![]);
    let before = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.pane_options_for(under, &standing),
            shell.pane_options_for(plain, &standing),
        )
    });
    assert_eq!(
        before.0, before.1,
        "before the echo both tabs stand on the global set"
    );
    assert!(
        cx.update(|cx| shell.read(cx).specs.table.is_none()),
        "the fixture holds no landed table before the echo"
    );

    echo_the_store(&shell, &store, cx);

    let table = landed_table(&shell, cx);
    let (under_options, plain_options, global) = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.pane_options_for(under, &table),
            shell.pane_options_for(plain, &table),
            crate::terminal::suggest::pane_options(&shell.config, Some(&table), None),
        )
    });
    assert!(
        !under_options.autosuggestions_enabled,
        "the profile's pane carries its ghost override: {:?}",
        under_options.autosuggestions_enabled
    );
    assert!(
        !under_options.images_enabled,
        "the profile's pane carries its images override"
    );
    assert_eq!(
        under_options.autosuggestions_delay_ms, 300,
        "the profile's pane carries its delay override"
    );
    assert_eq!(
        plain_options, global,
        "the plain pane keeps the global set: what a profile-less pass hands"
    );
}

/// The echo's cadence, read off the source the way the boot-order
/// pin reads the tick: an echo arms the completions reload, the
/// tick's completion call drains it into the options pass, and
/// the pass hands every pane its own tab's profile. A profile
/// write only persists (`write_profile`), so this chain is what
/// carries a profile edit to a live pane.
#[test]
fn an_echo_arms_the_reload_and_the_tick_drains_it_into_the_options_pass() {
    let source = include_str!("../app_shell.rs");
    let reload = source
            .split(
                "    fn apply_config_reload(&mut self, dir: &std::path::Path, actions: &mut Vec<Action>) {",
            )
            .nth(1)
            .expect("the echo's reload stands")
            .split("\n    }\n")
            .next()
            .expect("the reload's body");
    assert!(
        reload.contains("self.specs.arm_reload(&config);"),
        "the echo arms the completions reload:\n{reload}"
    );
    let tick = source
        .split("let pumped = shell.update(cx, Shell::pump);")
        .nth(1)
        .expect("the tick pumps the shell")
        .split("shell.update(cx, Shell::pump_session_save);")
        .next()
        .expect("the tick saves the session after the drain");
    assert!(
        tick.contains("shell.update(cx, Shell::drain_completions);"),
        "the tick drains the landed table into the options pass:\n{tick}"
    );
    let pass = source
        .split("    fn drain_completions(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the completion pass stands")
        .split("\n    }\n")
        .next()
        .expect("the pass's body");
    assert!(
        pass.contains("self.pane_options_for(*id, &table)"),
        "the pass hands each pane its own tab's profile:\n{pass}"
    );
}

// --- the behavior keys on the tab's own profile (per-profile
// settings, profile-behavior B3) ---

/// The wiring no paneless pin can run, read off the source the way
/// the echo-cadence pin reads the tick: both close gates and the
/// bell poll resolve the key through the tab's own resolver, never
/// the global off the config.
#[test]
fn both_close_gates_and_the_bell_poll_read_the_tab_s_own_key() {
    let source = include_str!("../app_shell.rs");
    let gates = [
        "    fn request_close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {",
        "    fn request_close_windowless(&mut self, id: TabId, cx: &mut Context<Self>) {",
    ];
    for gate in gates {
        let body = source
            .split(gate)
            .nth(1)
            .unwrap_or_else(|| panic!("the close gate stands: {gate}"))
            .split("\n    }\n")
            .next()
            .expect("the gate's body");
        assert!(
            body.contains("confirm_needed(self.close_confirmation_of_tab(id), running)"),
            "the gate hands the confirm gate the tab's own key:\n{body}"
        );
    }
    let poll = source
        .split("    fn poll_tab_attention(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the attention poll stands")
        .split("\n    }\n")
        .next()
        .expect("the poll's body");
    assert!(
        poll.contains("should_notify(") && poll.contains("self.bell_notification_of_tab(id)"),
        "the bell poll hands the notify gate the tab's own key:\n{poll}"
    );
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the keys the gates read, through the gates' own
/// resolvers; `running` and the hidden surface are handed to the
/// pure gates as a pane with a foreground child and a hidden
/// terminal would hand them.

#[gpui::test]
fn closing_a_tab_under_a_profile_with_the_override_off_does_not_ask(cx: &mut gpui::TestAppContext) {
    // The override off under a global on leaves a running child's
    // close unasked; a plain tab and a dangling id ask per the
    // global.
    let shell = shell_with_a_profile_tab(cx, "close-override-off");
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![Profile {
                close_confirmation_enabled: Some(false),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            !tab_bar::confirm_needed(shell.close_confirmation_of_tab(under), true),
            "a running child's close under the override-off profile does not ask"
        );
        assert!(
            tab_bar::confirm_needed(shell.close_confirmation_of_tab(plain), true),
            "a plain tab asks per the global"
        );
        assert!(
            tab_bar::confirm_needed(shell.close_confirmation_of_tab(dangling), true),
            "a dangling id asks per the global"
        );
    });
}

#[gpui::test]
fn closing_a_tab_under_a_profile_with_the_override_on_asks_under_a_global_off(
    cx: &mut gpui::TestAppContext,
) {
    // The override's other direction: on under a global off asks,
    // and a plain tab follows the global off.
    let shell = shell_with_a_profile_tab(cx, "close-override-on");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.close_confirmation_enabled = false;
            shell.config.profiles = vec![Profile {
                close_confirmation_enabled: Some(true),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            tab_bar::confirm_needed(shell.close_confirmation_of_tab(under), true),
            "a running child's close under the override-on profile asks"
        );
        assert!(
            !tab_bar::confirm_needed(shell.close_confirmation_of_tab(plain), true),
            "a plain tab follows the global off"
        );
    });
}

#[gpui::test]
fn a_bell_under_a_profile_with_the_override_off_does_not_notify(cx: &mut gpui::TestAppContext) {
    // The override off under a global on leaves a hidden bell
    // unnotified; a plain tab and a dangling id notify per the
    // global.
    let shell = shell_with_a_profile_tab(cx, "bell-override-off");
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![Profile {
                bell_notification_enabled: Some(false),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            !crate::notify::should_notify(true, shell.bell_notification_of_tab(under), false),
            "a hidden bell under the override-off profile does not notify"
        );
        assert!(
            crate::notify::should_notify(true, shell.bell_notification_of_tab(plain), false),
            "a plain tab notifies per the global"
        );
        assert!(
            crate::notify::should_notify(true, shell.bell_notification_of_tab(dangling), false),
            "a dangling id notifies per the global"
        );
    });
}

#[gpui::test]
fn a_bell_under_a_profile_with_the_override_on_notifies_under_a_global_off(
    cx: &mut gpui::TestAppContext,
) {
    // The override's other direction: on under a global off
    // notifies, and a plain tab follows the global off.
    let shell = shell_with_a_profile_tab(cx, "bell-override-on");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.bell_notification_enabled = false;
            shell.config.profiles = vec![Profile {
                bell_notification_enabled: Some(true),
                ..sh_profile()
            }];
        });
        let shell = shell.read(cx);
        assert!(
            crate::notify::should_notify(true, shell.bell_notification_of_tab(under), false),
            "a hidden bell under the override-on profile notifies"
        );
        assert!(
            !crate::notify::should_notify(true, shell.bell_notification_of_tab(plain), false),
            "a plain tab follows the global off"
        );
    });
}

// --- the pane-option picks: the editor (per-profile settings,
// profile-pane-options O5) ---

use dropterm::core::settings::ProfileField;

/// The open draft's boolean pick for `field`, `None` when unset or
/// no draft stands.
fn draft_boolean_pick(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    field: ProfileField,
) -> Option<bool> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.boolean_pick(field))
    })
}

/// The open draft's mode pick, `None` when unset or no draft
/// stands.
fn draft_input_mode(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> Option<dropterm::core::config::InputMode> {
    cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .and_then(|draft| draft.input_mode)
    })
}

/// One confirmed dropdown row for `field`, the way the form's
/// select hands it to the shell.
fn confirm_pick(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    field: ProfileField,
    row: usize,
) {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.profile_draft_pick(field, row, cx)));
}

/// One confirmed row of a boolean dropdown, through the one
/// handler every dropdown of the section shares: "On" and "Off"
/// write their explicit value under the row's own field alone,
/// "Use the global setting" the unset field, a stale row nothing.
/// With no draft open, nothing moves and none opens.
#[gpui::test]
fn a_boolean_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "boolean-pick");
    confirm_pick(&shell, cx, ProfileField::InputGhost, 1);
    assert!(no_draft_open(&shell, cx), "with no draft open, none opens");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });

    confirm_pick(&shell, cx, ProfileField::InputGhost, 1);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputGhost),
        Some(true),
        "the on row writes an explicit true"
    );
    confirm_pick(&shell, cx, ProfileField::InputGhost, 2);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputGhost),
        Some(false),
        "the off row writes an explicit false"
    );
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputMenu),
        None,
        "a pick under one field leaves the others alone"
    );

    confirm_pick(&shell, cx, ProfileField::ImagesEnabled, 3);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::ImagesEnabled),
        None,
        "a stale row writes nothing"
    );

    confirm_pick(&shell, cx, ProfileField::InputGhost, 0);
    assert_eq!(
        draft_boolean_pick(&shell, cx, ProfileField::InputGhost),
        None,
        "the global row writes the unset field"
    );
}

/// The behavior dropdowns share the handler (profile-behavior B4):
/// a confirmed row under each of the three fields writes that
/// field alone, on the same rows as every boolean dropdown.
#[gpui::test]
fn a_behavior_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    let shell = shell_over_two_plugins(cx, "behavior-pick");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });
    for field in [
        ProfileField::ShellIntegration,
        ProfileField::BellNotificationEnabled,
        ProfileField::CloseConfirmationEnabled,
    ] {
        confirm_pick(&shell, cx, field, 1);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            Some(true),
            "the on row under {field:?}"
        );
        confirm_pick(&shell, cx, field, 2);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            Some(false),
            "the off row under {field:?}"
        );
        confirm_pick(&shell, cx, field, 3);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            Some(false),
            "a stale row under {field:?} writes nothing"
        );
        confirm_pick(&shell, cx, field, 0);
        assert_eq!(
            draft_boolean_pick(&shell, cx, field),
            None,
            "the global row under {field:?}"
        );
    }
}

/// The mode dropdown shares the handler: "Rich" and "Native" write
/// their mode, the global row the unset field, a stale row nothing
/// — and a row under a field that has no dropdown moves nothing.
#[gpui::test]
fn the_mode_pick_writes_the_draft_field(cx: &mut gpui::TestAppContext) {
    use dropterm::core::config::InputMode;
    let shell = shell_over_two_plugins(cx, "mode-pick");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.settings.profile_draft = Some(dropterm::core::settings::ProfileDraft::add());
        });
    });

    confirm_pick(&shell, cx, ProfileField::InputMode, 1);
    assert_eq!(
        draft_input_mode(&shell, cx),
        Some(InputMode::Rich),
        "the rich row writes the mode"
    );
    confirm_pick(&shell, cx, ProfileField::InputMode, 2);
    assert_eq!(
        draft_input_mode(&shell, cx),
        Some(InputMode::Native),
        "the native row writes the mode"
    );
    confirm_pick(&shell, cx, ProfileField::InputMode, 3);
    assert_eq!(
        draft_input_mode(&shell, cx),
        Some(InputMode::Native),
        "a stale row writes nothing"
    );
    confirm_pick(&shell, cx, ProfileField::InputMode, 0);
    assert_eq!(
        draft_input_mode(&shell, cx),
        None,
        "the global row writes the unset field"
    );

    // A field with no dropdown in the section: its row moves
    // nothing — the font size keeps its text.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            if let Some(draft) = shell.settings.profile_draft.as_mut() {
                draft.font_size = "12".to_string();
            }
        });
    });
    confirm_pick(&shell, cx, ProfileField::FontSize, 1);
    let font_size = cx.update(|cx| {
        shell
            .read(cx)
            .settings
            .profile_draft
            .as_ref()
            .map(|draft| draft.font_size.clone())
    });
    assert_eq!(
        font_size.as_deref(),
        Some("12"),
        "a text input's field is no dropdown's to write"
    );
}

// --- the echo's profile arm (per-profile settings,
// profile-live-apply L1) ---

/// What the tick's three apply points have staged: whether the
/// theme pass is armed, and the opacity and font passes' staged
/// globals.
fn armed_appearance(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> (bool, Option<u8>, Option<String>) {
    cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.pending_theme,
            shell.pending_opacity,
            shell.pending_font_family.clone(),
        )
    })
}

/// The tick's three apply points, in the tick's own order: drains
/// whatever an echo staged.
fn drain_the_appearance_pass(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, Shell::apply_pending_theme);
        shell.update(cx, Shell::apply_pending_opacity);
        shell.update(cx, Shell::apply_pending_font);
    });
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the staging a real echo off a scratch store arms, read
/// off the shell and drained through the tick's own apply points.
#[gpui::test]
fn a_profile_edit_arms_the_appearance_pass(cx: &mut gpui::TestAppContext) {
    // The echo's source: the store's `sh` profile gains a scheme,
    // a size, a family, and an opacity, against a live config
    // whose global keys the store leaves untouched (a store with
    // no `config.ron` keeps the live settings).
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "profile-edit-arms");
    let standing = store_with_profiles("profile-edit-arms-standing", vec![sh_profile()]);
    let edited = store_with_profiles(
        "profile-edit-arms-edited",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            font_size: Some(11),
            font_name: Some("Dropterm Profile Face".to_owned()),
            opacity: Some(40),
            ..sh_profile()
        }],
    );
    let global = cx.update(|cx| shell.read(cx).config.clone());
    dropterm::core::system_mode::with_system_mode(true, || {
        // The settling echo: the scaffold's placeholder theme
        // identity gives way to the config's own, and the tick's
        // apply points drain what it staged.
        echo_the_store(&shell, &standing, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &edited, cx);
    });
    assert_eq!(
        armed_appearance(&shell, cx),
        (true, Some(global.opacity), Some(global.font_name.clone())),
        "a profiles-only edit arms the theme, opacity, and font passes, \
             the two value stages holding the untouched globals"
    );
}

#[gpui::test]
fn an_unchanged_echo_arms_nothing(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    // A fleet under one profile, echoed a store carrying that
    // profile unchanged: nothing arms.
    let shell = shell_with_a_profile_tab(cx, "unchanged-echo-profile");
    let store = store_with_profiles("unchanged-echo-profile-store", vec![sh_profile()]);
    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &store, cx);
    });
    assert_eq!(
        armed_appearance(&shell, cx),
        (false, None, None),
        "an echo that changes nothing arms nothing"
    );

    // A plain fleet, no profiles, echoed a store carrying none:
    // as today, nothing arms.
    let shell = shell_with_tabs(cx, "unchanged-echo-plain", 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.autosuggestions_completions_extended = false;
        });
    });
    let store = store_with_profiles("unchanged-echo-plain-store", Vec::new());
    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &store, cx);
    });
    assert_eq!(
        armed_appearance(&shell, cx),
        (false, None, None),
        "a plain fleet behaves as today: an unchanged echo arms nothing"
    );
}

// --- the theme pass on each pane's own profile (per-profile
// settings, profile-live-apply L2) ---

use alacritty_terminal::term::color::Colors;

/// A `shell_with_a_profile_tab` fleet whose live `sh` profile
/// pins Dracula.
fn shell_with_a_schemed_profile_tab(cx: &mut gpui::TestAppContext, tag: &str) -> Entity<Shell> {
    let shell = shell_with_a_profile_tab(cx, tag);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.profiles = vec![Profile {
                color_scheme: Some("Dracula".to_owned()),
                ..sh_profile()
            }];
        });
    });
    shell
}

/// The registry's palette for a built-in scheme name: the pins'
/// oracle, independent of the chain under test.
fn registry_scheme(name: &str) -> Colors {
    dropterm::core::theme_source::by_name(name).expect("the registry holds the scheme")
}

/// What the theme pass hands the tab `id`'s pane holding
/// `holding`, as the comparable palette: `None` when the pane is
/// skipped.
fn theme_pass_hands(
    shell: &Shell,
    id: TabId,
    is_dark: bool,
    holding: &Colors,
) -> Option<ThemeColors> {
    shell
        .retheme_for(id, is_dark, holding)
        .map(|colors| theme_colors(&colors))
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the colors the theme pass hands each pane, read
/// through the pass's own per-tab call after a real echo off a
/// scratch store, never pixels.
#[gpui::test]
fn a_profile_schemed_pane_rethemes_with_its_own_scheme_on_the_echo(cx: &mut gpui::TestAppContext) {
    // The echo's source: the store's `sh` profile picks Dracula,
    // against the default global pair.
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "profile-scheme-echo");
    let store = store_with_profiles(
        "profile-scheme-echo-store",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            ..sh_profile()
        }],
    );
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    let before = cx.update(|cx| {
        let shell = shell.read(cx);
        (
            shell.colors_of_tab(under, true),
            shell.colors_of_tab(plain, true),
        )
    });
    assert_eq!(
        theme_colors(&before.0),
        theme_colors(&before.1),
        "before the echo both tabs stand on the global scheme"
    );

    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        assert!(
            cx.update(|cx| shell.read(cx).pending_theme),
            "the profile edit arms the theme pass"
        );
        cx.update(|cx| shell.update(cx, Shell::apply_pending_theme));
    });

    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(!shell.pending_theme, "the pass consumes its staging");
        assert_eq!(
            theme_colors(&shell.colors_of_tab(under, true)),
            theme_colors(&registry_scheme("Dracula")),
            "the profile's pane receives its own scheme's colors"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(plain, true)),
            theme_colors(&registry_scheme("GitHub Dark")),
            "a plain pane receives the global's"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(dangling, true)),
            theme_colors(&registry_scheme("GitHub Dark")),
            "a dangling id receives the global's"
        );
    });
}

#[gpui::test]
fn a_global_scheme_edit_reaches_a_profile_schemed_pane_as_its_own_scheme(
    cx: &mut gpui::TestAppContext,
) {
    // The bug this module closes: the live config holds the `sh`
    // profile on Dracula, and the store carries it unchanged while
    // editing the global dark scheme to Nord. The pass used to
    // hand every pane the global's palette, so the profile's pane
    // lost its scheme on the echo.
    cx.update(gpui_component::init);
    let shell = shell_with_a_schemed_profile_tab(cx, "global-scheme-echo");
    let store = store_with_profiles(
        "global-scheme-echo-store",
        vec![Profile {
            color_scheme: Some("Dracula".to_owned()),
            ..sh_profile()
        }],
    );
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &DropTermConfig {
            color_scheme_dark: "Nord".to_owned(),
            // The extended completions tier stays off: the echo's
            // reload reads the machine's installed table when it
            // is on.
            autosuggestions_completions_extended: false,
            ..DropTermConfig::default()
        },
    )
    .expect("the editor saves the scheme");
    let [under, plain, _] = profile_tab_ids(&shell, cx);

    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        assert!(
            cx.update(|cx| shell.read(cx).pending_theme),
            "the global scheme edit arms the theme pass"
        );
        cx.update(|cx| shell.update(cx, Shell::apply_pending_theme));
    });

    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            shell.config.color_scheme_dark, "Nord",
            "the echo landed the global edit"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(plain, true)),
            theme_colors(&registry_scheme("Nord")),
            "a plain pane receives the global edit"
        );
        assert_eq!(
            theme_colors(&shell.colors_of_tab(under, true)),
            theme_colors(&registry_scheme("Dracula")),
            "the profile's pane receives its own scheme, not the global edit"
        );
    });
}

#[gpui::test]
fn a_pane_already_rendering_its_resolution_is_skipped(cx: &mut gpui::TestAppContext) {
    let shell = shell_with_a_schemed_profile_tab(cx, "retheme-skip");
    let [under, plain, _] = profile_tab_ids(&shell, cx);
    let (dracula, dark, light) = (
        registry_scheme("Dracula"),
        registry_scheme("GitHub Dark"),
        registry_scheme("GitHub Light"),
    );
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            theme_pass_hands(shell, under, true, &dracula),
            None,
            "a profile's pane already in its own scheme is skipped"
        );
        assert_eq!(
            theme_pass_hands(shell, under, true, &dark),
            Some(theme_colors(&dracula)),
            "the same pane still in the global scheme is re-skinned into its own"
        );
        assert_eq!(
            theme_pass_hands(shell, plain, true, &dark),
            None,
            "a plain pane already in the global scheme is skipped"
        );
        assert_eq!(
            theme_pass_hands(shell, plain, true, &dracula),
            Some(theme_colors(&dark)),
            "a plain pane in another scheme is re-skinned into the global"
        );
        // The OS dark/light flip rides the same pass under the
        // other mode. A profile's scheme is mode-independent, so
        // its pane is skipped again; a plain pane still in the
        // dark global is re-skinned into the light one.
        assert_eq!(
            theme_pass_hands(shell, under, false, &dracula),
            None,
            "an OS flip skips a profile's pane already in its mode-independent scheme"
        );
        assert_eq!(
            theme_pass_hands(shell, plain, false, &dark),
            Some(theme_colors(&light)),
            "an OS flip re-skins a plain pane into the other mode's global"
        );
    });
}

#[gpui::test]
fn a_plain_fleet_is_unchanged(cx: &mut gpui::TestAppContext) {
    // No profiles: every pane receives the global, the applied
    // Kit theme's own palette, and a pane already there is
    // skipped.
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "plain-fleet-theme", 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.autosuggestions_completions_extended = false;
        });
    });
    let store = store_with_profiles("plain-fleet-theme-store", Vec::new());

    dropterm::core::system_mode::with_system_mode(true, || {
        echo_the_store(&shell, &store, cx);
        drain_the_appearance_pass(&shell, cx);
        echo_the_store(&shell, &store, cx);
        cx.update(|cx| {
            let shell = shell.read(cx);
            assert!(!shell.pending_theme, "an unchanged echo arms nothing");
            let applied = resolve_theme(&shell.config, &shell.user_schemes);
            assert!(applied.dark, "the pins hold the dark seam");
            for tab in shell.tabs.records() {
                assert_eq!(
                    theme_colors(&shell.colors_of_tab(tab.id, applied.dark)),
                    theme_colors(&applied.colors),
                    "every pane receives the global, the applied theme's own palette"
                );
                assert_eq!(
                    theme_pass_hands(shell, tab.id, applied.dark, &applied.colors),
                    None,
                    "a pane already in the global is skipped"
                );
            }
        });
    });
}

/// The loop no paneless pin can run, read off the source the way
/// the echo-cadence pin reads the tick: the Kit's tokens still
/// apply once from the global, and each pane's colors come through
/// the pass's own per-tab call, never the global's palette.
#[test]
fn the_theme_pass_hands_each_pane_its_own_tab_s_colors() {
    let source = include_str!("../app_shell.rs");
    let pass = source
        .split("    fn apply_pending_theme(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the theme apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        pass.contains("apply_resolved_theme(cx, &theme);"),
        "the Kit's tokens apply once from the global:\n{pass}"
    );
    assert!(
        pass.contains("self.retheme_for(*id, theme.dark, pane.read(cx).colors())"),
        "each pane's colors resolve through its own tab:\n{pass}"
    );
    assert!(
        !pass.contains("pane.retheme(&theme.colors"),
        "no pane receives the global's palette:\n{pass}"
    );
}

// --- the opacity and font passes on each pane's own profile
// (per-profile settings, profile-live-apply L3) ---

/// The opacity and the family the passes hand the tab `id`'s pane,
/// through the passes' own per-tab calls.
fn appearance_pair(shell: &Shell, id: TabId) -> (u8, String) {
    (
        shell.opacity_of_tab(id),
        shell.font_name_of_tab(id).to_owned(),
    )
}

/// The tick's opacity and font apply points, in the tick's own
/// order.
fn drain_the_fleet_retune(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, Shell::apply_pending_opacity);
        shell.update(cx, Shell::apply_pending_font);
    });
}

/// No pane boots in these pins: a live PTY's reader thread cannot
/// run in the suite (docs/docs/research/pty-test-gate.md). The
/// pins are the opacity and the family each pass hands a pane,
/// read through the pass's own per-tab call after a real echo off
/// a scratch store, never the retuned skin.
#[gpui::test]
fn a_profiles_pane_retunes_to_its_own_opacity_and_family(cx: &mut gpui::TestAppContext) {
    // The echo's source: the store's `sh` profile fixes its own
    // opacity and family, against the default globals.
    cx.update(gpui_component::init);
    let shell = shell_with_a_profile_tab(cx, "retune-profile");
    let store = store_with_profiles(
        "retune-profile-store",
        vec![Profile {
            font_name: Some("Dropterm Profile Face".to_owned()),
            opacity: Some(40),
            ..sh_profile()
        }],
    );
    let [under, plain, dangling] = profile_tab_ids(&shell, cx);
    let global = cx.update(|cx| {
        let shell = shell.read(cx);
        let global = appearance_pair(shell, plain);
        assert_eq!(
            appearance_pair(shell, under),
            global,
            "before the echo both tabs stand on the global pair"
        );
        global
    });

    echo_the_store(&shell, &store, cx);
    drain_the_fleet_retune(&shell, cx);

    cx.update(|cx| {
        let shell = shell.read(cx);
        assert_eq!(
            appearance_pair(shell, under),
            (40, "Dropterm Profile Face".to_owned()),
            "the profile's pane retunes to its own opacity and family"
        );
        assert_eq!(
            appearance_pair(shell, plain),
            global,
            "a plain pane retunes to the global pair"
        );
        assert_eq!(
            appearance_pair(shell, dangling),
            global,
            "a dangling id retunes to the global pair"
        );
        assert_eq!(
            (shell.rendered_opacity, shell.rendered_font_family.as_str()),
            (global.0, global.1.as_str()),
            "the stage-compare baselines hold the global pair, never a profile's"
        );
        assert_eq!(
            shell.band_font.family.as_ref(),
            crate::terminal::host::resolve_family(
                cx.text_system(),
                Some(dropterm::core::config::DEFAULT_FONT)
            ),
            "the band keeps the global's family, though a profile wears another"
        );
    });
}

#[gpui::test]
fn a_plain_pane_retunes_to_the_global_pair(cx: &mut gpui::TestAppContext) {
    // No profile anywhere: a hand edit of the global `opacity` and
    // `font_name` reaches every pane as the global pair.
    cx.update(gpui_component::init);
    let shell = shell_with_tabs(cx, "retune-plain", 3);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.autosuggestions_completions_extended = false;
        });
    });
    let store = ScratchDir::new("retune-plain-store");
    dropterm::core::config::store::save_atomic(
        &store.0.join(dropterm::core::config::store::SETTINGS_FILE),
        &DropTermConfig {
            font_name: "Dropterm Edited Face".to_owned(),
            opacity: 55,
            autosuggestions_completions_extended: false,
            ..DropTermConfig::default()
        },
    )
    .expect("the hand edit saves the pair");

    echo_the_store(&shell, &store, cx);
    drain_the_fleet_retune(&shell, cx);

    cx.update(|cx| {
        let shell = shell.read(cx);
        let edited = (55, "Dropterm Edited Face".to_owned());
        for tab in shell.tabs.records() {
            assert_eq!(
                appearance_pair(shell, tab.id),
                edited,
                "every pane retunes to the edited global pair"
            );
        }
        assert_eq!(
            (shell.rendered_opacity, shell.rendered_font_family.as_str()),
            (edited.0, edited.1.as_str()),
            "the baselines follow the global edit"
        );
    });
}

/// The loops no paneless pin can run, read off the source the way
/// the echo-cadence pin reads the tick: each pane takes its value
/// through the pass's own per-tab call, each distinct family
/// resolves once, and the band keeps the global's.
#[test]
fn the_opacity_and_font_passes_hand_each_pane_its_own_tab_s_pair() {
    let source = include_str!("../app_shell.rs");
    let opacity = source
        .split("    fn apply_pending_opacity(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the opacity apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        opacity.contains("let opacity = self.opacity_of_tab(*id);")
            && opacity.contains("pane.set_opacity(opacity, cx)"),
        "each pane's opacity resolves through its own tab:\n{opacity}"
    );
    let font = source
        .split("    fn apply_pending_font(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the font apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        font.contains(".entry(self.font_name_of_tab(*id))"),
        "the panes group by their own tab's configured name:\n{font}"
    );
    assert!(
        font.contains("let family = resolve(name);"),
        "each distinct name resolves once, per group:\n{font}"
    );
    assert!(
        font.contains("let global = resolve(&configured);")
            && font.contains("self.band_font.family = global.into();"),
        "the band keeps the global's family:\n{font}"
    );
}

/// The scrollbar pass's loop, read off the source the same way
/// (terminal-scrollbar spec): the fleet takes the config's flag
/// (the key is global — no per-tab seam), and the tick carries
/// the pass on the apply point beside the backdrop's.
#[test]
fn the_scrollbar_pass_hands_the_fleet_the_configs_flag() {
    let source = include_str!("../app_shell.rs");
    let pass = source
        .split("    fn reconcile_scrollbars(&mut self, cx: &mut Context<Self>) {")
        .nth(1)
        .expect("the scrollbar apply point stands")
        .split("\n    }\n")
        .next()
        .expect("the apply point's body");
    assert!(
        pass.contains("let visible = self.config.scrollbar_visible;")
            && pass.contains("pane.set_scrollbar(visible, cx)"),
        "every pane takes the config's flag:\n{pass}"
    );
    let tick = source
        .split("shell.update(cx, Shell::reconcile_backdrops);")
        .nth(1)
        .expect("the tick carries the backdrop's reconcile");
    let near: String = tick.lines().take(6).collect::<Vec<_>>().join("\n");
    assert!(
        near.contains("Shell::reconcile_scrollbars"),
        "the pass rides the tick right beside the backdrop's: {near}"
    );
}

// --- the hover forward (link-hooks Task 4) ---

/// The tagged hit the hover tests carry.
fn a_tagged_hit(url: &str) -> dropterm::core::links::LinkHit {
    dropterm::core::links::LinkHit {
        kind: dropterm::core::links::LinkKind::Tagged,
        url: url.to_owned(),
        text: url.to_owned(),
        path: None,
        line: None,
        col: None,
    }
}

/// Apply one pane signal through the shell's own arm, the way the
/// pump's drain does.
fn apply_hover(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, signal: view::PaneSignal) {
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            let mut actions = Vec::new();
            let mut exited = Vec::new();
            shell.apply_pane_signal(signal, cx, &mut actions, &mut exited);
        });
    });
}

/// The host's log lines, drained off the shell's own host with a
/// deadline: the thread works off its own clock.
fn host_log_lines(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        let more = cx.update(|cx| {
            shell.update(cx, |shell, _| {
                let mut more = Vec::new();
                while let Some(event) = shell.lua_host.try_event() {
                    if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                        more.push(line);
                    }
                }
                more
            })
        });
        let saw_hover = more.iter().any(|line| line.contains("hover saw"));
        lines.extend(more);
        if saw_hover {
            return lines;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    lines
}

#[gpui::test]
fn the_shell_forwards_a_hover_only_when_a_plugin_watches_links(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("link-hover-forward");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    std::fs::create_dir_all(plugins.join("watcher")).expect("plugin dir");
    std::fs::write(
        plugins.join("watcher").join("plugin.json"),
        r#"{ "permissions": ["link-watch"], "activation": ["on_startup"] }"#,
    )
    .expect("fixture manifest");
    std::fs::write(
        plugins.join("watcher").join("plugin.lua"),
        "local d = require('dropterm')\n\
             d.on('link-hover', function(p) print('hover saw', p.url, p.tab) end)",
    )
    .expect("fixture script");
    let shell = shell_over_plugins(plugins, cx);
    apply_hover(
        &shell,
        cx,
        view::PaneSignal::LinkHover(TabId(3), Some(a_tagged_hit("https://example.org"))),
    );
    let lines = host_log_lines(&shell, cx);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("hover saw\thttps://example.org\t3")),
        "the declarer's handler heard the forwarded hover: {lines:?}"
    );
}

#[gpui::test]
fn a_hover_without_a_watcher_leaves_a_dormant_host_asleep(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let dir = ScratchDir::new("link-hover-dormant");
    let plugins = dir.0.join("plugins");
    keep_scratch(dir);
    let shell = shell_over_plugins(plugins, cx);
    // A hit hover, then a leave: neither may wake the host or log.
    apply_hover(
        &shell,
        cx,
        view::PaneSignal::LinkHover(TabId(9), Some(a_tagged_hit("https://example.org"))),
    );
    apply_hover(&shell, cx, view::PaneSignal::LinkHover(TabId(9), None));
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            assert!(
                !shell.lua_host.spawned(),
                "a hover over a no-watcher session spawns nothing"
            );
            assert!(
                shell.lua_host.try_event().is_none(),
                "a hover over a no-watcher session logs nothing"
            );
        });
    });
}
