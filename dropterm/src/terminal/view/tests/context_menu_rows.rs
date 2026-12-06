use super::*;
// --- the context menu's site (context-menu-rows, CM4) ---

/// The site a menu open reads off a real pane: the word under the
/// clicked cell, the standing selection as Copy takes it, and the
/// working directory as the engine reports it.
#[gpui::test]
fn menu_site_reads_the_word_the_selection_and_the_cwd(cx: &mut gpui::TestAppContext) {
    let (mut cx, terminal, pane) = staged_pane_over(
        cx,
        "/bin/sh",
        &["-c", "printf 'git status\\n'; sleep 30"],
        None,
    );
    // The line must be in the grid before its cells are addressed.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let line_row = loop {
        let rows = terminal.lock().expect("engine lock").visible_rows();
        if let Some(row) = rows.iter().position(|row| row.starts_with("git status")) {
            break row;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the line never printed: {rows:?}"
        );
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "a screen row is far below f32's mantissa: exact"
    )]
    let line_row_f = line_row as f32;
    let site_at = |cx: &mut gpui::VisualTestContext, cell: f32| {
        let position = cx.read(|cx| over_cell(pane.read(cx), line_row_f, cell, 0.5));
        cx.update(|_, cx| pane.read(cx).menu_site(position))
    };
    // The last word, from its first cell and from its last; the first
    // word from its last cell.
    assert_eq!(site_at(&mut cx, 4.).word.as_deref(), Some("status"));
    assert_eq!(site_at(&mut cx, 9.).word.as_deref(), Some("status"));
    assert_eq!(site_at(&mut cx, 2.).word.as_deref(), Some("git"));
    // The blank between the words, and a cell past the line.
    assert_eq!(site_at(&mut cx, 3.).word, None);
    assert_eq!(site_at(&mut cx, 40.).word, None);
    // Nothing selected, and the cwd is the engine's own read, as a
    // string.
    assert_eq!(site_at(&mut cx, 4.).selection, None);
    let cwd = terminal.lock().expect("engine lock").working_directory();
    assert!(cwd.is_some(), "a live shell has a working directory");
    assert_eq!(
        site_at(&mut cx, 4.).cwd,
        cwd.map(|path| path.to_string_lossy().into_owned())
    );
    // A staged selection, the way the gesture pins stage it: the site
    // carries the string a Copy takes, whatever cell was clicked.
    {
        let terminal = terminal.lock().expect("engine lock");
        let start =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(line_row, Column(0)));
        let end =
            terminal.viewport_to_point(alacritty_terminal::index::Point::new(line_row, Column(3)));
        let mut drag = alacritty_terminal::selection::Selection::new(
            alacritty_terminal::selection::SelectionType::Simple,
            start,
            alacritty_terminal::index::Side::Left,
        );
        drag.update(end, alacritty_terminal::index::Side::Right);
        terminal.term.lock().selection = Some(drag);
    }
    let copied = {
        let terminal = terminal.lock().expect("engine lock");
        let term = terminal.term.lock();
        term.selection_to_string()
    };
    assert!(copied.is_some(), "the staged selection stands");
    assert_eq!(site_at(&mut cx, 9.).selection, copied);
    // The engine outlives the pin (the tab pin's teardown note).
    std::mem::forget(terminal);
}
