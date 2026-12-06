use super::*;
// --- the curated-specs provider (flag-specs) ---

#[test]
fn the_specs_complete_a_subcommand_prefix_with_provenance() {
    // `git che` finishes to the table's checkout — the strict
    // prefix, the must-extend, and shortest-wins all met — with
    // the specs provenance the merge carries. The suffix rides
    // `escape_for_shell` like every provider; the table's
    // alphanumeric entries pass it verbatim.
    let mut suggest = specs_suggest();
    let shown = step_typed("git che", &mut suggest).expect("the specs answer the subcommand seat");
    assert_eq!(shown.suffix, "ckout");
    assert_eq!(shown.source, SuggestionSource::Specs);
}

#[test]
fn the_command_word_stays_the_catalogs_seat() {
    // `gi` is the command word being entered: the specs table
    // never completes it — the spawn catalog answers as before.
    let names = catalog(&["git"]);
    let mut suggest = specs_suggest();
    let shown = step_word("gi", &names, &mut suggest).expect("the catalog answers its seat");
    assert_eq!(shown.suffix, "t");
    assert_eq!(shown.source, SuggestionSource::Catalog);
}

#[test]
fn the_specs_gates_each_silence_the_provider() {
    // One mutated field each: the config gate off, and the spawn
    // gate shut — the ssh honesty line, riding the same gate as
    // paths and catalog by ruling (OQ 1).
    let before = String::from("$ git che");
    let gated = Observation {
        specs_enabled: false,
        before_cursor: &before,
        cursor_column: before.len(),
        ..obs()
    };
    let mut suggest = specs_suggest();
    assert_eq!(step(&gated, &mut suggest), None);
    let ineligible = Observation {
        paths_eligible: false,
        before_cursor: &before,
        cursor_column: before.len(),
        ..obs()
    };
    let mut suggest = specs_suggest();
    assert_eq!(step(&ineligible, &mut suggest), None);
}

#[test]
fn history_outranks_specs_when_both_match() {
    // The merge's ruled priority: after one real `git checkout
    // main`, the specs table never gets the seat.
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("git checkout main".to_string());
    suggest.ring = ring;
    let shown = step_typed("git che", &mut suggest).expect("someone answers");
    assert_eq!(shown.suffix, "ckout main", "the tab's own truth first");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn subcommand_seats_follow_the_walked_tree() {
    // The corpus era (suggest-embed): the walked tree answers at
    // every depth it seats — `git stash dr` finishes to stash's own
    // nested `drop` — while a word seat a leaf does not seat stays
    // silent (checkout takes a ref argument, not subcommands).
    let mut suggest = specs_suggest();
    let nested =
        step_typed("git stash dr", &mut suggest).expect("stash's own subcommand answers its depth");
    assert_eq!(nested.suffix, "op");
    assert_eq!(nested.source, SuggestionSource::Specs);
    let mut suggest = specs_suggest();
    assert_eq!(
        step_typed("git checkout che", &mut suggest),
        None,
        "a leaf's argument seat consults nothing it does not seat"
    );
}

#[test]
fn a_bare_trailing_space_is_no_subcommand_word_at_all() {
    // The catalog's empty-word rule, one policy across providers:
    // `git ` with the space echoed carries no word to match.
    let mut suggest = specs_suggest();
    assert_eq!(step_typed("git ", &mut suggest), None);
}

#[test]
fn flags_answer_at_the_node_that_seats_them() {
    // The corpus era (suggest-embed): the walked tree seats each
    // flag where upstream seats it — `git commit --am` finishes to
    // commit's own `--amend`, and git's root flags are not in that
    // list — while the root's own flags answer at the root
    // (`git --ba` → `--bare`), the hyphens riding verbatim through
    // the escape rule's whitelist.
    let mut suggest = specs_suggest();
    let own =
        step_typed("git commit --am", &mut suggest).expect("commit's own flag answers its node");
    assert_eq!(own.suffix, "end");
    assert_eq!(own.source, SuggestionSource::Specs);
    let mut suggest = specs_suggest();
    let root =
        step_typed("git --ba", &mut suggest).expect("the root's own flag answers the root seat");
    assert_eq!(root.suffix, "re");
}

#[test]
fn flag_and_subcommand_matches_follow_the_ruled_policy() {
    // The same policy over the corpus's own names: `docker pu` lands
    // on the alphabetically-first of the equal-length pull and push
    // (shortest wins, ties alphabetical), and a fully typed
    // subcommand has nothing left to add (the match must extend).
    let mut suggest = specs_suggest();
    let tied = step_typed("docker pu", &mut suggest).expect("a tie still answers");
    assert_eq!(tied.suffix, "ll");
    assert_eq!(tied.source, SuggestionSource::Specs);
    let mut suggest = specs_suggest();
    assert_eq!(
        step_typed("git checkout", &mut suggest),
        None,
        "the exactly-typed subcommand suggests nothing"
    );
}

#[test]
fn a_bare_double_dash_is_silence_at_the_flag_seat() {
    // The no-information floor (suggest-accuracy spec): a flag-seat
    // token of exactly `--` matches every long flag in the table
    // equally — the shortest-wins tiebreak picks one with no
    // evidence. One character past the dashes discriminates, and
    // stays ruled behavior.
    let mut suggest = specs_suggest();
    assert_eq!(
        step_typed("git --", &mut suggest),
        None,
        "a bare `--` carries no discrimination among flags"
    );
    let mut suggest = specs_suggest();
    let shown = step_typed("git --b", &mut suggest).expect("one character past the dashes answers");
    assert_eq!(shown.suffix, "are");
    assert_eq!(shown.source, SuggestionSource::Specs);
}

#[test]
fn the_subcommand_seat_stays_strong_at_one_character() {
    // Ruled unchanged (suggest-accuracy spec): the subcommand seat is
    // curated and small — strong even at one character — so the
    // floors never touch it. `git a` → `add` is the spec's pinned
    // example.
    let mut suggest = specs_suggest();
    let shown = step_typed("git a", &mut suggest).expect("the curated subcommand seat answers");
    assert_eq!(shown.suffix, "dd");
    assert_eq!(shown.source, SuggestionSource::Specs);
}

#[test]
fn the_core_tiers_commands_subcommands_answer_their_seats() {
    // One behavioral sample per old-five command over the embedded
    // floor (suggest-embed): the corpus's own trees answer the seats
    // — docker's `ps` is the shortest `p` word, npm's `it` the
    // shortest `i`, systemctl's `stop` the shortest `st` — the same
    // policy over the wider pool.
    let mut suggest = specs_suggest();
    let shortest = step_typed("docker p", &mut suggest).expect("docker's seat answers");
    assert_eq!(shortest.suffix, "s");
    let mut suggest = specs_suggest();
    let stopped = step_typed("systemctl st", &mut suggest).expect("systemctl's seat answers");
    assert_eq!(
        stopped.suffix, "op",
        "stop is the shortest of start/status/stop"
    );
    let mut suggest = specs_suggest();
    let installed = step_typed("npm i", &mut suggest).expect("npm's seat answers");
    assert_eq!(installed.suffix, "t");
}

#[test]
fn a_command_outside_the_table_stays_silent() {
    // The provider is silent, never a guess: zzz is not in the
    // embedded floor, so its argument seats answer nothing (python3
    // IS seated now — the corpus era's generosity).
    let mut suggest = specs_suggest();
    assert_eq!(step_typed("zzz wha", &mut suggest), None);
}
