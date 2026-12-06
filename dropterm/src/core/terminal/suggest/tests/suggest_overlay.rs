use super::*;
// --- the path rows: `./` and `../` leave every listing (suggest-overlay, SO-1) ---

#[test]
fn the_menu_path_tier_never_offers_the_dot_chain() {
    // `.` and `..` are dot-prefixed names like any other: behind a
    // non-dot component they hide, and no listing offers `./` or
    // `../`.
    let entries = listing(&[(".", true), ("..", true), ("src", true)]);
    let suggest = adopted();
    let o = Observation {
        path_listing: Some(&entries),
        before_cursor: "$ ~/",
        cursor_column: 4,
        ..obs()
    };
    let rows = candidates("~/", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Path)
        .map(|row| (row.label, row.suffix))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![("src/".to_string(), "src/".to_string())],
        "no `./` and no `../` row; an empty component's suffix is the whole entry"
    );
}

#[test]
fn the_ghost_path_tier_is_silent_on_dotdot_over_an_empty_listing() {
    // The engine's listing for an empty directory is empty
    // (`an_empty_directory_lists_nothing`), so `~/..` has nothing to
    // match. Control: one entry extending the `..` still answers,
    // so the silence is the listing's, not a dead provider.
    let mut suggest = adopted();
    let empty: Vec<(String, bool)> = Vec::new();
    let o = Observation {
        path_listing: Some(&empty),
        before_cursor: "$ ~/..",
        cursor_column: 6,
        ..obs()
    };
    assert_eq!(
        step(&o, &mut suggest),
        None,
        "`~/..` ghosts nothing over an empty listing"
    );
    let entries = listing(&[("..cache", true)]);
    let showing = step_path("~/..", Some(&entries), &mut suggest)
        .expect("a real entry extending the `..` still ghosts");
    assert_eq!(showing.suffix, "cache/");
}

#[test]
fn the_dotfile_rule_stands_for_ordinary_dotfiles() {
    let entries = listing(&[(".hidden", false), ("readme", false)]);
    let suggest = adopted();
    let o = Observation {
        path_listing: Some(&entries),
        before_cursor: "$ ~/r",
        cursor_column: 5,
        ..obs()
    };
    let rows = candidates("~/r", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Path)
        .map(|row| row.label)
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec!["readme".to_string()],
        "an ordinary dotfile hides behind a non-dot component"
    );
    // Control: the dot-prefixed component is what shows it.
    let dot = Observation {
        path_listing: Some(&entries),
        before_cursor: "$ ~/.",
        cursor_column: 4,
        ..obs()
    };
    let rows = candidates("~/.", &suggest, &dot)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Path)
        .map(|row| row.label)
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![".hidden".to_string()],
        "the typed dot shows the dotfile"
    );
}

#[test]
fn the_path_tier_widens_ci_and_fuzzy() {
    let entries = listing(&[("slt-old", false), ("slack.txt", false)]);
    let suggest = adopted();
    let o = Observation {
        path_listing: Some(&entries),
        before_cursor: "$ ~/slt",
        cursor_column: 7,
        ..obs()
    };
    let rows = candidates("~/slt", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Path)
        .map(|row| (row.label, row.suffix))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![
            ("slt-old".to_string(), "-old".to_string()),
            ("slack.txt".to_string(), String::new()),
        ],
        "the path tier rides the same ladder — the fuzzy entry lists but never carries a suffix"
    );
}

#[test]
fn ranking_without_context_falls_back_to_recency_only() {
    let suggest = context_suggest();
    let recency = vec![
        "git log".to_string(),
        "git push".to_string(),
        "git pull".to_string(),
        "git status".to_string(),
    ];
    // No readable cwd: today's walk exactly.
    let unreadable = Observation {
        before_cursor: "$ git",
        cursor_column: 5,
        ..obs()
    };
    assert_eq!(context_history_rows(&suggest, &unreadable), recency);
    // The toggle off: recency-only even with the cwd known.
    let off = Observation {
        before_cursor: "$ git",
        cursor_column: 5,
        working_cwd: Some("/a"),
        history_context: false,
        ..obs()
    };
    assert_eq!(context_history_rows(&suggest, &off), recency);
}
