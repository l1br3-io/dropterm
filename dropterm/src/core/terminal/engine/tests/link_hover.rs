use super::*;
// --- link_at (link-hover spec) ---

/// Drive the vte parser straight into the engine's term — the
/// `terminal/grid.rs` probe door: no PTY, no shell echo, the bytes
/// land exactly once where the test puts them. One `update()`
/// afterwards rebuilds the spotted list the way the app's frame does.
pub(super) fn feed_term(terminal: &mut Terminal, bytes: &[u8]) {
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    {
        let mut term = terminal.term.lock();
        processor.advance(&mut *term, bytes);
    }
    terminal.update();
}

/// The first point on screen whose cell carries a hyperlink — where
/// the tagged-link tests query from. The screen is small and the
/// fixture writes one link, so the first hit is the fixture's.
pub(super) fn find_hyperlink_point(terminal: &Terminal) -> Point {
    let term = terminal.term.lock();
    let grid = term.grid();
    for line in 0..grid.screen_lines() {
        for column in 0..grid.columns() {
            let point = Point::new(
                Line(i32::try_from(line).expect("screen line counts are far below i32::MAX")),
                Column(column),
            );
            if grid[point].hyperlink().is_some() {
                return point;
            }
        }
    }
    panic!("the screen carries no hyperlink");
}

#[test]
fn a_tagged_link_outranks_a_spotted_one_at_the_same_point() {
    // The label is itself URL-shaped, so the scan spots its cells
    // too; the program's own marking still wins.
    let mut terminal = autosuggest_terminal();
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\https://example.org\x1b]8;;\x1b\\\r\n",
    );
    let point = find_hyperlink_point(&terminal);
    assert!(
        terminal
            .regex_matches
            .iter()
            .any(|entry| entry.range.contains(&point)),
        "the stage's own fact: the scan also matched the label's cells"
    );
    let hit = terminal.link_at(point).expect("a link under the point");
    assert_eq!(hit.kind, LinkKind::Tagged);
    assert_eq!(hit.url, "https://example.org");
}

#[test]
fn a_tagged_links_text_is_its_label_and_its_url_the_tagged_address() {
    let mut terminal = autosuggest_terminal();
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\\r\n",
    );
    let point = find_hyperlink_point(&terminal);
    let hit = terminal.link_at(point).expect("a link under the point");
    assert_eq!(hit.kind, LinkKind::Tagged);
    assert_eq!(hit.url, "https://example.org");
    assert_eq!(hit.text, "click me");
    assert_eq!(hit.path, None);
    assert_eq!(hit.line, None);
    assert_eq!(hit.col, None);
}

#[test]
fn a_tagged_label_overlapping_a_url_shaped_word_is_one_tagged_link() {
    // One tagged label whose middle is URL-shaped: the scan spots
    // the middle cells, yet the label's last cell still answers the
    // one tagged link, its text the whole label.
    let mut terminal = autosuggest_terminal();
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://real.example\x1b\\see https://example.org here\x1b]8;;\x1b\\\r\n",
    );
    let start = find_hyperlink_point(&terminal);
    let hit = terminal
        .link_at(start)
        .expect("a link under the label's first cell");
    assert_eq!(hit.kind, LinkKind::Tagged);
    assert_eq!(hit.url, "https://real.example");
    assert_eq!(hit.text, "see https://example.org here");
    // The overlap's stage: the scan matched inside the label.
    assert!(
        terminal
            .regex_matches
            .iter()
            .any(|entry| entry.address.contains("example.org")),
        "the stage's own fact: the scan spotted the URL-shaped middle"
    );
    // The label's last cell answers the same one tagged link.
    let last = {
        let term = terminal.term.lock();
        let grid = term.grid();
        let id = grid[start]
            .hyperlink()
            .expect("the first cell is tagged")
            .id()
            .to_string();
        let mut last = start;
        for column in 0..grid.columns() {
            let point = Point::new(start.line, Column(column));
            if grid[point].hyperlink().is_some_and(|link| link.id() == id) {
                last = point;
            }
        }
        last
    };
    let hit_at_end = terminal
        .link_at(last)
        .expect("a link under the label's last cell");
    assert_eq!(hit_at_end.kind, LinkKind::Tagged);
    assert_eq!(hit_at_end.text, "see https://example.org here");
}

#[test]
fn a_tagged_label_with_a_wide_glyph_keeps_its_spacer_cell() {
    let mut terminal = autosuggest_terminal();
    // The label reads "a見b": the wide glyph spends two cells, the
    // second a spacer.
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\a\xE8\xA6\x8Bb\x1b]8;;\x1b\\\r\n",
    );
    let start = find_hyperlink_point(&terminal);
    let spacer = {
        let term = terminal.term.lock();
        let grid = term.grid();
        (start.column.0..grid.columns())
            .map(|column| Point::new(start.line, Column(column)))
            .find(|point| grid[*point].flags.contains(Flags::WIDE_CHAR_SPACER))
            .expect("the stage's own fact: the wide glyph carries a spacer")
    };
    let hit = terminal
        .link_at(spacer)
        .expect("a link under the spacer cell");
    assert_eq!(hit.kind, LinkKind::Tagged);
    assert_eq!(hit.url, "https://example.org");
    assert_eq!(hit.text, "a見b");
}

