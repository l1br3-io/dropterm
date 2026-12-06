use super::*;
// --- the token shape (the merged seam's input vocabulary) ---

#[test]
fn command_position_holds_while_the_first_word_is_open() {
    assert!(is_command_position("gi"));
    // Leading whitespace never starts an argument.
    assert!(is_command_position("  car"));
    // The escaped space keeps the word open — still command
    // position.
    assert!(is_command_position("git\\ myp"));
}

#[test]
fn command_position_ends_at_the_first_unescaped_whitespace() {
    assert!(!is_command_position("git che"));
    assert!(!is_command_position("echo he"));
}

#[test]
fn the_trailing_token_carves_the_word_being_entered() {
    assert_eq!(trailing_token("git che"), "che");
    // The escaped space keeps the word open: the carve yields the
    // whole still-open word.
    assert_eq!(trailing_token("git\\ myp"), "git\\ myp");
    assert_eq!(trailing_token("  car"), "car");
    assert_eq!(trailing_token("git che -la"), "-la");
}

#[test]
fn a_path_shaped_token_is_the_home_root_or_carries_a_slash() {
    for token in ["~", "~/sr", "../co", "./te", "/usr/bi", "sr/x"] {
        assert!(is_path_shaped(token), "{token:?} is path-shaped");
    }
}

#[test]
fn a_plain_word_or_flag_is_not_path_shaped() {
    // A lone `.`/`..`, a `~user` reference, and a dotfile name
    // are plain words until a slash appears; flags never are.
    for token in ["src", "-la", "--flag", "che", ".", "..", ".hidden", "~jpt"] {
        assert!(!is_path_shaped(token), "{token:?} is not path-shaped");
    }
}

// --- the merged seam's dispatch ---

#[test]
fn source_rank_pins_the_ruled_priority() {
    // The ruled priority, stated as data: history answers first —
    // the tab's own truth — then path, then the curated specs,
    // then the command catalog (the specs variant slots between
    // path and catalog, renumbering there, never reordering). Each
    // later module appends its variant here; the ranks must keep
    // strictly increasing in exactly this order.
    let ruled_order = [
        SuggestionSource::History,
        SuggestionSource::Path,
        SuggestionSource::Specs,
        SuggestionSource::Catalog,
        SuggestionSource::Generator,
    ];
    assert_eq!(source_rank(SuggestionSource::History), 0);
    assert_eq!(source_rank(SuggestionSource::Path), 1);
    assert_eq!(source_rank(SuggestionSource::Specs), 2);
    assert_eq!(source_rank(SuggestionSource::Catalog), 3);
    assert_eq!(source_rank(SuggestionSource::Generator), 4);
    assert_eq!(source_rank(SuggestionSource::Env), 5);
    for pair in ruled_order.windows(2) {
        assert!(
            source_rank(pair[0]) < source_rank(pair[1]),
            "the order above is the merge's order"
        );
    }
}

#[test]
fn menu_source_rank_pins_the_scoped_first_order() {
    // The menu's own order, stated as data (suggest-menu spec,
    // amended 2026-11-06): the seat-scoped providers — path, specs,
    // generator — above history, the command catalog last (the
    // scope-less command seat keeps history as its leading
    // context). The ghost's `source_rank` stays locked
    // history-first; only the list leads with the keyword's scope.
    assert_eq!(menu_source_rank(SuggestionSource::Path), 0);
    assert_eq!(menu_source_rank(SuggestionSource::Env), 1);
    assert_eq!(menu_source_rank(SuggestionSource::Specs), 2);
    assert_eq!(menu_source_rank(SuggestionSource::Generator), 3);
    assert_eq!(menu_source_rank(SuggestionSource::History), 4);
    assert_eq!(menu_source_rank(SuggestionSource::Catalog), 5);
    // The two orders are genuinely distinct seams: history is first
    // in the ghost's table and demoted below the scoped tier in the
    // menu's alone — the amendment would silently undo itself if
    // either rank table collapsed into the other.
    assert_eq!(
        source_rank(SuggestionSource::History),
        0,
        "the ghost keeps history first"
    );
    assert!(
        menu_source_rank(SuggestionSource::History) > menu_source_rank(SuggestionSource::Generator),
        "history demoted below the scoped tier in the menu alone"
    );
}

#[test]
fn the_dispatch_asks_history_and_carries_its_provenance() {
    let suggest = adopted();
    let (suffix, source) =
        merged_candidate("gi", &suggest, &obs()).expect("history answers the clear case");
    assert_eq!(suffix, "t status");
    assert_eq!(source, SuggestionSource::History);
}
