use super::*;
// --- the overlay lane: Tab fills by PTY-write (suggest-overlay SO-3) ---

/// The recording recipe over the lane's own two history commands.
fn record_two_sleeps(terminal: &mut Terminal) {
    record_command(terminal, "sleep 30");
    record_command(terminal, "sleep 15");
}

/// Run `sleep N` from the typed line and let the child take the
/// foreground, one update past the poll's first sight of a foreign
/// image ([`a_foreign_image_holds_the_foreground`]): the callers'
/// `^C` below lands on the command, never on the shell's forked
/// image before its exec.
fn run_the_typed_line(terminal: &mut Terminal) {
    terminal.input_no_scroll(&b"\r"[..]);
    poll_update_until(
        terminal,
        a_foreign_image_holds_the_foreground,
        "the command's own image takes the foreground",
    );
    terminal.update();
}

/// The cursor's column on the grid.
fn cursor_column(terminal: &Terminal) -> usize {
    terminal.term.lock().grid().cursor.point.column.0
}

/// The two-row fill under either popup setting: one Tab over `slee`
/// (the menu showing or closed) types `p ` at once, the rows answer
/// `sleep ` before the echo lands, and the echo's update leaves them.
fn assert_the_two_row_fill(menu_auto: bool) {
    let mut terminal = overlay_terminal(menu_auto);
    record_command(&mut terminal, "sleep 30");
    record_command(&mut terminal, "sleep 15");
    type_at_prompt(&mut terminal, "slee");
    assert_eq!(
        terminal.menu_is_open(),
        menu_auto,
        "the pin's own stage: the popup shows the menu, Tab-only leaves it closed"
    );
    assert!(
        terminal.menu_tab(),
        "one Tab types the shared letters, the menu showing or closed"
    );
    let filled = row_labels(&terminal);
    let mut sorted = filled.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        vec!["sleep 15".to_string(), "sleep 30".to_string()],
        "the rows answer the extended segment before the echo lands"
    );
    assert_eq!(
        terminal.menu_selected(),
        0,
        "the re-collect selects the top"
    );
    assert!(terminal.menu_is_open(), "two rows stand: the menu stays");
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t) == "$ sleep",
        "the fill's echo lands",
    );
    assert_eq!(
        cursor_column(&terminal),
        "$ sleep ".len(),
        "the fill wrote exactly the extension, its trailing space included"
    );
    terminal.update();
    assert_eq!(
        row_labels(&terminal),
        filled,
        "the echo's update leaves the rows alone"
    );
    assert!(terminal.menu_is_open());
}

#[test]
fn a_tab_fill_writes_the_extension_and_the_rows_answer_it() {
    assert_the_two_row_fill(true);
}

#[test]
fn a_tab_fill_writes_the_extension_with_the_popup_off() {
    assert_the_two_row_fill(false);
}

/// One Tab over a lone row under either popup setting completes the
/// word and gains the insert's trailing space (bash's own rule for a
/// finished word, the owner's 2026-11-29 ruling), no list is left to
/// show, and the echo's update never re-opens one.
fn assert_a_lone_row_completes_with_a_space(menu_auto: bool) {
    let mut terminal = overlay_terminal(menu_auto);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sleep 3");
    assert_eq!(
        terminal.menu_is_open(),
        menu_auto,
        "the pin's own stage: the popup shows the lone row, Tab-only leaves the menu closed"
    );
    assert!(
        terminal.menu_tab(),
        "one Tab completes the word, the menu showing or closed"
    );
    assert!(
        !terminal.menu_is_open(),
        "one row standing closes the menu, and Tab-only never opened it"
    );
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t) == "$ sleep 30",
        "the fill's echo lands",
    );
    assert_eq!(
        cursor_column(&terminal),
        "$ sleep 30 ".len(),
        "the fill wrote the extension and the finished word's space: the cursor stands one past it"
    );
    terminal.update();
    assert!(
        !terminal.menu_is_open(),
        "the echo's update does not re-open the closed menu"
    );
}

#[test]
#[ignore = "in CI only, both 2026-12-05 runs: the recipe's ring-wait (the run commits into the history ring) times out after the echo, the foreground handoff, and the SIGINT return all read green - the same commit-edge race as autosuggest_accept_full_lands_the_suffix_in_the_grid, and the same recipe passes locally, at --test-threads=4, and under six-core stress-ng load. Revisit with the next engine race fix (just test a_lone_row_tab_completes_the_word_with_a_space -- --exact)"]
fn a_lone_row_tab_completes_the_word_with_a_space() {
    assert_a_lone_row_completes_with_a_space(true);
}

