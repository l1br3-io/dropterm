use super::*;
// --- suggest-overlay: the overlay lane's seats ---
//
// A real pane under the Kit Root (the key-delivery pin's mount shape),
// focused, driven by its own paint clock: the engine's update runs in
// the paint, so a prompt's adoption and an echo's suggestion land
// between frames. The seats are live I/O (a real PTY, the engine's own
// threads): every caller owes `allow_parking` before the boot.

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
    assert!(
        terminal.lock().expect("engine lock").suggestion().is_some(),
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

// --- suggest-overlay SO-5: the switch. The overlays are the live
// rich pane's alone ---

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

// --- suggest-overlay SO-6: the overlays paint over the prompt row ---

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
    let (terminal, pane, _events, mut visual) =
        pane_over(cx, argv, &rich_at_density(compact), 600.);
    let cx = &mut visual;
    paint_until(
        cx,
        &terminal,
        |engine| engine.term.lock().grid().cursor.point.line.0 == row,
        "the cursor never reached its row",
    );
    let cell = cell_of(&terminal);
    // The grid starts under the pane's top padding, so the prompt row
    // sits that far below the pane's top edge.
    let (left, top) = cx.update(|_, cx| {
        let origin = *pane.read(cx).viewport_origin.lock().expect("pane origin");
        (origin.x.as_f32(), origin.y.as_f32())
    });
    let size = staged_panel_size(cell, 2, compact);
    stage_a_showing_menu(&terminal, 2);
    paint_frame(cx);
    let got = panel_quad(cx, size).expect("the panel's quad is in the scene");
    #[expect(
        clippy::cast_precision_loss,
        reason = "a cursor row is far below f32's mantissa: exact"
    )]
    let prompt_row_top = top + row as f32 * cell.1;
    let wanted = if cursor_down {
        prompt_row_top - size.height.as_f32()
    } else {
        top + cell.1
    };
    assert_box_near(
        got,
        left + cell.0,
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
    // The budget is the pane's (SO-10), counted over the grid's whole
    // rows - the pane less its top padding: a twelve-row menu shows
    // one comfortable row (two compact) on a 160 px window, six
    // (eight, the ceiling) on 600, and eight on 1200 — never the
    // twelve carried, never past half the pane, never outside it.
    let cases: [(f32, usize, usize); 3] = [(160., 1, 2), (600., 6, 8), (1200., 8, 8)];
    for (height, comfortable, compact) in cases {
        for (density, rows) in [(false, comfortable), (true, compact)] {
            cx.update(|cx| cx.background_executor().allow_parking());
            let (terminal, pane, _events, mut visual) =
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
            // The grid starts under the pane's top padding: the panel
            // under the top prompt row starts a row below that.
            let viewport =
                cx.update(|_, cx| *pane.read(cx).viewport_origin.lock().expect("pane origin"));
            assert_box_near(
                (origin, painted),
                (viewport.x + px(cell.0)).as_f32(),
                (viewport.y + px(cell.1)).as_f32(),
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
        // `typed_text()` scrapes the live grid directly, so the last
        // byte of `command` can land after the previous frame's
        // `update()`, leaving `suggest.capture` empty or truncated
        // (e.g. `"sleep 1"`). Force one idle update over the echoed
        // line before Enter so `suggest.capture` holds `command` whole.
        terminal.lock().expect("engine lock").needs_update = true;
        frame_drained(cx, &pane_read, &mut events);
        terminal
            .lock()
            .expect("engine lock")
            .input_no_scroll(&b"\r"[..]);
        paint_until_drained(
            cx,
            &terminal,
            &pane_read,
            &mut events,
            |engine| engine.foreground_process_name().as_deref() == Some("sleep"),
            "sleep never took the foreground",
        );
        // The history commit rides an `update()` that observes the
        // child running (`command_live().0`). `sleep` prints nothing,
        // so if bash's `\r\n` wakeup was already spent before the
        // fork, `frame_drained` sees an empty event channel and leaves
        // `needs_update` false — paint skips `update()`, and `^C`
        // kills `sleep` before the ring commits (the 2026-12-09
        // release dry-run red, where the ghost still read "eep 15"
        // after `sleep 30`). Arm `needs_update` until the engine's own
        // cached truth reads running, matching the engine harness's
        // `run_and_interrupt_back_to_the_prompt` lesson.
        let commit_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !terminal.lock().expect("engine lock").command_live().0 {
            terminal.lock().expect("engine lock").needs_update = true;
            frame_drained(cx, &pane_read, &mut events);
            assert!(
                std::time::Instant::now() < commit_deadline,
                "the engine's update never observed sleep running: {:?}",
                terminal.lock().expect("engine lock").visible_rows()
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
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
        // Drive the running->idle edge through `update()` and wait for
        // the bare prompt before the next command types onto it.
        let return_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while terminal.lock().expect("engine lock").command_live().0 {
            terminal.lock().expect("engine lock").needs_update = true;
            frame_drained(cx, &pane_read, &mut events);
            assert!(
                std::time::Instant::now() < return_deadline,
                "the engine's update never observed sleep exit: {:?}",
                terminal.lock().expect("engine lock").visible_rows()
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        paint_until_drained(
            cx,
            &terminal,
            &pane_read,
            &mut events,
            |engine| prompt_painted(engine) && engine.typed_text().is_empty(),
            "the bare prompt never stood on the shell's row",
        );
    };
    run_and_interrupt(cx, "sleep 15");
    run_and_interrupt(cx, "sleep 30");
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
    let source = include_str!("../paint.rs");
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
    let source = include_str!("../../view.rs");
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

impl gpui::Render for PureApp {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        gpui::div()
    }
}
