use super::*;
// --- the menu's full candidate collection (suggest-menu) ---

#[test]
fn a_two_match_path_token_lists_both_entries_where_the_ghost_yields_the_common_prefix() {
    // The menu's reason to exist (suggest-menu spec): at `~/s` over
    // src and srv the ghost must settle for the one shared prefix
    // `r`, but the menu carries both entries whole — each with the
    // exact escaped suffix an accept writes, and no description (no
    // source carries one yet; the specs-data file is the supplier).
    let entries = listing(&[("src", true), ("srv", true)]);
    let mut suggest = adopted();
    let ghost =
        step_path("~/s", Some(&entries), &mut suggest).expect("the ghost answers the field");
    assert_eq!(
        ghost.suffix, "r",
        "the single-choice ghost settles for the shared prefix"
    );
    let observation = Observation {
        path_listing: Some(&entries),
        ..obs()
    };
    let menu = candidates("~/s", &suggest, &observation);
    let labels: Vec<&str> = menu.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["src/", "srv/"], "the menu lists both entries");
    let suffixes: Vec<&str> = menu.iter().map(|c| c.suffix.as_str()).collect();
    assert_eq!(suffixes, ["rc/", "rv/"]);
    assert!(menu.iter().all(|c| c.source == SuggestionSource::Path));
    assert!(menu.iter().all(|c| c.description.is_none()));
}

#[test]
fn the_menu_keeps_the_listing_interleaved_never_regrouped_by_type() {
    // The surveyed convention (completion-dir-file-order record,
    // 2026-11-21): no dir-vs-file grouping anywhere among the
    // fifteen surveyed tools — the menu rides the engine's
    // byte-sorted listing untouched, so a directory stays wherever
    // its name sorts between files. A files-first or dirs-first
    // regrouping would re-order these four rows.
    let entries = listing(&[
        ("Cargo.toml", false),
        ("build", true),
        ("build.rs", false),
        ("src", true),
    ]);
    let suggest = adopted();
    let observation = Observation {
        path_listing: Some(&entries),
        ..obs()
    };
    let menu = candidates("~/", &suggest, &observation);
    let labels: Vec<&str> = menu.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Cargo.toml", "build/", "build.rs", "src/"],
        "the name sort is the whole order: files and directories interleave"
    );
}

#[test]
fn the_menu_ranks_the_seats_scope_above_history() {
    // The menu's own order (suggest-menu spec, amended 2026-11-06 by
    // the maintainer's scoping report): the keyword's scope leads —
    // the seat-scoped providers above history — where the
    // single-choice ghost keeps its locked history-first
    // `source_rank`. One token cannot seat every provider at once
    // (the seats are mutually exclusive), so the pin composes three
    // tokens that each seat two: `git st` (specs over history), `~/s`
    // (path over history), and `gi` (the command seat, where no
    // keyword has settled and history still leads the catalog).
    let suggest = adopted();
    let specs_over_history = candidates("git st", &suggest, &obs());
    let sources: Vec<SuggestionSource> = specs_over_history.iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        [
            SuggestionSource::Specs,
            SuggestionSource::Specs,
            SuggestionSource::Specs,
            SuggestionSource::History
        ]
    );
    let labels: Vec<&str> = specs_over_history
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(labels, ["stage", "stash", "status", "git status"]);
    assert!(
        specs_over_history
            .windows(2)
            .all(|pair| menu_source_rank(pair[0].source) <= menu_source_rank(pair[1].source)),
        "the whole list is non-decreasing in menu_source_rank"
    );

    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("~/src/project".to_string());
    suggest.ring = ring;
    let entries = listing(&[("src", true), ("srv", true)]);
    let observation = Observation {
        path_listing: Some(&entries),
        ..obs()
    };
    let path_over_history = candidates("~/s", &suggest, &observation);
    let sources: Vec<SuggestionSource> = path_over_history.iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        [
            SuggestionSource::Path,
            SuggestionSource::Path,
            SuggestionSource::History
        ]
    );
    let labels: Vec<&str> = path_over_history.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["src/", "srv/", "~/src/project"]);

    // The command seat is the scope-less one: no command word has
    // completed, so history stays the leading context and the
    // catalog follows (the amendment moves nothing here).
    let names = catalog(&["giftopnm", "git", "gitk"]);
    let suggest = adopted();
    let observation = Observation {
        command_catalog: &names,
        ..obs()
    };
    let history_then_catalog = candidates("gi", &suggest, &observation);
    let sources: Vec<SuggestionSource> = history_then_catalog.iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        [
            SuggestionSource::History,
            SuggestionSource::History,
            SuggestionSource::Catalog,
            SuggestionSource::Catalog,
            SuggestionSource::Catalog
        ]
    );
    let labels: Vec<&str> = history_then_catalog
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(
        labels,
        ["git status", "git push", "giftopnm", "git", "gitk"]
    );
}