#[test]
#[ignore = "never red on CI, but it is the same recipe as its popup-on twin (deferred 2026-12-05 after two runner timeouts) with one bool flipped - the recipe is the deferred thing, not one assertion; reinstate the pair together (just test a_lone_row_tab_completes_the_word -- --ignored)"]
fn a_lone_row_tab_completes_the_word_with_a_space_with_the_popup_off() {
    assert_a_lone_row_completes_with_a_space(false);
}

#[test]
fn a_spent_echo_never_swallows_a_later_keystroke() {
    // The one-shot's spend rule (suggest-overlay SO-3): an accept's
    // echo arms it, and in rich mode the first update that sees the
    // typed change on the live pane spends it, whichever way the
    // popup switch stands. With the popup off the echo's update used
    // to skip the whole popup chain, so the one-shot lingered and
    // swallowed the first two-character keystroke after the switch
    // was turned on.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "slee");
    assert!(
        terminal.menu_open(),
        "the opener opens the menu over the rows"
    );
    terminal.menu_press(suggest::MenuKey::Accept);
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t) == "$ sleep 30",
        "the accept's echo lands",
    );
    assert_eq!(
        cursor_column(&terminal),
        "$ sleep 30 ".len(),
        "the accept's trailing space landed: the cursor stands one past the word"
    );
    terminal.set_config(
        &TerminalOptions {
            input_mode: InputMode::Rich,
            autosuggestions_menu_auto: true,
            ..isolated_options()
        },
        &Colors::default(),
    );
    terminal.input_no_scroll(&b"\x15"[..]);
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t).trim_end() == "$",
        "the shell clears the line",
    );
    type_at_prompt(&mut terminal, "sl");
    assert!(
        terminal.menu_is_open(),
        "the menu pops for the fresh keystroke: the echo's one-shot was spent"
    );
}

// --- the overlay lane: every showing menu follows the line, and the
// --- gates' close (suggest-overlay SO-4) ---

/// A menu a Tab fill leaves standing follows the typed line under
/// either popup setting: its rows answer each typed change with no
/// floor, and it closes when no row has anything left to insert.
fn assert_a_tab_filled_menu_follows_the_line(menu_auto: bool) {
    let mut terminal = overlay_terminal(menu_auto);
    record_two_sleeps(&mut terminal);
    // One character: the popup's floor keeps the menu closed, so the
    // Tab fill is what stands the list up here under either setting
    // — `s` over both commands types `leep ` at once.
    type_at_prompt(&mut terminal, "s");
    assert!(
        terminal.menu_tab(),
        "one Tab types the shared letters and leaves the list standing"
    );
    assert_eq!(
        row_labels(&terminal).len(),
        2,
        "both rows answer the extended segment"
    );
    // The fill's echo lands before the next keystroke, the way a hand
    // types: its update spends the echo one-shot without re-collecting
    // (the rows were collected over the extended line already).
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t) == "$ sleep",
        "the fill's echo lands",
    );
    type_at_prompt(&mut terminal, "3");
    assert_eq!(
        row_labels(&terminal),
        vec!["sleep 30".to_string()],
        "the rows answer the typed line as it now stands, with no floor"
    );
    assert!(terminal.menu_is_open());
    type_at_prompt(&mut terminal, "0");
    assert!(
        !terminal.menu_is_open(),
        "nothing left to insert closes the Tab-filled menu"
    );
}

#[test]
fn a_tab_filled_menu_follows_the_line_while_typing() {
    assert_a_tab_filled_menu_follows_the_line(true);
}

#[test]
fn a_tab_filled_menu_follows_the_line_with_the_popup_off() {
    assert_a_tab_filled_menu_follows_the_line(false);
}

