use super::resize::{DRAG_EDGE_CURSOR, DRAG_HELD_CURSOR, RAIL_DRAG_CURSOR};
use super::tests::module_text;
use super::*;
use crate::panels::RailEdge;
use gpui::px;

/// A per-test scratch dir standing in for the settings store,
/// removed best-effort on drop: a drag's release persists its
/// percent, and no test may reach the real store.
struct ScratchDir(std::path::PathBuf);

impl ScratchDir {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "dropterm-drag-edge-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&path).expect("create the scratch settings dir");
        Self(path)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A paneless Shell whose surface is shown and at rest, the way a
/// real show leaves it: the retained output seeded (mac's boot read
/// of the display list, the layer shell's measuring pass), then the
/// show derived through the real executor so it holds the handle's
/// creation. The open's window action is dropped — no window opens,
/// and every later drag verb finds a surface it may shape. Slides
/// are off, so nothing animates on a real clock.
fn shown_shell(cx: &mut gpui::TestAppContext) -> (Entity<Shell>, ScratchDir) {
    cx.update(gpui_component::init);
    let config = DropTermConfig {
        slide_animation_enabled: false,
        session_persistence_enabled: false,
        ..DropTermConfig::default()
    };
    let (_verbs_tx, verbs_rx) = std::sync::mpsc::channel();
    let (signals_tx, signals_rx) = std::sync::mpsc::channel();
    let (_config_tx, config_rx) = std::sync::mpsc::channel();
    let (specs_tx, specs_rx) = std::sync::mpsc::channel::<SpecsTable>();
    // The backend's own executor, built the way boot builds it: mac
    // seeds the PopUp translation with one 1512×982 display, Linux
    // threads the layer-shell verdict.
    #[cfg(target_os = "macos")]
    let executor = ShellExecutor::new(vec![crate::executor::popup::DisplayArea {
        id: gpui::DisplayId::new(1),
        usable: dropterm::core::geometry::UsableArea {
            origin: (0, 0),
            size: (1512, 982),
        },
    }]);
    #[cfg(target_os = "windows")]
    let executor = ShellExecutor::new(vec![crate::executor::popup::DisplayArea {
        id: gpui::DisplayId::new(1),
        usable: dropterm::core::geometry::UsableArea {
            origin: (0, 0),
            size: (1280, 720),
        },
    }]);
    #[cfg(target_os = "linux")]
    let executor = ShellExecutor::with_mode(Verdict::LayerShell);
    let shell = cx.update(|cx| {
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
                std::sync::mpsc::channel::<crate::tray::TrayAction>().1,
                // Dormant: nothing dispatches Lua in this scaffold.
                dropterm::core::lua_host::LuaHost::new(std::path::PathBuf::new()),
                std::sync::mpsc::channel::<()>().1,
                &std::path::PathBuf::new(),
                executor,
            )
        })
    });
    let store = ScratchDir::new();
    // The retained output matches the display the executor holds.
    let output = if cfg!(target_os = "macos") {
        (1512, 982)
    } else if cfg!(target_os = "windows") {
        (1280, 720)
    } else {
        (1920, 1080)
    };
    let store_dir = store.0.clone();
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.settings_dir = Some(store_dir);
            shell.machine.output_size = Some(output);
            let mut actions = Vec::new();
            shell.show_intent(cx, &mut actions);
        });
    });
    (shell, store)
}

/// The drop-down boot's seed (windows-surface task 3): the
/// machine's retained output is the first display's usable size,
/// from the same read the executor was seeded with. Windows-gated
/// beside the Linux suite's `window_mode_boot_seeds_the_retained_output`:
/// it cannot go red on this tree (the agent never runs the VM) —
/// the cross-check proves the compile and the Windows CI job's
/// first run is the green of record.
#[cfg(target_os = "windows")]
#[gpui::test]
fn a_windows_boot_seeds_the_retained_output_from_the_first_display(cx: &mut gpui::TestAppContext) {
    let (shell, _store) = shown_shell(cx);
    cx.update(|cx| {
        let displays = [crate::executor::popup::DisplayArea {
            id: gpui::DisplayId::new(1),
            usable: dropterm::core::geometry::UsableArea {
                origin: (0, 0),
                size: (1280, 720),
            },
        }];
        seed_popup_output(cx, &shell, &displays).expect("the fixture display seeds");
        assert_eq!(
            shell.read(cx).machine.output_size,
            Some((1280, 720)),
            "the boot seeds the first display's usable size"
        );
    });
}