#[test]
fn empty_typed_input_collects_no_menu_candidates() {
    // A bare prompt has no token to complete: the collection is
    // silence — even a ring that would prefix-match everything stays
    // quiet (the open path treats an empty set as ineligible).
    let suggest = adopted();
    assert!(candidates("", &suggest, &obs()).is_empty());
}

#[test]
fn the_menu_lists_every_history_prefix_match_most_recent_first() {
    // The ghost answers with the newest match alone; the menu carries
    // the whole set, most recent first — the ring walked backwards,
    // bounded by the ring's own cap. `echo h` seats history alone
    // (echo is outside the curated table, the word is past the
    // command seat), so the order pin reads without composition.
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("echo hello".to_string());
    ring.push_back("echo hi".to_string());
    suggest.ring = ring;
    let menu = candidates("echo h", &suggest, &obs());
    let labels: Vec<&str> = menu.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["echo hi", "echo hello"], "most recent first");
    let suffixes: Vec<&str> = menu.iter().map(|c| c.suffix.as_str()).collect();
    assert_eq!(suffixes, ["i", "ello"]);
    assert!(menu.iter().all(|c| c.source == SuggestionSource::History));
}

#[test]
fn the_menu_lists_every_catalog_prefix_name() {
    // No shortest-wins at the menu (suggest-menu spec): the
    // tiebreak exists to pick one of many for the single-choice
    // ghost, and a list needs no tiebreak — `gi` carries giftopnm,
    // git, and gitk whole, in the snapshot's sorted order.
    let names = catalog(&["giftopnm", "git", "gitk"]);
    let suggest = catalog_suggest();
    let observation = Observation {
        command_catalog: &names,
        ..obs()
    };
    let menu = candidates("gi", &suggest, &observation);
    let labels: Vec<&str> = menu.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["giftopnm", "git", "gitk"]);
    let suffixes: Vec<&str> = menu.iter().map(|c| c.suffix.as_str()).collect();
    assert_eq!(suffixes, ["ftopnm", "t", "tk"]);
    assert!(menu.iter().all(|c| c.source == SuggestionSource::Catalog));
}

#[test]
fn the_menu_lists_every_spec_entry_for_the_seat() {
    // The specs table's whole strict-prefix set at each seat — and
    // the bare `--` the single-choice ghost floors to silence lists
    // the flag table whole (a list is information, not a guess; the
    // floor is the ghost's alone). Over the embedded floor the
    // expected lists are read from it, never hand-written.
    let suggest = specs_suggest();
    let subcommands = candidates("git st", &suggest, &obs());
    let labels: Vec<&str> = subcommands.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["stage", "stash", "status"]);
    let suggest = specs_suggest();
    let flags = candidates("git --", &suggest, &obs());
    let git = builtin_specs()
        .iter()
        .find(|command| command.name == "git")
        .expect("git is seated in the floor");
    let long_flags: Vec<&str> = git
        .flags
        .iter()
        .filter(|flag| flag.name.starts_with("--"))
        .map(|flag| flag.name.as_str())
        .collect();
    let labels: Vec<&str> = flags.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels, long_flags,
        "the bare `--` lists the whole long-flag table"
    );
}

