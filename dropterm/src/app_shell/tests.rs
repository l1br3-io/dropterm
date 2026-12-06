use super::*;
use dropterm::core::palette::{Command, Section, Verb};
use dropterm::core::plugins_manifest::{CHIPS_BAND_ID, DeclaredEdge, SHELL_BAND_ID};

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

/// The same view with its field carrying a constant `value` and
/// `set`, and a text row counting the asks: the row's text says
/// when a reply landed, which an unchanged field cannot.
const ASKING_VIEW: &str = "asks = (asks or 0) + 1\n\
         local query, set = '', 0\n\
         return { rows = {\n\
           { field = 'q', placeholder = 'Filter…', value = query, set = set },\n\
           { text = 'ask ' .. asks },\n\
         } }";

/// The shell's standing bands painted as a root, in a column of
/// an optional fixed width: the headless render proof for a band,
/// since the real column needs a live pane.
struct BandProbe {
    shell: Entity<Shell>,
    column: Option<f32>,
}

/// A window root that composes the column around marker rows on
/// every render: elements are laid once, so a host that kept them
/// would paint a frame of nothing after the first.
struct ColumnHost {
    rows: crate::panels::ColumnRows,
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

/// The three chips the pins click: a copy, an action, and a
/// plain press.
const THREE_CHIPS: &str = "    { chip = 'cwd', text = '~/src', copy = '/home/u/src', tip = 'Click to copy the path' },\n    \
         { chip = 'jump', text = '↑ 12', action = 'scroll_to_bottom' },\n    \
         { chip = 'state', text = 'idle', tip = 'Click to tell the plugin' },";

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

/// A scratch dir with a state dir in it, and the band state
/// file's path under that.
fn band_state_scratch(tag: &str) -> (ScratchDir, std::path::PathBuf) {
    let dir = ScratchDir::new(tag);
    let state = dir.0.join("state").join("panels.ron");
    std::fs::create_dir_all(state.parent().expect("the state dir")).expect("the state dir");
    (dir, state)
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

/// Whether the shell's host drained a channel named `name` open.
fn channel_stands(shell: &Shell, plugin: &str, name: &str) -> bool {
    output_seats(shell)
        .iter()
        .any(|(owner, channel)| owner == plugin && channel == name)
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

/// Click a painted element's center.
fn click_selector(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    visual.simulate_click(bounds.center(), gpui::Modifiers::default());
    visual.run_until_parked();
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

/// Close a probe window over a shell's bands, so the next one
/// over the same shell is the only one: two at once fight over a
/// recorder cell and repaint without end.
fn close_probe(mut visual: gpui::VisualTestContext) {
    visual.update(|window, _cx| window.remove_window());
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

/// Whether `panel` floats, read off the shell.
fn floats(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, panel: &str) -> bool {
    cx.update(|cx| shell.read(cx).floating.floats(panel))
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

/// Whether `handle` holds the keyboard in the popup's window.
fn holds_the_keyboard(settings: &mut gpui::VisualTestContext, handle: &gpui::FocusHandle) -> bool {
    settings.update(|window, _| handle.is_focused(window))
}

/// Whether `inner` lies whole inside `outer`.
fn inside(inner: gpui::Bounds<gpui::Pixels>, outer: gpui::Bounds<gpui::Pixels>) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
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

/// One painted frame, as a repaint after a focus change would be.
fn paint_settings(settings: &mut gpui::VisualTestContext) {
    settings.run_until_parked();
    settings.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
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

/// The tick's apply point for the band state file.
fn pump_panels(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| shell.update(cx, |shell, _| shell.pump_panels_save()));
}

/// The shell's rail, gated on and painted once.
fn rail_on(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_rail_probe(shell, cx)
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

/// Whether the `search` section paints in the last frame.
fn section_paints(visual: &mut gpui::VisualTestContext) -> bool {
    visual.debug_bounds("panel-view-search").is_some()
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

fn shell_over_a_chipped_band(cx: &mut gpui::TestAppContext, rows: &str) -> Entity<Shell> {
    shell_over_a_chipped_band_at(cx, rows, &absent_panels_state())
}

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

/// Summon `panel` through its row's door; the line it cost, if any.
fn summon(cx: &mut gpui::TestAppContext, shell: &Entity<Shell>, panel: &str) -> Option<String> {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.summon_panel(panel, cx)))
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

/// A view's last text row, as `last_text_row` reads the `search`
/// view's.
fn view_text(shell: &Shell, view: &str) -> Option<String> {
    let laid = shell
        .panel_rail
        .sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let section = laid.iter().find(|section| section.id == view)?;
    Some(laid_text_row(section.rows.last()?).runs[0].text.clone())
}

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

/// Whether the written entry satisfies `check`; `false` with no
/// file.
fn written(state: &std::path::Path, check: impl FnOnce(&crate::panels::BandState) -> bool) -> bool {
    written_chips(state).is_some_and(|entry| check(&entry))
}

/// The chips band's entry as the state file holds it; `None`
/// when no file stands.
fn written_chips(state: &std::path::Path) -> Option<crate::panels::BandState> {
    let text = std::fs::read_to_string(state).ok()?;
    let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
    file.bands.remove("chips")
}

/// The state file as it stands, parsed.
fn written_file(state: &std::path::Path) -> crate::panels::PanelsFile {
    let text = std::fs::read_to_string(state).expect("the file stands");
    crate::panels::PanelsFile::parse(&text).expect("the file parses")
}

/// The strip band's written entry, `None` while no file stands.
fn written_strip(state: &std::path::Path) -> Option<crate::panels::BandState> {
    let text = std::fs::read_to_string(state).ok()?;
    let mut file = crate::panels::PanelsFile::parse(&text).expect("the file parses");
    file.bands.remove(SHELL_BAND_ID)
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

/// The fixtures' second field.
fn go_key() -> FieldKey {
    FieldKey {
        view: "search".to_owned(),
        field: "go".to_owned(),
    }
}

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

/// One config echo off `store`, the tick's own call.
fn echo_the_store(shell: &Entity<Shell>, store: &ScratchDir, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.apply_config_reload(&store.0, &mut actions);
        });
    });
}

/// The text row a laid entry holds: every entry of these pins'
/// answers is one.
fn laid_text_row(item: &LaidItem) -> &LaidRow {
    match item {
        LaidItem::Row(row) => row,
        LaidItem::Field(_) | LaidItem::Chip(_) => panic!("the entry is a text row"),
    }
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

/// The user's section list, set.
fn section_list(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|entry| (*entry).to_owned()).collect()
}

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

/// The sentinel every channel fixture opens last.
const OUTPUT_SENTINEL: &str = "zz-sentinel";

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

/// A per-test scratch dir under the system temp dir, removed
/// best-effort on drop (the lua-host suite's own shape).
struct ScratchDir(std::path::PathBuf);

/// A `panels.ron` path nothing wrote: the state file's defaults,
/// and never the owner's real file.
fn absent_panels_state() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dropterm-panels-absent-{}.ron", std::process::id()))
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

/// Paint the probe window once, so the selectors' bounds are the
/// frame's.
fn draw_a_frame(visual: &mut gpui::VisualTestContext) {
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// The rail's probe with the floating Panels over it (panel-float).
fn draw_float_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe(shell, cx, true)
}

/// Open a probe window over the shell and paint one frame.
fn draw_rail_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe(shell, cx, false)
}

/// Hand a scratch dir to the keeper: it lives as long as the test.
fn keep_scratch(dir: ScratchDir) {
    KEPT_SCRATCH.with(|kept| kept.borrow_mut().push(dir));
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

/// The seats the shell's channel store holds, in creation order.
fn output_seats(shell: &Shell) -> Vec<(String, String)> {
    shell
        .output_channels
        .sections()
        .map(|section| (section.plugin.to_owned(), section.name.to_owned()))
        .collect()
}

fn sentinel_stands(shell: &Shell) -> bool {
    output_seats(shell)
        .iter()
        .any(|(_, name)| name == OUTPUT_SENTINEL)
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

/// A paneless Shell over a chosen plugins dir — the segment
/// wiring's own scaffold (the paste walk's construction minus the
/// window: no pane means no inputs, and the drain/state path
/// needs none).
fn shell_over_plugins(plugins: std::path::PathBuf, cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    shell_over_plugins_with_state(plugins, &absent_panels_state(), cx)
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

fn write_manifest(plugins: &std::path::Path, id: &str, json: &str) {
    std::fs::create_dir_all(plugins.join(id)).expect("plugin dir");
    std::fs::write(plugins.join(id).join("plugin.json"), json).expect("write manifest");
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

mod clipboard_signal;
mod context_menu_rows;
mod event_hooks;
mod gnome_extension;
mod gnome_window;
mod input_slot;
mod keybind_clear;
mod left_rail;
mod link_hooks;
mod output_channels;
mod panel_bands;
mod panel_controls;
mod panel_float;
mod panel_verbs;
mod per_profile;
mod plugin_manifest;
mod plugin_tab_menu;
mod profile_contrib;
mod profile_plugin_scope;
mod rail_sections;
mod rail_settings;
mod settings_search;
mod status_segments;
mod tab_chips_compose;
mod tab_drag_preview;
mod tab_rows;
mod x11_window;
