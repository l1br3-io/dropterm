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

mod gnome_extension;
mod input_slot;
mod left_rail;
mod link_hooks;
mod panel_bands;
mod panel_controls;
mod panel_float;
mod panel_verbs;
mod per_profile;
mod profile_plugin_scope;
mod rail_sections;
mod rail_settings;
mod settings_search;
mod tab_drag_preview;
mod tab_rows;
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
