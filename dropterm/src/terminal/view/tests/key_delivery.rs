use super::*;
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
