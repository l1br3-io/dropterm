use super::*;
// --- the conditioned opener's decline and the segment carve
// --- (tab-surface TS-1, rich-input RI-8; on the screen-read lane from
// --- suggest-overlay SO-8) ---

#[test]
fn mid_pipeline_lines_complete_their_own_segment() {
    // RI-8's acceptance, over the screen-read lane: each mid-pipeline
    // line opens the menu on the segment the cursor stands in — a
    // recorded EXTERNAL command (the harness lessons: not-found
    // words never fork, and a bare grep is a usage error that exits
    // before the poll can see it — "grep x" waits on stdin, holding
    // the foreground until SIGINT) answering every shape.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "grep x");

    for line in ["echo $(gr", "git status | gr", "cd a; gr"] {
        assert!(opener_over(&mut terminal, line), "{line} opens");
        let labels: Vec<&str> = terminal
            .menu_rows()
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert!(labels.contains(&"grep x"), "{line} completes grep x");
        terminal.menu_close();
        clear_the_line(&mut terminal);
    }
}

#[test]
fn the_conditioned_opener_declines_a_line_nothing_answers() {
    // The opener's decline over a non-qualifying line: the control
    // first — a line a recorded row extends opens — then a typed
    // segment no provider answers (nothing else is recorded in this
    // harness) declines: false, the menu closed, the press the
    // caller's to forward verbatim.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");

    assert!(
        opener_over(&mut terminal, "sle"),
        "the control: a line the recorded row extends opens"
    );
    terminal.menu_close();
    clear_the_line(&mut terminal);

    assert!(
        !opener_over(&mut terminal, "zzz"),
        "a line no provider answers declines"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
}

#[test]
fn the_conditioned_opener_declines_a_line_no_row_extends() {
    // The owner's 2026-11-29 ruling: a bare Tab that finds nothing the
    // menu can insert is the shell's own Tab — the shell completes or
    // lists, and the user types on until a row matches. The opener
    // took any row at all: a loosely matched one (the ladder's ci and
    // fuzzy rows list but insert nothing, rich-input's own rule) and
    // a line a row equals (nothing left to insert) each opened a menu
    // Tab could only cycle, and the shell's completion never saw the
    // press. The auto-popup's qualifying floor is the opener's.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");

    assert!(
        opener_over(&mut terminal, "sle"),
        "the control: a line the recorded row extends opens"
    );
    terminal.menu_close();
    clear_the_line(&mut terminal);

    // `SLE`: the recorded line lists (a ci prefix) and inserts nothing.
    assert!(
        !opener_over(&mut terminal, "SLE"),
        "a line no row extends declines"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
    clear_the_line(&mut terminal);

    // The recorded line itself: equal, nothing left to insert.
    assert!(
        !opener_over(&mut terminal, "sleep 30"),
        "a line a row only equals declines"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
}

#[test]
fn the_conditioned_opener_declines_while_the_pane_is_unfocused() {
    // The opener's decline behind a closed gate: the same line that
    // opens with the pane focused declines unfocused.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sle");

    assert!(terminal.menu_open(), "the control: the recorded line opens");
    terminal.menu_close();

    terminal.set_focused(false);
    assert!(
        !terminal.menu_open(),
        "an unfocused pane declines the qualifying line"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
}

#[test]
fn the_conditioned_opener_declines_while_the_menu_key_is_off() {
    // The opener's decline behind the menu's own key: the settings
    // flip's live route (`set_config`) turns the key off, and the
    // qualifying line declines from then on.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sle");

    assert!(terminal.menu_open(), "the control: the recorded line opens");
    terminal.menu_close();

    terminal.set_config(
        &TerminalOptions {
            input_mode: InputMode::Rich,
            autosuggestions_menu_enabled: false,
            ..isolated_options()
        },
        &Colors::default(),
    );
    assert!(
        !terminal.menu_open(),
        "the menu's key off declines the qualifying line"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
}