#[test]
fn the_menu_lists_the_whole_subcommand_table_at_a_bare_command_word() {
    // The ghost's empty-word floor is the ghost's alone (the bare
    // `--` rule's twin): `git ` with the space echoed and nothing
    // after lists git's whole subcommand table above the history
    // lines (the 2026-11-06 amendment: the keyword's scope leads) —
    // the scoped next level the command word settles the menu into,
    // where an unscoped provider or a later seat contributes
    // nothing. Over the embedded floor the expected lists are read
    // from it, never hand-written.
    let suggest = adopted();
    let menu = candidates("git ", &suggest, &obs());
    let git = builtin_specs()
        .iter()
        .find(|command| command.name == "git")
        .expect("git is seated in the floor");
    let subcommands: Vec<&str> = git
        .subcommands
        .iter()
        .map(|command| command.name.as_str())
        .collect();
    let labels: Vec<&str> = menu.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        &labels[..subcommands.len()],
        &subcommands[..],
        "the whole subcommand table leads, the table's own order"
    );
    assert_eq!(
        &labels[subcommands.len()..],
        ["git status", "git push"],
        "then the history lines, most recent first"
    );
    let suffixes: Vec<&str> = menu
        .iter()
        .take(subcommands.len())
        .map(|c| c.suffix.as_str())
        .collect();
    assert_eq!(
        suffixes, subcommands,
        "an empty token accepts the whole word"
    );
    assert!(
        menu.iter()
            .take(subcommands.len())
            .all(|c| c.source == SuggestionSource::Specs),
        "the table rows carry the specs provenance"
    );
    // The seat rules hold at the boundary: a later seat with an
    // empty token never consults the subcommand table — checkout's
    // empty word seat answers its own argument's literal
    // suggestions and nothing else — and an unseated command's bare
    // word collects nothing (the ring holds no match either —
    // specs_suggest's `vim notes`).
    let suggest = specs_suggest();
    let checkout = candidates("git checkout ", &suggest, &obs());
    let suggestions: Vec<&str> = git
        .subcommands
        .iter()
        .find(|command| command.name == "checkout")
        .and_then(|checkout| checkout.args.first())
        .map(|arg| {
            arg.suggestions
                .iter()
                .map(|entry| entry.name.as_str())
                .collect()
        })
        .unwrap_or_default();
    let labels: Vec<&str> = checkout.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels, suggestions,
        "the leaf's empty word seat answers its argument's suggestions alone"
    );
    assert!(
        candidates("echo ", &suggest, &obs()).is_empty(),
        "an unseated command's bare word is silence"
    );
}

// --- the menu state machine (suggest-menu) ---

/// Menu rows from (label, suffix) pairs — the state machine's
/// fixtures; Specs provenance throughout (the source is not the
/// state machine's business).
fn menu_rows(entries: &[(&str, &str)]) -> Vec<MenuCandidate> {
    entries
        .iter()
        .map(|(label, suffix)| MenuCandidate {
            label: (*label).to_string(),
            suffix: (*suffix).to_string(),
            description: None,
            source: SuggestionSource::Specs,
        })
        .collect()
}

#[test]
fn open_lands_the_collection_in_source_order_and_declines_an_empty_one() {
    // The record's ruled contents: the merged collection's own
    // source order — history on top — is the display order, the
    // selection at the top, no re-ranking at open. An empty
    // collection declines to open: no candidates, no menu.
    let mut menu = MenuState::new();
    assert!(!menu.is_open());
    assert!(
        !menu.open(menu_rows(&[])),
        "an empty collection never opens the menu"
    );
    assert!(!menu.is_open());
    let rows = menu_rows(&[("git status", "atus"), ("stash", "ash")]);
    assert!(menu.open(rows.clone()));
    assert!(menu.is_open());
    assert_eq!(menu.rows(), rows.as_slice());
    assert_eq!(menu.selected(), 0, "selection lands at the top");
    assert_eq!(menu.scroll(), 0);
}

