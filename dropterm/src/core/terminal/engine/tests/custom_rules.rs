use super::link_hover::feed_term;
use super::*;

use crate::core::config::LinkRule;

fn rule(name: &str, pattern: &str, template: &str) -> LinkRule {
    LinkRule {
        name: name.to_owned(),
        pattern: pattern.to_owned(),
        template: template.to_owned(),
    }
}

fn issue_rule() -> LinkRule {
    rule(
        "issue",
        r"#(\d+)",
        "https://github.com/l1br3-io/dropterm/issues/$1",
    )
}

fn deploy_ticket_rule() -> LinkRule {
    rule(
        "deploy-ticket",
        "DEP-([0-9]+)",
        "dropterm://agent.ticket?id=$1",
    )
}

/// The test terminal's options, carrying `rules`.
fn options_with(rules: &[LinkRule]) -> TerminalOptions {
    TerminalOptions {
        input_mode: InputMode::Rich,
        autosuggestions_menu_auto: true,
        link_rules: rules.to_vec(),
        ..isolated_options()
    }
}

/// A test terminal constructed with `rules` in its options.
fn rules_terminal(rules: &[LinkRule]) -> Terminal {
    rich_terminal_over(|options| options.link_rules = rules.to_vec())
}

/// The compiled rules' names, in the engine's order.
fn compiled_names(terminal: &Terminal) -> Vec<&str> {
    terminal
        .link_rules
        .iter()
        .map(|rule| rule.name.as_str())
        .collect()
}

/// The scan's list as (text, address) pairs in list order: what the
/// pass built, before any lookup picks one.
fn entries(terminal: &Terminal) -> Vec<(String, String)> {
    let term = terminal.term.lock();
    terminal
        .regex_matches
        .iter()
        .map(|entry| (grid_range_text(&term, &entry.range), entry.address.clone()))
        .collect()
}

/// Every on-screen point whose cell carries `c`, in reading order.
fn points_of(terminal: &Terminal, c: char) -> Vec<Point> {
    let term = terminal.term.lock();
    let grid = term.grid();
    (0..grid.screen_lines())
        .flat_map(|line| {
            (0..grid.columns()).map(move |column| {
                Point::new(
                    Line(i32::try_from(line).expect("screen line counts are far below i32::MAX")),
                    Column(column),
                )
            })
        })
        .filter(|point| grid[*point].c == c)
        .collect()
}

fn spotted(url: &str, text: &str) -> LinkHit {
    LinkHit {
        kind: LinkKind::Spotted,
        url: url.to_owned(),
        text: text.to_owned(),
        path: None,
        line: None,
        col: None,
    }
}

// --- the pass (link-rules Task 3) ---

#[test]
fn an_empty_rule_list_leaves_the_built_in_scan_unchanged() {
    // `link_rules` absent from the config: the options carry the empty
    // list, and the pass builds the built-in scan's list alone, entry
    // for entry.
    let mut terminal = rules_terminal(&[]);
    assert!(compiled_names(&terminal).is_empty());
    feed_term(&mut terminal, b"see #123 and https://example.com/a?b=1\r\n");
    assert_eq!(
        entries(&terminal),
        [(
            "https://example.com/a?b=1".to_owned(),
            "https://example.com/a?b=1".to_owned()
        )]
    );
    let hash = points_of(&terminal, '#')
        .pop()
        .expect("the fixture's # is on screen");
    assert_eq!(terminal.link_at(hash), None);
}