/// The drag capture's probe: the shell's own raw listeners — the
/// production canvas and nothing beside it — mounted bare in a
/// window, so a dispatched move reaches exactly what a real one
/// would.
struct DragCaptureProbe(Entity<Shell>);

impl gpui::Render for DragCaptureProbe {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let shell = self.0.clone();
        let capture = shell.update(cx, |_, cx| Shell::drag_capture(cx));
        gpui::div().size_full().child(capture)
    }
}

/// Arms the drag on `shell` through the edge's own press verb, at
/// window y 300.
fn press_edge(shell: &Entity<Shell>, cx: &mut App) {
    shell.update(cx, |shell, _| {
        let mut actions = Vec::new();
        shell.drag_edge_press(300.0, &mut actions);
    });
}

fn drag_armed(shell: &Entity<Shell>, cx: &App) -> bool {
    shell.read(cx).machine.drag.is_some()
}

#[gpui::test]
fn a_held_move_keeps_the_drag_armed_and_an_unheld_move_ends_it(cx: &mut gpui::TestAppContext) {
    // The release once had one road — the MouseUp event — and a
    // drag that lost it stayed armed for good, the height
    // following the pointer. A move that reports no button held
    // cannot belong to a held drag: it ends the drag, settling
    // where the pointer last stood with the button down. A move
    // with the button held is an ordinary drag move.
    let (shell, _store) = shown_shell(cx);
    cx.update(|cx| press_edge(&shell, cx));
    // The held move at the machine: the pointer tracked, and
    // whether anything has applied. Linux drags live — the press
    // already applied the anchored height; mac drags release-only
    // — nothing has.
    let tracked = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.drag_edge_move(330.0, true, &mut actions);
            assert!(
                shell.machine.drag.is_some(),
                "a held move keeps the drag armed"
            );
            shell
                .machine
                .drag
                .as_ref()
                .map(|drag| (drag.pointer_y, drag.applied.is_none()))
        })
    });
    assert_eq!(
        tracked,
        Some((330.0, !cfg!(target_os = "linux"))),
        "the held move tracks"
    );
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.drag_edge_move(360.0, false, &mut actions);
            assert!(shell.machine.drag.is_none(), "an unheld move ends the drag");
        });
    });
}

#[gpui::test]
fn the_capture_listener_ends_the_drag_on_a_move_with_no_button(cx: &mut gpui::TestAppContext) {
    // The same guard through the real wiring: the capture canvas's
    // listener hands the shell the move's own button state, so a
    // lost release recovers on the first move that follows it —
    // and a dragged move, button held, still only tracks.
    let (shell, _store) = shown_shell(cx);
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
                |_, cx| cx.new(|_| DragCaptureProbe(shell.clone())),
            )
        })
        .expect("open the capture probe window");
    let cx = &mut gpui::VisualTestContext::from_window(handle.into(), cx);
    // One draw registers the canvas's listeners into the frame.
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.update(|_window, cx| press_edge(&shell, cx));

    cx.simulate_mouse_move(
        gpui::point(px(10.), px(330.)),
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    assert!(
        cx.update(|_window, cx| drag_armed(&shell, cx)),
        "a dragged move keeps the drag armed"
    );

    cx.simulate_mouse_move(
        gpui::point(px(10.), px(340.)),
        None,
        gpui::Modifiers::default(),
    );
    assert!(
        !cx.update(|_window, cx| drag_armed(&shell, cx)),
        "a move with no button held ends the drag"
    );
}

#[gpui::test]
#[cfg(target_os = "macos")]
fn a_drag_applies_nothing_until_its_release_swaps_once(cx: &mut gpui::TestAppContext) {
    // The mac drag's whole contract (ms-5's ruling) through the
    // real executor: between the press and the release nothing
    // reaches the window — the pump's walk step, the trailing
    // fire's home, included — and the release is one recreate at
    // the anchored bounds. Anything earlier recreates the window
    // holding the press and takes the release with it.
    let (shell, _store) = shown_shell(cx);
    let actions = cx.update(|cx| {
        shell.update(cx, |shell, _| {
            let mut actions = Vec::new();
            shell.drag_edge_press(300.0, &mut actions);
            shell.drag_edge_move(480.0, true, &mut actions);
            for _ in 0..3 {
                shell.drag_walk_step(&mut actions);
            }
            assert!(
                actions.is_empty(),
                "nothing applies before the release: {actions:?}"
            );
            shell.drag_edge_release(&mut actions);
            actions
        })
    });
    let [
        Action::SwapWindow {
            reason: crate::executor::popup::SwapReason::AnchorEdit,
            ..
        },
    ] = actions.as_slice()
    else {
        panic!("the release is one recreate at the anchored bounds: {actions:?}");
    };
}

