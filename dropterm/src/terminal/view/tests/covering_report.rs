use super::*;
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
