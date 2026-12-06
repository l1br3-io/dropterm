use super::*;
// --- select-accuracy S1: the release expands its sides ---

#[gpui::test]
#[expect(
    clippy::too_many_lines,
    reason = "one pane's whole gesture scene — the boot, the URL's paint wait, the drag's staging, the release, and the WYSIWYG witness pair are one story"
)]
fn a_released_drag_includes_both_boundary_cells(cx: &mut gpui::TestAppContext) {
    // The owner's report: a drag from the right half of a URL's
    // first cell to the left half of its last kept copying
    // `ttp://…dropter` — both boundary cells dropped. Alacritty's
    // `range_simple` drops a Right-anchored start's own cell and a
    // Left-ended release's own cell (the selection.rs pin); the
    // pane's release must expand the standing selection's sides so
    // the overlay and a Copy read every touched cell. Staged here
    // the way the gesture handlers stage it (viewport point +
    // side), released through the pane's own release path, and
    // witnessed by both the range the overlay paints and the
    // string a Copy takes — the WYSIWYG pair.
    cx.update(gpui_component::init);
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/sh".to_string(),
                // Output only, then park: the URL lands alone on
                // its row and the sleep keeps the shell (and the
                // engine's reader) alive past the pin's end.
                args: vec![
                    "-c".to_string(),
                    "printf 'http://0.0.0.0:4000/dropterm/\\n'; sleep 30".to_string(),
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

    // The paint clock (the reverse-video pin's own shape): the
    // gesture stages on painted content, so the URL must be in the
    // grid first — and the walk log names the display row it sits
    // on, the very row a pointer drag would land on.
    let url = "http://0.0.0.0:4000/dropterm/";
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let url_row = loop {
        frame_drained(cx, &pane_read, &mut events);
        let row = cx.update(|_, cx| {
            pane_read
                .read(cx)
                .walk_log
                .lock()
                .expect("walk log")
                .rows
                .iter()
                .position(|row| row.starts_with(url))
        });
        if let Some(row) = row {
            break row;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the URL never painted: {:?}",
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
    };

    // The reported gesture's exact shape, staged as on_press and
    // on_left_drag stage it: the press landed on the RIGHT half of
    // the cell at column 2, the release on the LEFT half of the
    // cell at column 9.
    {
        let terminal = terminal.lock().expect("engine lock");
        let start =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(url_row, Column(2)));
        let end =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(url_row, Column(9)));
        let mut drag = alacritty_terminal::selection::Selection::new(
            alacritty_terminal::selection::SelectionType::Simple,
            start,
            alacritty_terminal::index::Side::Right,
        );
        drag.update(end, alacritty_terminal::index::Side::Left);
        terminal.term.lock().selection = Some(drag);
    }

    // The release itself, through the pane's own path.
    cx.update(|_, cx| {
        pane_read.update(cx, |pane, cx| {
            pane.on_release(
                gpui::MouseButton::Left,
                gpui::Point::default(),
                gpui::Modifiers::default(),
                cx,
            );
        });
    });

    // The WYSIWYG pair after the release: the range the overlay
    // paints and the string a Copy takes both include the anchored
    // and released cells.
    let (range, copied) = {
        let terminal = terminal.lock().expect("engine lock");
        let term = terminal.term.lock();
        (
            term.selection.as_ref().and_then(|sel| sel.to_range(&term)),
            term.selection_to_string(),
        )
    };
    assert_eq!(
        range.map(|r| (r.start.column.0, r.end.column.0)),
        Some((2, 9)),
        "the released range must include the anchored cell 2 and the released cell 9"
    );
    assert_eq!(
        copied.as_deref(),
        Some(&url[2..10]),
        "Copy takes both boundary cells — the un-expanded release drops them \
             (the owner's `ttp://…dropter` copies)"
    );

    // The engine outlives the pin (the tab pin's own note: dropping
    // it here closes the PTY, whose reader-thread exit wakes the
    // pump from a foreign thread and trips the gpui test
    // scheduler's determinism gate at teardown).
    std::mem::forget(terminal);
}

// --- select-accuracy S2's regression: a run's glyphs must sit on
// its own cells under the per-cell force ---

#[gpui::test]
fn a_runs_glyphs_land_on_their_cells_under_the_per_cell_force(cx: &mut gpui::TestAppContext) {
    // The owner's overlapping-text report, pinned at the seam it
    // rode: a run shaped with its TOTAL span as the force steps
    // every glyph past the run's half to multiples of that span —
    // dense clumps at the left, fragments scattered right. The
    // snap's force_width is the per-CELL step (its own source
    // calls glyph_pos the "cell counter"), so a run must be
    // forced with the cell width alone; then its glyph *i* sits
    // at i*cell_width and the paint's column placement means what
    // it paints.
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
    let (font, cell_width) = cx.update(|window, _| {
        let text_system = window.text_system();
        let family = crate::terminal::host::resolve_family(text_system, None);
        let font = gpui::Font {
            family: family.into(),
            ..gpui::Font::default()
        };
        // The monospace cell: the natural advance between two Ms
        // of an unforced shaping.
        let probe = text_system.shape_line(
            "MM".into(),
            px(14.),
            &[gpui::TextRun {
                len: 2,
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        let glyphs: Vec<f32> = probe
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| glyph.position.x.as_f32())
            .collect();
        assert_eq!(glyphs.len(), 2, "the probe shapes two glyphs");
        (font, px(glyphs[1] - glyphs[0]))
    });
    let geometry = GridGeometry {
        font_size: px(14.),
        cell_width,
        cell_height: px(20.),
    };
    let run = StyledRun {
        text: "hi  you".to_string(),
        start_col: 0,
        cell_len: 7,
        fg: gpui::black(),
        bg: None,
        bold: false,
        italic: false,
        underline: false,
        strikethrough: false,
    };
    cx.update(|window, _| {
        let shaped = shape_run(&run, &font, &geometry, window.text_system());
        #[expect(
            clippy::cast_precision_loss,
            reason = "a run's glyph count is far below 2^24: exact in f32"
        )]
        for (cell, x) in shaped
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| glyph.position.x)
            .enumerate()
        {
            assert!(
                (x - cell_width * cell as f32).as_f32().abs() <= 1.,
                "glyph {cell} at {x:?} against cell {} — a run's glyphs must sit \
                     on their own cells (a span-force steps glyphs past the half-span \
                     to whole-span multiples: the overlapping-text regression)",
                cell_width * cell as f32
            );
        }
    });
}
