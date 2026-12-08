use super::link_hover::{feed_term, find_hyperlink_point};
use super::*;

// --- links_on_screen (link-picker spec, criterion 2) ---
//
// The pins ride the live /bin/sh harness: the prompt is waited onto
// the first row, so the bytes each pin feeds straight into the term
// land where the pin put them, and the grid is widened first so no
// fixture line wraps. The rows are fed, never typed, so the shell
// never answers and the screen stays the pin's own.

/// A link fixture's screen, deterministic before the feed: the grid
/// 100 columns wide, and the prompt read on the first row.
fn link_screen() -> Terminal {
    let mut terminal = autosuggest_terminal();
    resize_cols(&mut terminal, 100);
    poll_update_until(
        &mut terminal,
        |terminal| {
            terminal
                .visible_rows()
                .first()
                .is_some_and(|row| row.trim_end().ends_with('$'))
        },
        "the prompt lands on the first row",
    );
    terminal
}

/// The screen's row count, as the grid counts it.
fn screen_lines(terminal: &Terminal) -> usize {
    terminal.term.lock().grid().screen_lines()
}

#[test]
fn links_on_screen_lists_a_tagged_and_a_spotted_link_in_reading_order() {
    let mut terminal = link_screen();
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\ and words in between\r\nhttps://example.com/a?b=1\r\n",
    );
    let tagged_point = find_hyperlink_point(&terminal);
    let tagged = terminal
        .link_at(tagged_point)
        .expect("the tagged link under its first cell");
    assert_eq!(tagged.kind, LinkKind::Tagged);
    let spotted_point = *terminal
        .regex_matches
        .first()
        .expect("the stage's own fact: the scan spotted the url")
        .range
        .start();
    assert_eq!(
        spotted_point.line.0,
        tagged_point.line.0 + 1,
        "the stage's own fact: the spotted link stands on the row after the tagged one"
    );
    let spotted = terminal
        .link_at(spotted_point)
        .expect("the spotted link under its first cell");
    assert_eq!(spotted.kind, LinkKind::Spotted);

    let links = terminal.links_on_screen();

    assert_eq!(
        links,
        vec![tagged, spotted],
        "one row per link, each the lookup's own hit, the tagged link's row first"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn links_on_screen_on_an_empty_screen_lists_nothing() {
    let mut terminal = autosuggest_terminal();
    assert!(
        terminal.links_on_screen().is_empty(),
        "fresh, before any update"
    );
    poll_update_until(
        &mut terminal,
        |terminal| {
            terminal
                .visible_rows()
                .first()
                .is_some_and(|row| row.trim_end().ends_with('$'))
        },
        "the prompt lands on the first row",
    );
    assert!(
        terminal.links_on_screen().is_empty(),
        "a screen holding the prompt alone"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn links_on_screen_lists_nothing_from_the_scrollback_above_the_screen() {
    let mut terminal = link_screen();
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\\r\nhttps://example.com/a?b=1\r\n",
    );
    assert_eq!(
        terminal.links_on_screen().len(),
        2,
        "the stage's own fact: both links are on screen"
    );
    let rows = screen_lines(&terminal);
    let mut scroll = Vec::new();
    for n in 0..rows + 5 {
        scroll.extend_from_slice(format!("filler {n:02}\r\n").as_bytes());
    }
    feed_term(&mut terminal, &scroll);
    let screen = visible_text(&terminal);
    assert!(
        !screen.contains("click me") && !screen.contains("example.com"),
        "the stage's own fact: both links left the screen; the screen reads {screen:?}"
    );

    assert!(
        terminal.links_on_screen().is_empty(),
        "nothing above the screen is read"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn links_on_screen_reads_a_row_through_before_the_next_row() {
    let mut terminal = link_screen();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(
        b"https://a.example/one\r\nand words here https://b.example/two\r\nhttps://c.example/three and https://d.example/four\r\nhttps://a.example/one again\r\n",
    );
    // Down as far as the screen holds, never past its last row: the
    // fifth address stands on that row.
    bytes.extend_from_slice(b"\x1b[500B\rhttps://e.example/last");
    feed_term(&mut terminal, &bytes);
    let rows = terminal.visible_rows();
    assert_eq!(
        rows.first().map(String::as_str),
        Some("$ https://a.example/one"),
        "the stage's own fact: nothing scrolled"
    );
    assert_eq!(
        rows.last().map(String::as_str),
        Some("https://e.example/last"),
        "the stage's own fact: the last address stands on the last row"
    );

    let urls: Vec<String> = terminal
        .links_on_screen()
        .iter()
        .map(|hit| hit.url.clone())
        .collect();

    assert_eq!(
        urls,
        [
            "https://a.example/one",
            "https://b.example/two",
            "https://c.example/three",
            "https://d.example/four",
            "https://a.example/one",
            "https://e.example/last",
        ],
        "each row read through before the next begins, two addresses on one row left to right, \
         and the same address twice apart on the screen kept as two rows"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn links_on_screen_keeps_the_same_address_twice_apart_on_one_row() {
    let mut terminal = link_screen();
    feed_term(
        &mut terminal,
        b"https://a.example/one and again https://a.example/one\r\n",
    );

    let urls: Vec<String> = terminal
        .links_on_screen()
        .iter()
        .map(|hit| hit.url.clone())
        .collect();

    assert_eq!(
        urls,
        ["https://a.example/one", "https://a.example/one"],
        "the same address twice apart on one row is two rows, as it is on two rows"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

/// The viewport's rows, trailing blanks trimmed, read the way the
/// grid shows them: from the line the display offset names, over the
/// screen's row count, through the history where a scrolled-back view
/// reaches.
fn viewport_rows(terminal: &Terminal) -> Vec<String> {
    let term = terminal.term.lock();
    let grid = term.grid();
    let columns = grid.columns();
    grid.display_iter()
        .map(|cell| cell.c)
        .collect::<Vec<char>>()
        .chunks(columns)
        .map(|row| row.iter().collect::<String>().trim_end().to_string())
        .collect()
}

#[test]
fn links_on_screen_reads_the_viewport_when_the_screen_is_scrolled_back() {
    let mut terminal = link_screen();
    let rows = screen_lines(&terminal);
    // Three addresses more than the screen holds rows, one per row
    // from the prompt's row on, and no newline after the last: the
    // first three rows scroll into the history.
    let mut bytes = Vec::new();
    for n in 0..rows + 3 {
        bytes.extend_from_slice(format!("https://h.example/{n}").as_bytes());
        if n != rows + 2 {
            bytes.extend_from_slice(b"\r\n");
        }
    }
    feed_term(&mut terminal, &bytes);
    assert_eq!(
        terminal.scrolled_back_lines(),
        0,
        "the stage's own fact: the screen sits at its bottom before the scroll"
    );

    terminal.scroll(TerminalScroll::Delta(3));
    assert_eq!(terminal.scrolled_back_lines(), 3);
    terminal.update();

    let viewport = viewport_rows(&terminal);
    assert_eq!(
        viewport.len(),
        rows,
        "the stage's own fact: the viewport holds the screen's rows"
    );
    assert_eq!(
        viewport.first().map(String::as_str),
        Some("$ https://h.example/0"),
        "the stage's own fact: scrolled back three, the first address, the row that scrolled into the history, is the viewport's top row"
    );
    let bottom = format!("https://h.example/{}", rows - 1);
    assert_eq!(
        viewport.last().map(String::as_str),
        Some(bottom.as_str()),
        "the stage's own fact: the viewport's bottom row carries address {}",
        rows - 1
    );

    let urls: Vec<String> = terminal
        .links_on_screen()
        .iter()
        .map(|hit| hit.url.clone())
        .collect();
    let shown: Vec<String> = (0..rows)
        .map(|n| format!("https://h.example/{n}"))
        .collect();
    assert_eq!(
        urls,
        shown,
        "scrolled back three, the list is the viewport's: the three addresses that scrolled into the history lead it, \
         and the three rows below the viewport's bottom (addresses {rows} to {}) are not in it",
        rows + 2
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}
