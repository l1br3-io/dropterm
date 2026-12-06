use super::*;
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