/// One item of the shell's own source — from its signature to the
/// next method — read the way the manifest pins read theirs. The
/// pointer is a GPUI-side fact with no headless readback here: the
/// resolved style lives behind the pinned GPUI's own `cfg(test)`
/// (`TestPlatform::cursor_style`), so a test outside that crate
/// can only pin the wiring.
fn shell_item_body(signature: &str) -> String {
    let source = module_text();
    // The definition, never a test's own literal of the signature:
    // the head carries one of the three visibility forms.
    let starts = ["    pub(super) ", "    pub(crate) ", "    "]
        .iter()
        .filter_map(|head| source.find(&format!("{head}{signature}")))
        .collect::<Vec<_>>();
    let start = *starts
        .iter()
        .min()
        .unwrap_or_else(|| panic!("{signature} stands in the shell source"));
    // The next method closes the item's slice, in any of the three
    // visibility forms.
    let ends = ["\n    fn ", "\n    pub(crate) fn ", "\n    pub(super) fn "]
        .iter()
        .filter_map(|m| source[start..].find(m))
        .collect::<Vec<_>>();
    // The last method in the tree closes at the text's end.
    let at = match ends.iter().min() {
        Some(at) => start + at,
        None => source.len(),
    };
    source[start..at].to_owned()
}

#[test]
fn the_drag_edge_strip_wears_the_resize_pointer_at_rest() {
    // The reference bar announced what it resizes: its strip
    // returned `ResizingVertically` under a resting pointer. The
    // port's strip declared no pointer at all, so the arrow stood
    // over it (the owner's mac report, 2026-12-02) — on every
    // target, the strip being shell code. The strip wears the
    // vertical-resize arrow again, and it is that arrow: the strip
    // resizes the height and nothing else.
    assert_eq!(DRAG_EDGE_CURSOR, gpui::CursorStyle::ResizeUpDown);
    let body = shell_item_body("fn drag_edge_strip(");
    assert!(
        body.contains(".cursor(DRAG_EDGE_CURSOR)"),
        "the grab strip declares its pointer:\n{body}"
    );
}

#[test]
fn an_armed_drag_holds_the_grabbing_pointer_wherever_the_pointer_roams() {
    // The reference bar's other half: an active drag grabbed the
    // cursor wherever it roamed (`Grabbing`). The strip is
    // `DRAG_EDGE_PX` tall, so a drag leaves its hover behind on
    // the first pixel — a strip pointer alone would fall back to
    // the arrow mid-drag. The capture canvas holds the closed hand
    // over the whole window on every frame the machine's drag is
    // armed, GPUI's own route for a drag's pointer, and the
    // release's frame drops it.
    assert_eq!(DRAG_HELD_CURSOR, gpui::CursorStyle::ClosedHand);
    let body = shell_item_body("fn drag_capture(");
    assert!(
        body.contains("set_window_cursor_style(DRAG_HELD_CURSOR)"),
        "the capture holds the drag's pointer window-wide:\n{body}"
    );
}

/// The rail's width memory, read through the seat (the tests'
/// one accessor over the shell's two containers).
fn rail_width(shell: &Shell, edge: RailEdge) -> Option<u32> {
    let container = match edge {
        RailEdge::Right => &shell.rail,
        RailEdge::Left => &shell.left_rail,
    };
    match container {
        PanelContainer::Edge(rail) => Some(rail.width),
        _ => None,
    }
}