#[test]
fn move_wraps_at_both_ends_and_the_scroll_window_follows() {
    // Warp's completions menu cycles (suggest-parity spec, its
    // `cycle = true`): up from the first row lands on the last, down
    // from the last lands on the first — the clamp is gone — and
    // the scroll window follows so the selection stays visible.
    let rows: Vec<MenuCandidate> = (0..10)
        .map(|i| MenuCandidate {
            label: format!("row-{i}"),
            suffix: format!("-{i}"),
            description: None,
            source: SuggestionSource::Specs,
        })
        .collect();
    let mut menu = MenuState::new();
    menu.open(rows);
    menu.press(MenuKey::Up, "", MENU_VISIBLE_ROWS);
    assert_eq!(menu.selected(), 9, "up from the first wraps to the last");
    assert_eq!(menu.scroll(), 2, "the window follows: rows 2..10 visible");
    menu.press(MenuKey::Down, "", MENU_VISIBLE_ROWS);
    assert_eq!(menu.selected(), 0, "down from the last wraps to the first");
    assert_eq!(menu.scroll(), 0);
    for _ in 0..12 {
        menu.press(MenuKey::Down, "", MENU_VISIBLE_ROWS);
    }
    assert_eq!(menu.selected(), 2, "a longer walk cycles: 12 mod 10");
    assert_eq!(
        menu.scroll(),
        0,
        "a mid-list selection keeps the window at the top"
    );
    for _ in 0..12 {
        menu.press(MenuKey::Up, "", MENU_VISIBLE_ROWS);
    }
    assert_eq!(menu.selected(), 0);
    assert_eq!(menu.scroll(), 0);
}

#[test]
fn the_row_height_is_a_fraction_of_the_cell_that_doubles_with_it() {
    use super::{menu_hint_height, menu_row_height};

    for cell_h in [12., 20., 26.5] {
        let comfortable = menu_row_height(cell_h, false);
        let compact = menu_row_height(cell_h, true);
        assert!(
            compact < comfortable,
            "compact rows are the tighter density at cell {cell_h}"
        );
        assert!(
            comfortable >= 2. * cell_h,
            "a comfortable row holds its two text lines"
        );
        assert!(
            compact >= cell_h && comfortable < 3. * cell_h,
            "one line and its padding, never a third"
        );
        // The scaling pin: every vertical size doubles when the cell
        // does.
        assert_eq!(menu_row_height(2. * cell_h, false), 2. * comfortable);
        assert_eq!(menu_row_height(2. * cell_h, true), 2. * compact);
        assert_eq!(menu_hint_height(2. * cell_h), 2. * menu_hint_height(cell_h));
    }
}

#[test]
fn the_row_budget_caps_at_eight_half_the_pane_and_never_below_one() {
    use super::{MENU_VISIBLE_ROWS, menu_visible_rows};

    // A tall pane: the ceiling alone.
    assert_eq!(menu_visible_rows(2000., 45., 0.), MENU_VISIBLE_ROWS);
    assert_eq!(
        menu_visible_rows(720., 45., 0.),
        8,
        "exactly eight fit a 720 px half"
    );
    // About half the pane: the rest of the rows scroll.
    assert_eq!(
        menu_visible_rows(600., 45., 0.),
        6,
        "300 px over 45 px rows"
    );
    assert_eq!(menu_visible_rows(100., 45., 0.), 1);
    // The hint line is paid for first.
    assert_eq!(menu_visible_rows(600., 45., 25.), 6);
    assert_eq!(menu_visible_rows(300., 45., 25.), 2);
    assert_eq!(
        menu_visible_rows(50., 45., 25.),
        1,
        "nothing fits: one row still shows"
    );
    // A pane without the room for a row, or a hint taller than the
    // half: never below one.
    assert_eq!(menu_visible_rows(40., 45., 0.), 1);
    assert_eq!(menu_visible_rows(40., 45., 60.), 1);
    // Control: the budget follows the cell, through the row height.
    let compact = |pane_h: f32| menu_visible_rows(pane_h, menu_row_height(20., true), 0.);
    assert_eq!(compact(600.), 12.min(MENU_VISIBLE_ROWS));
    assert_eq!(compact(200.), 4);
}