#[test]
fn a_rule_match_yields_a_spotted_link_whose_address_is_the_filled_template() {
    // The spec's two rules, on the spec's own examples, beside a URL
    // the built-in scan spots in the same row.
    let mut terminal = rules_terminal(&[issue_rule(), deploy_ticket_rule()]);
    feed_term(
        &mut terminal,
        b"see #123, DEP-45 and https://example.com/a?b=1\r\n",
    );
    let hash = points_of(&terminal, '#')
        .pop()
        .expect("the fixture's # is on screen");
    assert_eq!(
        terminal.link_at(hash),
        Some(spotted(
            "https://github.com/l1br3-io/dropterm/issues/123",
            "#123"
        ))
    );
    let dee = points_of(&terminal, 'D')
        .pop()
        .expect("the fixture's D is on screen");
    assert_eq!(
        terminal.link_at(dee),
        Some(spotted("dropterm://agent.ticket?id=45", "DEP-45"))
    );
    // A point inside the match answers the same link.
    let five = Point::new(dee.line, Column(dee.column.0 + 3));
    assert_eq!(
        terminal.link_at(five).map(|hit| hit.url).as_deref(),
        Some("dropterm://agent.ticket?id=45")
    );

    // The list stands winner-first, the overlap chooser's order once
    // rules are present (Task 4): the longest match first, here the
    // built-in's URL, then DEP-45, then #123. The three do not meet, so
    // each point still answers its own entry.
    assert_eq!(
        entries(&terminal),
        [
            (
                "https://example.com/a?b=1".to_owned(),
                "https://example.com/a?b=1".to_owned()
            ),
            (
                "DEP-45".to_owned(),
                "dropterm://agent.ticket?id=45".to_owned()
            ),
            (
                "#123".to_owned(),
                "https://github.com/l1br3-io/dropterm/issues/123".to_owned()
            ),
        ]
    );
}

#[test]
fn a_rule_match_is_not_trimmed_where_the_built_in_would_trim() {
    // One row, one rule whose pattern admits a trailing comma or
    // period, and a URL that ends in a period.
    let mut terminal = rules_terminal(&[rule("trail", "#[0-9]+[,.]?", "https://e.example/$0")]);
    feed_term(
        &mut terminal,
        b"fixed #12, and #34. see https://example.com/x.\r\n",
    );
    // The rule's matches keep their last character, in the text and in
    // the address alike.
    let hashes = points_of(&terminal, '#');
    assert_eq!(hashes.len(), 2, "the fixture's two # are on screen");
    assert_eq!(
        terminal.link_at(hashes[0]),
        Some(spotted("https://e.example/#12,", "#12,"))
    );
    assert_eq!(
        terminal.link_at(hashes[1]),
        Some(spotted("https://e.example/#34.", "#34."))
    );
    // The built-in's own entry in the same row loses its period: the
    // trimming a rule's match never sees.
    let aitch = points_of(&terminal, 'h')
        .pop()
        .expect("the fixture's url is on screen");
    assert_eq!(
        terminal.link_at(aitch),
        Some(spotted("https://example.com/x", "https://example.com/x"))
    );
}

// --- the compile's two sites (link-rules Task 3) ---

// The skipped rule's printed line is walk row 3's to prove: its text is
// `compile_rules`' own, pinned in `core::links::compiled_rules`, the
// `dropterm:` namespace is the engine's print, and a test cannot read
// stdout. What a test can read is which rules stand after each site.
#[test]
fn the_rules_compile_at_construction_and_again_when_the_configured_list_changes() {
    // At construction a bad rule stands nowhere and the good one beside
    // it compiles.
    let mut terminal = rules_terminal(&[
        rule("broken-at-construction", "#(", "$0"),
        rule("first", "#([0-9]+)", "https://e.example/$1"),
    ]);
    assert_eq!(compiled_names(&terminal), ["first"]);
    feed_term(&mut terminal, b"#7\r\n");
    let hash = points_of(&terminal, '#')
        .pop()
        .expect("the fixture's # is on screen");
    assert_eq!(
        terminal.link_at(hash).map(|hit| hit.url).as_deref(),
        Some("https://e.example/7")
    );

    // A changed list applies without a respawn: at the next update the
    // new rule spots, the old one is gone, and the new bad rule is
    // skipped like the first was.
    terminal.set_config(
        &options_with(&[rule("broken-on-change", "(", "$0"), deploy_ticket_rule()]),
        &Colors::default(),
    );
    assert_eq!(compiled_names(&terminal), ["deploy-ticket"]);
    terminal.update();
    assert_eq!(
        terminal.link_at(hash),
        None,
        "the first rule's match is no link any more"
    );
    feed_term(&mut terminal, b"DEP-8\r\n");
    let dee = points_of(&terminal, 'D')
        .pop()
        .expect("the fixture's D is on screen");
    assert_eq!(
        terminal.link_at(dee).map(|hit| hit.url).as_deref(),
        Some("dropterm://agent.ticket?id=8")
    );

    // An emptied list removes the pass: the built-in scan stands alone.
    terminal.set_config(&options_with(&[]), &Colors::default());
    assert!(compiled_names(&terminal).is_empty());
}

