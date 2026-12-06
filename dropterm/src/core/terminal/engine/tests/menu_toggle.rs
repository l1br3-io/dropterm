use super::*;
// --- the chord's toggle (menu-toggle, the owner's 2026-11-29 ruling:
// --- Ctrl+Space shows the list or hides it, and a declined open is the
// --- shell's own NUL press) ---

#[test]
#[ignore = "in CI only - the 2026-12-05 run on the deferral commit (217516d2) timed out at the poll helper, the family's shape, a different pair from the four ignored the same day; green locally throughout. Same runner-side race family (the suggest recipe's poll losing a runner-only timing race); root cause unfound. Revisit with the next engine race fix (just test menu_toggle_opens_closes_and_opens_again_over_a_recorded_line -- --exact)"]
fn menu_toggle_opens_closes_and_opens_again_over_a_recorded_line() {
    // The toggle over the isolated harness, the popup off so no press
    // but the toggle's opens the list: three presses in a row each
    // read true, and the list stands open, closed, open after them.
    // A consumed press writes nothing: the line is read again after
    // the three and has not moved.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sle");
    assert!(
        !terminal.menu_is_open(),
        "the pin's own stage: the popup is off, no list shows"
    );
    let line = prompt_line(&terminal);

    assert!(
        terminal.menu_toggle(),
        "the first press is DropTerm's: the open"
    );
    assert!(terminal.menu_is_open(), "the first press opens the list");
    let labels = row_labels(&terminal);
    assert!(
        labels.iter().all(|label| label.starts_with("sle")),
        "every row extends the typed word: {labels:?}"
    );
    assert!(
        labels.iter().any(|label| label == "sleep 30"),
        "the recorded line is among the rows: {labels:?}"
    );

    assert!(
        terminal.menu_toggle(),
        "the second press is DropTerm's: the close"
    );
    assert!(!terminal.menu_is_open(), "the second press closes the list");

    assert!(
        terminal.menu_toggle(),
        "the third press is DropTerm's: the open again"
    );
    assert!(
        terminal.menu_is_open(),
        "the third press opens the list again"
    );

    // An echo reaches the grid through the reader thread and an
    // update, so let a few pass before the line is read: a byte any
    // press wrote stands on it by then.
    for _ in 0..5 {
        terminal.update();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        prompt_line(&terminal),
        line,
        "a consumed press writes nothing: the typed line never moved"
    );

    terminal.menu_close();
    clear_the_line(&mut terminal);
}

#[test]
fn menu_toggle_declines_when_no_row_extends_the_word() {
    // The decline (the owner's 2026-11-29 ruling): DropTerm takes the
    // key only when it has something to show. A word no row extends, a
    // word a row only loosely matches, a line a row merely equals, and
    // the bare prompt each read false with the list closed, and the
    // press stays the shell's own NUL byte.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");

    type_at_prompt(&mut terminal, "zzz");
    assert!(
        !terminal.menu_toggle(),
        "a line no provider answers declines"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
    clear_the_line(&mut terminal);

    // `SLE`: the recorded line lists (a ci prefix) and inserts nothing.
    type_at_prompt(&mut terminal, "SLE");
    assert!(!terminal.menu_toggle(), "a line no row extends declines");
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
    clear_the_line(&mut terminal);

    // The recorded line itself: equal, nothing left to insert.
    type_at_prompt(&mut terminal, "sleep 30");
    assert!(!terminal.menu_toggle(), "a line a row only equals declines");
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
    clear_the_line(&mut terminal);

    // The bare prompt.
    assert!(!terminal.menu_toggle(), "the bare prompt declines");
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
}

#[test]
#[ignore = "in CI only - the 2026-12-05 run on the deferral commit (217516d2) timed out at the poll helper, the family's shape, a different pair from the four ignored the same day; green locally throughout. Same runner-side race family (the suggest recipe's poll losing a runner-only timing race); root cause unfound. Revisit with the next engine race fix (just test menu_toggle_declines_while_the_pane_is_unfocused_or_the_menu_key_is_off -- --exact)"]
fn menu_toggle_declines_while_the_pane_is_unfocused_or_the_menu_key_is_off() {
    // The decline behind a closed gate: the same `sle` that opens
    // declines unfocused, and declines once the settings flip's live
    // route (`set_config`) turns the menu's key off. Each gate gets
    // its own control, so a decline is its gate's and not the one
    // before it.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sle");

    assert!(
        terminal.menu_toggle(),
        "the control: the recorded line opens"
    );
    terminal.menu_close();

    terminal.set_focused(false);
    assert!(
        !terminal.menu_toggle(),
        "an unfocused pane declines the qualifying line"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");

    terminal.set_focused(true);
    assert!(
        terminal.menu_toggle(),
        "the control: the refocused pane opens the line again"
    );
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
        !terminal.menu_toggle(),
        "the menu's key off declines the qualifying line"
    );
    assert!(!terminal.menu_is_open(), "the decline opens nothing");
}