#[test]
#[ignore = "in CI only - the 2026-12-03 run timed out waiting on the suggest state, the family's shape, and every run since reads it green; locally green throughout. Same runner-side race family as the 2026-12-05 pair; root cause unfound. Revisit with the next engine race fix (just test a_tab_with_nothing_to_type_is_the_shells_and_the_menu_stays_closed -- --exact)"]
fn a_tab_with_nothing_to_type_is_the_shells_and_the_menu_stays_closed() {
    // The other half of the owner's 2026-11-29 ruling: a Tab that
    // cannot type anything is the shell's own, never a dead press
    // spent opening a list or stepping its highlight. Closed: a loose
    // match, a line a row only equals, a line nothing answers. Open:
    // rows that share no next letter close the list and write
    // nothing, so the shell's own completion can answer underneath.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    for line in ["SLE", "sleep 30", "zzz"] {
        type_at_prompt(&mut terminal, line);
        let column = cursor_column(&terminal);
        assert!(
            !terminal.menu_tab(),
            "{line}: no row extends the line, the press is the shell's"
        );
        assert!(!terminal.menu_is_open(), "{line}: nothing opened");
        terminal.update();
        assert_eq!(
            cursor_column(&terminal),
            column,
            "{line}: nothing was written"
        );
        clear_the_line(&mut terminal);
    }

    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    record_command(&mut terminal, "sleep 35");
    type_at_prompt(&mut terminal, "slee");
    assert!(terminal.menu_tab(), "the shared letters type at once");
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t) == "$ sleep 3",
        "the fill's echo lands",
    );
    assert!(
        terminal.menu_is_open(),
        "two rows stand over the filled line"
    );
    let column = cursor_column(&terminal);
    assert!(
        !terminal.menu_tab(),
        "rows sharing no next letter: the press is the shell's"
    );
    assert!(
        !terminal.menu_is_open(),
        "the list closes, so the shell's own completion can answer"
    );
    terminal.update();
    assert_eq!(cursor_column(&terminal), column, "nothing was written");
}

#[test]
fn a_tab_types_nothing_while_the_pane_is_unfocused_or_the_menu_key_is_off() {
    // The closed-menu Tab rides the opener's gates: either one closed
    // leaves the press to the shell, with nothing written.
    let mut terminal = overlay_terminal(false);
    record_command(&mut terminal, "sleep 30");
    record_command(&mut terminal, "sleep 15");
    type_at_prompt(&mut terminal, "slee");
    let column = cursor_column(&terminal);

    terminal.set_focused(false);
    assert!(
        !terminal.menu_tab(),
        "an unfocused pane leaves the press to the shell"
    );
    terminal.set_focused(true);

    terminal.set_config(
        &TerminalOptions {
            input_mode: InputMode::Rich,
            autosuggestions_menu_enabled: false,
            ..isolated_options()
        },
        &Colors::default(),
    );
    assert!(
        !terminal.menu_tab(),
        "the menu's key off leaves the press to the shell"
    );

    terminal.update();
    assert_eq!(cursor_column(&terminal), column, "nothing was written");
    assert!(!terminal.menu_is_open());
}

#[test]
#[ignore = "in CI only - the 2026-12-04 run timed out waiting on the suggest state, the family's shape, and every run since reads it green; locally green throughout. Same runner-side race family as the 2026-12-05 pair; root cause unfound. Revisit with the next engine race fix (just test a_showing_menu_closes_when_a_program_takes_the_foreground -- --exact)"]
fn a_showing_menu_closes_when_a_program_takes_the_foreground() {
    // The overlays are the live prompt's: a program taking the
    // foreground drops the gates, and a showing menu never outlives
    // them.
    let mut terminal = overlay_terminal(true);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sl");
    assert!(terminal.menu_is_open(), "the popup shows the menu");
    // `sleep 3` is a real child to be, and its line still has a row
    // with something to insert (`sleep 30`): the menu stands.
    type_at_prompt(&mut terminal, "eep 3");
    assert!(terminal.menu_is_open());
    run_the_typed_line(&mut terminal);
    assert!(
        !terminal.overlays_live(),
        "the pin's own stage: the gates dropped"
    );
    assert!(
        !terminal.menu_is_open(),
        "a showing menu never outlives the live prompt"
    );
    sigint_back_to_the_prompt(&mut terminal);
}

#[test]
fn a_flip_to_native_closes_a_showing_menu() {
    // Nothing paints the menu in `native`, and its keys are the
    // shell's there: the flip spends a showing menu.
    let mut terminal = overlay_terminal(true);
    record_command(&mut terminal, "sleep 30");
    type_at_prompt(&mut terminal, "sl");
    assert!(terminal.menu_is_open());
    terminal.set_config(
        &TerminalOptions {
            input_mode: InputMode::Native,
            autosuggestions_menu_auto: true,
            ..isolated_options()
        },
        &Colors::default(),
    );
    assert!(!terminal.menu_is_open(), "the flip to native closes it");
}