#[test]
fn the_scroll_window_follows_the_budget_it_is_given() {
    // The row budget is the pane's (suggest-overlay SO-10), handed
    // to the press: with three rows to show, the window keeps the
    // selection inside those three.
    let rows: Vec<MenuCandidate> = (0..10)
        .map(|i| MenuCandidate {
            label: format!("row-{i}"),
            suffix: format!("-{i}"),
            description: None,
            source: SuggestionSource::Specs,
        })
        .collect();
    let mut menu = MenuState::new();
    menu.open(rows);
    menu.press(MenuKey::Up, "", 3);
    assert_eq!(menu.selected(), 9, "up from the first wraps to the last");
    assert_eq!(
        menu.scroll(),
        7,
        "the window follows a budget of three: rows 7..10 visible"
    );
    menu.press(MenuKey::Down, "", 3);
    assert_eq!(menu.selected(), 0);
    assert_eq!(menu.scroll(), 0);
    for _ in 0..4 {
        menu.press(MenuKey::Down, "", 3);
    }
    assert_eq!(menu.selected(), 4);
    assert_eq!(
        menu.scroll(),
        2,
        "the fifth row: the window starts at row two"
    );
}

#[test]
fn an_empty_menu_declines_navigation() {
    // The empty-menu decline (suggest-parity spec): a spent menu —
    // open implies non-empty rows, so only a closed one carries an
    // empty set — answers Noop to every navigation and stays closed.
    let mut menu = MenuState::new();
    menu.press(MenuKey::Up, "", MENU_VISIBLE_ROWS);
    menu.press(MenuKey::Down, "", MENU_VISIBLE_ROWS);
    assert!(!menu.is_open());
    assert_eq!(menu.selected(), 0);
    assert_eq!(menu.scroll(), 0);
}

#[test]
fn accept_returns_only_the_selected_suffix_then_closes() {
    // The accept's whole payload is the outcome's suffix — the exact
    // bytes input_no_scroll writes; the label never reaches the
    // PTY. After the accept the menu is closed and spent.
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("git status", "atus"), ("stash", "ash")]));
    menu.press(MenuKey::Down, "", MENU_VISIBLE_ROWS);
    assert_eq!(
        menu.press(MenuKey::Accept, "git st", MENU_VISIBLE_ROWS),
        MenuOutcome::Accepted {
            suffix: "ash ".to_string()
        }
    );
    assert!(!menu.is_open());
    assert!(menu.rows().is_empty());
    assert_eq!(
        menu.press(MenuKey::Accept, "git st", MENU_VISIBLE_ROWS),
        MenuOutcome::Noop,
        "a closed menu accepts nothing"
    );
}

#[test]
fn any_other_key_closes_the_menu() {
    // The any-other-key rule (suggest-menu spec): a press the menu
    // does not claim closes it — the press itself then flows on
    // through the normal handler (the widget's routing, Task 3).
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("stash", "ash")]));
    assert_eq!(
        menu.press(MenuKey::Other, "", MENU_VISIBLE_ROWS),
        MenuOutcome::Noop
    );
    assert!(!menu.is_open());
}

#[test]
fn enter_on_an_equal_line_executes_instead_of_accepting() {
    // Warp's two-stage Enter (suggest-parity spec): the typed line
    // already equals the selection — nothing to write — so the press
    // yields Execute: close, write nothing, the caller forwards the
    // Enter bytes and the command runs. The directory-slash rule
    // tolerates the trailing slash: `dir` against a selected `dir/`
    // is equal too.
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("git status", ""), ("other", "")]));
    assert_eq!(
        menu.press(MenuKey::Accept, "git status", MENU_VISIBLE_ROWS),
        MenuOutcome::Execute
    );
    assert!(!menu.is_open());
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("dir/", "/")]));
    assert_eq!(
        menu.press(MenuKey::Accept, "dir", MENU_VISIBLE_ROWS),
        MenuOutcome::Execute,
        "the slash tolerance"
    );
    assert!(!menu.is_open());
}

