use super::link_hover::feed_term;
use super::*;

// --- the built-in pattern's dropterm:// alternative (dropterm-scheme
// spec, criterion 2) ---
//
// The dropterm:// pins ride the live /bin/sh harness: each types its
// `printf` line the way a user would, waits on the update poll, and
// reads the matches the update rebuilt into `regex_matches`. The
// typed line's own echo stays on the screen too and spots the same
// address inside its quotes, so every pin reads the output's row
// alone. The thirteen older schemes' pin feeds its rows straight in.

/// The screen's last non-empty row: where `/bin/sh` prints its bare `$`
/// prompt once ready for the next line.
fn last_nonempty_row(terminal: &Terminal) -> Option<String> {
    terminal
        .visible_rows()
        .into_iter()
        .rfind(|row| !row.is_empty())
}

/// Wait for `/bin/sh`'s `$` prompt, then type `command` and drive
/// `update()` until `output` stands on the screen as a row of its own:
/// waiting for the prompt first keeps the tty's echo ahead of the
/// shell's next write, so `$ ` cannot land in front of `output`
/// (`"$ dropterm://x"` instead of `"dropterm://x"`). One more
/// `update()` follows the poll, so the match list is rebuilt over the
/// landed row even when the row arrived between the poll's own update
/// and its look.
fn type_printf(terminal: &mut Terminal, command: &str, output: &str) {
    poll_update_until(
        terminal,
        |t| !t.foreground_child_running() && last_nonempty_row(t).as_deref() == Some("$"),
        "the shell's prompt lands",
    );
    terminal.input_no_scroll(format!("{command}\r").into_bytes());
    poll_update_until(
        terminal,
        |t| t.visible_rows().iter().any(|row| row == output),
        "the printf's output lands",
    );
    terminal.update();
}

/// The addresses spotted on the one row that reads `row`, left to
/// right: the output's own row, never the typed line's echo.
fn spotted_on(terminal: &Terminal, row: &str) -> Vec<String> {
    let line = terminal
        .visible_rows()
        .iter()
        .position(|text| text == row)
        .unwrap_or_else(|| panic!("no row on the screen reads {row:?}"));
    let line = Line(i32::try_from(line).expect("screen line counts are far below i32::MAX"));
    terminal
        .regex_matches
        .iter()
        .filter(|entry| entry.range.start().line == line)
        .map(|entry| entry.address.clone())
        .collect()
}

#[test]
fn the_pattern_spots_the_dropterm_examples() {
    let mut terminal = autosuggest_terminal();
    // `%s` carries each address: the second holds a `%20`, which a
    // format would read as a directive.
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'dropterm://dropterm.toggle_status_bar'",
        "dropterm://dropterm.toggle_status_bar",
    );
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'dropterm://dropterm.scheme:Solarized%20(dark)'",
        "dropterm://dropterm.scheme:Solarized%20(dark)",
    );
    assert_eq!(
        spotted_on(&terminal, "dropterm://dropterm.toggle_status_bar"),
        ["dropterm://dropterm.toggle_status_bar".to_owned()]
    );
    assert_eq!(
        spotted_on(&terminal, "dropterm://dropterm.scheme:Solarized%20(dark)"),
        ["dropterm://dropterm.scheme:Solarized%20(dark)".to_owned()]
    );
}

#[test]
fn a_dropterm_link_without_a_dot_or_with_an_empty_rest_is_not_spotted() {
    let mut terminal = autosuggest_terminal();
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'dropterm://x'",
        "dropterm://x",
    );
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'dropterm://x.'",
        "dropterm://x.",
    );
    assert_eq!(spotted_on(&terminal, "dropterm://x"), Vec::<String>::new());
    assert_eq!(spotted_on(&terminal, "dropterm://x."), Vec::<String>::new());
}

#[test]
fn an_uppercase_dropterm_scheme_is_not_spotted() {
    let mut terminal = autosuggest_terminal();
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'DROPTERM://dropterm.x'",
        "DROPTERM://dropterm.x",
    );
    assert_eq!(
        spotted_on(&terminal, "DROPTERM://dropterm.x"),
        Vec::<String>::new()
    );
}

#[test]
fn a_trailing_full_stop_is_trimmed_off_a_spotted_dropterm_link() {
    let mut terminal = autosuggest_terminal();
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'see dropterm://dropterm.toggle_status_bar.'",
        "see dropterm://dropterm.toggle_status_bar.",
    );
    assert_eq!(
        spotted_on(&terminal, "see dropterm://dropterm.toggle_status_bar."),
        ["dropterm://dropterm.toggle_status_bar".to_owned()]
    );
}

#[test]
fn a_dropterm_link_followed_by_and_stays_whole() {
    let mut terminal = autosuggest_terminal();
    type_printf(
        &mut terminal,
        "printf '%s\\n' 'dropterm://dropterm.toggle_status_bar and'",
        "dropterm://dropterm.toggle_status_bar and",
    );
    assert_eq!(
        spotted_on(&terminal, "dropterm://dropterm.toggle_status_bar and"),
        ["dropterm://dropterm.toggle_status_bar".to_owned()]
    );
}

#[test]
fn the_thirteen_older_schemes_keep_their_spots_and_their_trimming() {
    // The alternative went into the alternation the thirteen ride,
    // so each still spots the row it stands alone on, and the shared
    // class's trimming still takes the trailing full stop and comma.
    let mut terminal = autosuggest_terminal();
    let rows = [
        ("ipfs://host/x", "ipfs://host/x"),
        ("ipns://host/x", "ipns://host/x"),
        ("magnet:?xt=urn:x", "magnet:?xt=urn:x"),
        ("mailto:a@b.c", "mailto:a@b.c"),
        ("gemini://host/x", "gemini://host/x"),
        ("gopher://host/x", "gopher://host/x"),
        ("https://host/x", "https://host/x"),
        ("http://host/x", "http://host/x"),
        ("news:a.b", "news:a.b"),
        ("file:///x", "file:///x"),
        ("git://host/x", "git://host/x"),
        ("ssh://host/x", "ssh://host/x"),
        ("ftp://host/x", "ftp://host/x"),
        ("https://host/x.", "https://host/x"),
        ("https://host/x,", "https://host/x"),
    ];
    let mut screen = Vec::new();
    for (shown, _) in rows {
        screen.extend_from_slice(shown.as_bytes());
        screen.extend_from_slice(b"\r\n");
    }
    feed_term(&mut terminal, &screen);
    let spotted: Vec<String> = terminal
        .regex_matches
        .iter()
        .map(|entry| entry.address.clone())
        .collect();
    assert_eq!(
        spotted,
        rows.iter()
            .map(|(_, spot)| (*spot).to_owned())
            .collect::<Vec<_>>()
    );
}