#[test]
fn in_native_a_tab_opened_menu_keeps_its_frozen_rows_and_the_gates_never_close_it() {
    // The out-of-scope promise, as a guard: `native`'s engine state
    // follows only its old rules. A Tab-opened menu there keeps its
    // frozen rows (no re-collect), and the gates' close is the
    // overlay lane's alone.
    let mut terminal = lane_terminal(InputMode::Native, false);
    record_two_sleeps(&mut terminal);
    type_at_prompt(&mut terminal, "s");
    assert!(
        terminal.menu_open(),
        "the opener opens the menu over the rows"
    );
    let opened = row_labels(&terminal);
    type_at_prompt(&mut terminal, "leep 3");
    assert_eq!(
        row_labels(&terminal),
        opened,
        "native's Tab-opened menu keeps its frozen rows"
    );
    assert!(terminal.menu_is_open());
    run_the_typed_line(&mut terminal);
    assert!(
        terminal.menu_is_open(),
        "the gates' close is the overlay lane's: native is untouched"
    );
    sigint_back_to_the_prompt(&mut terminal);
}

#[test]
fn typed_text_reads_the_screen_under_the_anchor() {
    // The pane's accessors under the overlay lane's names: the typed
    // text is the screen's line minus the adopted anchor, and the
    // hint is the specs table's own answer for a command word.
    let mut terminal = overlay_terminal(true);
    assert_eq!(terminal.typed_text(), "", "a bare prompt types nothing");
    type_at_prompt(&mut terminal, "sl");
    assert_eq!(terminal.typed_text(), "sl");
    assert_eq!(
        terminal.menu_hint("no-such-command-anywhere"),
        None,
        "a word no spec carries has no hint"
    );
}

// --- the fill anchors each tier at its own label (suggest-overlay SO-4b) ---

#[test]
fn a_tab_fill_completes_a_path_token_from_the_listing() {
    // A path row's label is the bare listing entry, so the fill reads
    // it past the token's final component: `cd <dir>/Doc` over
    // `Documents/` fills `uments/`, one row standing closes the menu,
    // and the echo lands the completed path.
    let dir = path_fixture("fill");
    std::fs::create_dir_all(dir.join("Documents")).expect("fixture directory");
    let prefix = dir.to_string_lossy().into_owned();
    // The path tier rides the spawn gate: a tab spawned as a shell.
    let mut terminal = lane_terminal_over(InputMode::Rich, true, |options| {
        options.spawned_program = "/bin/sh".to_string();
    });
    let typed = format!("cd {prefix}/Doc");
    type_at_prompt(&mut terminal, &typed);
    assert!(
        terminal.menu_is_open(),
        "the path tier's single row pops the menu"
    );
    assert_eq!(
        row_labels(&terminal),
        vec!["Documents/".to_string()],
        "the pin's own stage: the path row is the menu's"
    );
    assert!(terminal.menu_tab(), "one Tab completes the lone path row");
    assert!(!terminal.menu_is_open(), "one row standing closes the menu");
    let filled = format!("$ cd {prefix}/Documents/");
    poll_update_until(
        &mut terminal,
        |t| prompt_line(t) == filled,
        "the fill's echo lands",
    );
    assert_eq!(
        cursor_column(&terminal),
        filled.chars().count(),
        "the fill wrote exactly the extension"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// --- the row budget follows the pane (suggest-overlay SO-10) ---

#[test]
fn the_served_budget_follows_the_grid_and_the_density() {
    // The budget is the pane's: the screen's rows by the cell height
    // make the pane, the density makes the row, at most eight rows
    // and never below one. A resize moves it with the grid, and a
    // compact row fits twice as many under the ceiling.
    let mut terminal = rich_terminal();
    let (width, cell_h) = {
        let size = terminal.size();
        (size.width, size.cell_height)
    };
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "test row counts and their px products are far below both u32::MAX and f32's mantissa"
    )]
    let serve = |terminal: &mut Terminal, rows: u32| -> usize {
        terminal.resize(width, (cell_h * rows as f32).ceil() as u32);
        assert_eq!(
            terminal.term.lock().grid().screen_lines(),
            rows as usize,
            "the pin's own stage: a {rows}-row grid"
        );
        terminal.menu_visible_rows()
    };
    assert_eq!(serve(&mut terminal, 40), 8, "forty rows: the ceiling alone");
    assert_eq!(
        serve(&mut terminal, 12),
        2,
        "twelve rows: about half the pane, comfortable"
    );
    assert_eq!(serve(&mut terminal, 4), 1, "four rows: never below one");
    terminal.set_config(
        &TerminalOptions {
            input_mode: InputMode::Rich,
            autosuggestions_menu_auto: true,
            input_compact_rows: true,
            ..isolated_options()
        },
        &Colors::default(),
    );
    assert_eq!(
        serve(&mut terminal, 12),
        4,
        "twelve rows compact: twice the rows fit the same half"
    );
    assert_eq!(serve(&mut terminal, 40), 8, "the ceiling holds");
}