#[test]
fn selected_equals_is_the_slash_tolerant_line_check() {
    // The routing layer's pre-check (suggest-parity spec): the
    // engine answers "does the typed line already equal the
    // selection" without reaching into the rows — the exact rule the
    // two-stage Enter's Execute outcome rides, slash tolerance
    // included, and only the selected row's label ever counts.
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[
        ("git status", ""),
        ("git status --short", " --short"),
    ]));
    assert!(menu.selected_equals("git status"));
    assert!(
        !menu.selected_equals("git status --short"),
        "only the selected row's label counts"
    );
    menu.press(MenuKey::Down, "", MENU_VISIBLE_ROWS);
    assert!(menu.selected_equals("git status --short"));
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("dir/", "/")]));
    assert!(menu.selected_equals("dir"), "the slash tolerance");
    assert!(!menu.selected_equals("dirt"), "a partial is not equal");
}

#[test]
fn the_ranker_puts_prefix_hits_above_subsequence_hits() {
    // Warp's pinned policy: case-insensitive prefix first, the
    // subsequence fallback second — `drill` (prefix) outranks
    // `--dry-run`, `--dream`, and `--dr` (subsequence) whatever the
    // collection order, and the subsequence ties keep their
    // provenance order (the stable sort).
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[
        ("--dry-run", "y-run"),
        ("--dream", "eam"),
        ("--dr", "r"),
        ("drill", "ill"),
    ]));
    menu.filter("dr");
    let labels: Vec<&str> = menu.rows().iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["drill", "--dry-run", "--dream", "--dr"]);
    assert_eq!(menu.selected(), 0, "a re-rank resets the selection");
}

#[test]
fn the_ranker_matches_case_insensitively() {
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("git", "it"), ("--dry-run", "y-run")]));
    menu.filter("GI");
    let labels: Vec<&str> = menu.rows().iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["git"], "the uppercase query still prefixes");
}

#[test]
fn the_ranker_prefers_contiguous_runs_over_scattered_matches() {
    // Contiguity-aware: `--dyx` matches d-then-y adjacently (a
    // two-character run), `--day` matches scattered — the contiguous
    // run outranks, provenance order notwithstanding.
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("--day", "ay"), ("--dyx", "yx")]));
    menu.filter("dy");
    let labels: Vec<&str> = menu.rows().iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["--dyx", "--day"]);
}

#[test]
fn a_punctuation_only_query_never_falls_back_to_subsequence() {
    // Warp's own gate (matchers.rs): the subsequence fallback exists
    // only for a query with at least one alphanumeric — fuzzy
    // matches on punctuation produce poor results. At the bare `--`
    // flag seat the prefix tier answers alone.
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("x--y", "y"), ("--all", "ll")]));
    menu.filter("--");
    let labels: Vec<&str> = menu.rows().iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["--all"]);
}

#[test]
fn a_filter_that_empties_the_set_closes_the_menu() {
    // An open menu with no rows is a state the machine refuses: a
    // query nothing matches closes rather than showing an empty box.
    let mut menu = MenuState::new();
    menu.open(menu_rows(&[("stash", "ash")]));
    menu.filter("zzz");
    assert!(!menu.is_open());
    assert!(menu.rows().is_empty());
}

#[test]
fn an_empty_query_keeps_the_collection_order() {
    // The vacuous prefix: an empty filter query matches everything
    // as a prefix hit, and the stable sort keeps the merge's source
    // order untouched.
    let rows = menu_rows(&[("git status", "atus"), ("stash", "ash")]);
    let mut menu = MenuState::new();
    menu.open(rows.clone());
    menu.filter("");
    assert_eq!(menu.rows(), rows.as_slice());
}