// --- overlaps (link-rules Task 4) ---

/// The entries whose range holds `point`, as (text, address) pairs.
fn entries_at(terminal: &Terminal, point: Point) -> Vec<(String, String)> {
    let term = terminal.term.lock();
    terminal
        .regex_matches
        .iter()
        .filter(|entry| entry.range.contains(&point))
        .map(|entry| (grid_range_text(&term, &entry.range), entry.address.clone()))
        .collect()
}

#[test]
fn link_at_answers_the_longer_rule_match_where_it_overlaps_a_shorter_builtin() {
    // A rule that takes the angle brackets around a URL with it: one
    // cell longer than the built-in's match on either side, and
    // overlapping it everywhere the two meet.
    let mut terminal = rules_terminal(&[rule(
        "bracketed",
        r"<https?://[^>]+>",
        "https://mirror.example/?u=$0",
    )]);
    feed_term(&mut terminal, b"see <https://example.com/x> here\r\n");
    let aitch = points_of(&terminal, 'h')
        .first()
        .copied()
        .expect("the fixture's first h is on screen, in the url");
    assert_eq!(
        entries_at(&terminal, aitch).len(),
        2,
        "the stage's own fact: the built-in and the rule both hold the point"
    );
    assert_eq!(
        terminal.link_at(aitch),
        Some(spotted(
            "https://mirror.example/?u=<https://example.com/x>",
            "<https://example.com/x>"
        ))
    );
    // The brackets belong to the rule's match alone: the opening one
    // is a link too, though no built-in entry holds it.
    let bracket = points_of(&terminal, '<')
        .pop()
        .expect("the fixture's < is on screen");
    assert_eq!(
        terminal.link_at(bracket).map(|hit| hit.text),
        Some("<https://example.com/x>".to_owned())
    );
}

#[test]
fn link_at_answers_the_built_in_where_a_rule_match_ties_it_in_length() {
    // A rule written as the URL pattern itself, with an address of its
    // own: on a URL with nothing to trim its match is the built-in's
    // span cell for cell, and the built-in's entry answers.
    let mut terminal = rules_terminal(&[rule(
        "mirror",
        r"https?://[^\s]+",
        "https://mirror.example/?u=$0",
    )]);
    feed_term(&mut terminal, b"go https://example.com/a?b=1 now\r\n");
    let aitch = points_of(&terminal, 'h')
        .pop()
        .expect("the fixture's h is on screen");
    let holding = entries_at(&terminal, aitch);
    assert_eq!(
        holding.len(),
        2,
        "the stage's own fact: both entries hold the point"
    );
    assert_eq!(
        holding[0].0, holding[1].0,
        "the stage's own fact: the two spans match"
    );
    assert_eq!(
        terminal.link_at(aitch),
        Some(spotted(
            "https://example.com/a?b=1",
            "https://example.com/a?b=1"
        ))
    );
}

#[test]
fn a_tagged_link_still_wins_over_a_rule() {
    // A tagged label that is a rule's match too: the program's own
    // marking answers, the rule's entry notwithstanding.
    let mut terminal = rules_terminal(&[issue_rule()]);
    feed_term(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\#123\x1b]8;;\x1b\\\r\n",
    );
    let hash = points_of(&terminal, '#')
        .pop()
        .expect("the fixture's # is on screen");
    assert_eq!(
        entries_at(&terminal, hash).len(),
        1,
        "the stage's own fact: the rule matched the label's cells"
    );
    let hit = terminal.link_at(hash).expect("a link under the point");
    assert_eq!(hit.kind, LinkKind::Tagged);
    assert_eq!(hit.url, "https://example.org");
    assert_eq!(hit.text, "#123");
}