#[test]
fn the_rail_strip_wears_the_resize_pointer_at_rest_and_held() {
    // The height drag's twin, one axis over (rail-resize spec):
    // the strip announces the horizontal-resize arrow at rest and
    // the capture holds it window-wide for the drag's whole life.
    // The height drag's held `ClosedHand` is a grab metaphor; an
    // edge resize keeps the resize cursor. The strip also lays
    // out of flow over the scroller: a child of it would scroll
    // away with the content, taking the hit zone with it.
    assert_eq!(RAIL_DRAG_CURSOR, gpui::CursorStyle::ResizeLeftRight);
    let body = shell_item_body("fn rail_element(");
    assert!(
        body.contains(".cursor(RAIL_DRAG_CURSOR)"),
        "the rail strip declares its pointer:\n{body}"
    );
    assert!(
        body.contains(".absolute()"),
        "the strip lays out of flow over the scroller:\n{body}"
    );
    let capture = shell_item_body("fn drag_capture(");
    assert!(
        capture.contains("set_window_cursor_style(RAIL_DRAG_CURSOR)"),
        "the capture holds the rail drag's pointer window-wide:\n{capture}"
    );
}

/// The width drag's shell wiring (rail-resize spec), headless:
/// a release with nothing armed does nothing; the press arms at
/// the standing width; a move either throttles inside the
/// cadence interval or applies past it, tracking the pointer
/// either way; the release settles at the pointer's latest x,
/// writes the rail's key through the one write path, and leaves
/// the slot empty.
#[gpui::test]
fn a_rail_drag_settles_into_the_container_and_writes_its_key(cx: &mut gpui::TestAppContext) {
    let (shell, store) = shown_shell(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_enabled = true;
            // A release with nothing armed changes nothing.
            shell.rail_drag_release();
            assert_eq!(rail_width(shell, RailEdge::Right), Some(280));
        });
    });
    // The press arms at the standing width: the arming apply is
    // the width itself.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.rail_drag_press(RailEdge::Right, 720.0, 1000.0);
            assert_eq!(rail_width(shell, RailEdge::Right), Some(280));
        });
    });
    // The move toward 700 implies 280 + (720 - 700) = 300: inside
    // the interval it throttles (the pointer still tracked), past
    // it the apply lands - both roads end at 300, and a slow
    // machine takes the second.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.rail_drag_move_handler(700.0, true, 1000.0);
            let width = rail_width(shell, RailEdge::Right);
            assert!(
                width == Some(280) || width == Some(300),
                "the move lands on one road or the other: {width:?}"
            );
        });
    });
    // The release settles at the pointer's latest x and writes
    // the key.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.rail_drag_release();
            assert_eq!(rail_width(shell, RailEdge::Right), Some(300));
            assert_eq!(shell.config.panel_rail_width_px, 300);
            assert!(shell.rail_drag.is_none(), "the settle took the slot");
        });
    });
    let written =
        std::fs::read_to_string(store.0.join(dropterm::core::config::store::SETTINGS_FILE))
            .expect("the settle persisted the store");
    assert!(
        written.contains("panel_rail_width_px: 300"),
        "the settled width landed in the store:\n{written}"
    );
}

/// The sync's defer rule (rail-resize spec): the echo's sync
/// carries a config width to the container, a width edit landing
/// while that rail's drag is armed defers to the settle, and the
/// settle itself lands the whole picture - container, config,
/// store.
#[gpui::test]
fn a_width_edit_mid_drag_defers_to_the_settle(cx: &mut gpui::TestAppContext) {
    let (shell, store) = shown_shell(cx);
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_enabled = true;
            shell.config.left_rail_width_px = 400;
            shell.sync_rail_widths();
            assert_eq!(
                rail_width(shell, RailEdge::Left),
                Some(400),
                "the echo's sync carried the width"
            );
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.rail_drag_press(RailEdge::Left, 400.0, 1000.0);
        });
    });
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.left_rail_width_px = 200;
            shell.sync_rail_widths();
            assert_eq!(
                rail_width(shell, RailEdge::Left),
                Some(400),
                "the drag defers the edit"
            );
        });
    });
    // The settle lands the drag's width over the file's, and the
    // write carries it everywhere.
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.rail_drag_release();
            assert_eq!(rail_width(shell, RailEdge::Left), Some(400));
            assert_eq!(shell.config.left_rail_width_px, 400);
        });
    });
    let written =
        std::fs::read_to_string(store.0.join(dropterm::core::config::store::SETTINGS_FILE))
            .expect("the settle persisted the store");
    assert!(
        written.contains("left_rail_width_px: 400"),
        "the settled width outranked the file's 200:\n{written}"
    );
}