#[test]
fn a_spotted_link_across_a_soft_wrap_is_one_link_whose_text_spans_both_rows() {
    let mut terminal = autosuggest_terminal();
    resize_cols(&mut terminal, 20);
    feed_term(&mut terminal, b"https://example.com/abcdefghijklmnop\r\n");
    let wrapped = terminal
        .regex_matches
        .iter()
        .find(|entry| entry.range.start().line != entry.range.end().line)
        .expect("the stage's own fact: the long url wrapped into a two-row match")
        .clone();
    assert_eq!(wrapped.address, "https://example.com/abcdefghijklmnop");
    let hit = terminal
        .link_at(*wrapped.range.start())
        .expect("a link under the match's first cell");
    assert_eq!(hit.kind, LinkKind::Spotted);
    assert_eq!(hit.url, "https://example.com/abcdefghijklmnop");
    assert_eq!(hit.text, "https://example.com/abcdefghijklmnop");
    // A point on the continuation row answers the same one link.
    let continuation = Point::new(
        wrapped.range.end().line,
        Column(wrapped.range.end().column.0),
    );
    let hit_at_end = terminal
        .link_at(continuation)
        .expect("a link under the match's last cell");
    assert_eq!(hit_at_end.kind, LinkKind::Spotted);
    assert_eq!(hit_at_end.text, "https://example.com/abcdefghijklmnop");
}

#[test]
fn a_point_with_no_link_answers_none() {
    let mut terminal = autosuggest_terminal();
    feed_term(&mut terminal, b"hello world\r\n");
    let point = {
        let term = terminal.term.lock();
        let grid = term.grid();
        (0..grid.screen_lines())
            .flat_map(|line| {
                (0..grid.columns()).map(move |column| {
                    (
                        Line(
                            i32::try_from(line).expect("screen line counts are far below i32::MAX"),
                        ),
                        Column(column),
                    )
                })
            })
            .map(|(line, column)| Point::new(line, column))
            .find(|point| grid[*point].c == 'o')
            .expect("the stage's own fact: the fixture's text is on screen")
    };
    assert!(terminal.link_at(point).is_none());
}

// --- the hovered link's underline writers (link-hover spec,
// criterion 4) ---

#[test]
fn hovering_a_tagged_link_feeds_the_hyperlink_hook_and_clears_the_range_hook() {
    let mut terminal = autosuggest_terminal();
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\\r\n",
    );
    let point = find_hyperlink_point(&terminal);
    let under = terminal
        .link_under_point(point)
        .expect("a link under the point");
    let id = under
        .tagged_id
        .clone()
        .expect("a tagged link carries its id");
    assert!(under.range.is_none(), "a tagged link draws no range hook");
    terminal.set_hovered_link(Some(&under));
    assert_eq!(terminal.active_hyperlink_id, Some(id));
    assert!(
        terminal.active_regex_match.is_none(),
        "the range hook stands clear under a tagged link"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn hovering_a_spotted_link_feeds_the_range_hook_and_clears_the_hyperlink_hook() {
    let mut terminal = autosuggest_terminal();
    feed_term(&mut terminal, b"https://example.com/a?b=1\r\n");
    let entry = terminal
        .regex_matches
        .first()
        .expect("the stage's own fact: the scan spotted the url")
        .clone();
    let under = terminal
        .link_under_point(*entry.range.start())
        .expect("a link under the match's first cell");
    assert_eq!(
        under.range.as_ref(),
        Some(&entry.range),
        "a spotted link carries its own range"
    );
    assert!(
        under.tagged_id.is_none(),
        "a spotted link carries no tagged id"
    );
    terminal.set_hovered_link(Some(&under));
    assert_eq!(terminal.active_regex_match, Some(entry.range));
    assert!(
        terminal.active_hyperlink_id.is_none(),
        "the hyperlink hook stands clear under a spotted link"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn leaving_the_link_clears_both_hooks() {
    let mut terminal = autosuggest_terminal();
    feed_term(&mut terminal, b"https://example.com/a?b=1\r\n");
    let entry = terminal
        .regex_matches
        .first()
        .expect("the stage's own fact: the scan spotted the url")
        .clone();
    let under = terminal
        .link_under_point(*entry.range.start())
        .expect("a link under the match's first cell");
    terminal.set_hovered_link(Some(&under));
    terminal.set_hovered_link(None);
    assert!(terminal.active_hyperlink_id.is_none());
    assert!(terminal.active_regex_match.is_none());
    terminal.input_no_scroll(&b"exit\r"[..]);
}

#[test]
fn link_under_point_and_link_at_answer_the_same_hit() {
    let mut terminal = autosuggest_terminal();
    // A tagged link and a plain url, one row apart.
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\click me\x1b]8;;\x1b\\\r\nhttps://example.com/a?b=1\r\n",
    );
    let tagged_point = find_hyperlink_point(&terminal);
    let tagged_under = terminal
        .link_under_point(tagged_point)
        .expect("a tagged link under the point");
    assert_eq!(
        terminal.link_at(tagged_point),
        Some(tagged_under.hit.clone()),
        "the two answers share one hit on the tagged link"
    );
    let entry = terminal
        .regex_matches
        .first()
        .expect("the stage's own fact: the scan spotted the url")
        .clone();
    let spotted_point = *entry.range.start();
    let spotted_under = terminal
        .link_under_point(spotted_point)
        .expect("a spotted link under the point");
    assert_eq!(
        terminal.link_at(spotted_point),
        Some(spotted_under.hit.clone()),
        "the two answers share one hit on the spotted link"
    );
    assert!(
        terminal
            .link_under_point(Point::new(Line(5), Column(2)))
            .is_none(),
        "no link, no under"
    );
    terminal.input_no_scroll(&b"exit\r"[..]);
}
