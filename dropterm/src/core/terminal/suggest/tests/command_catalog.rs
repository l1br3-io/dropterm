use super::*;
// --- the command-name provider (command-catalog) ---

#[test]
fn the_catalog_completes_a_command_word_at_command_position() {
    // The empty-ring story: `gi` finishes to the shortest local
    // match with the catalog's provenance, and leading
    // whitespace never starts an argument.
    let names = catalog(&["cargo", "git", "giftopnm", "gitk"]);
    let mut suggest = catalog_suggest();
    let shown =
        step_word("gi", &names, &mut suggest).expect("the catalog answers the command word");
    assert_eq!(shown.suffix, "t");
    assert_eq!(shown.source, SuggestionSource::Catalog);
    let mut suggest = catalog_suggest();
    let spaced = step_word("  car", &names, &mut suggest)
        .expect("a space-led line is still command position");
    assert_eq!(spaced.suffix, "go");
}

#[test]
fn argument_position_never_reaches_the_catalog() {
    // The catalog completes the command word only: once a second
    // word is open, nothing it knows applies. `git che` does
    // answer — from the specs table (flag-specs' headline case),
    // never the catalog; `echo he` stays silent end to end.
    let names = catalog(&["git", "echo"]);
    let mut suggest = catalog_suggest();
    let shown = step_word("git che", &names, &mut suggest).expect("the specs table answers");
    assert_eq!(shown.suffix, "ckout");
    assert_eq!(shown.source, SuggestionSource::Specs);
    let mut suggest = catalog_suggest();
    assert_eq!(step_word("echo he", &names, &mut suggest), None);
}

#[test]
fn the_shortest_match_wins_ties_alphabetical() {
    // The ruled policy: `gi` suggests `git` ahead of `giftopnm`
    // (shortest wins), and equal lengths order alphabetically.
    let names = catalog(&["giftopnm", "git", "gitk"]);
    let mut suggest = catalog_suggest();
    let shown = step_word("gi", &names, &mut suggest).expect("someone matches");
    assert_eq!(shown.suffix, "t", "git is the shortest match");
    let tied = catalog(&["gita", "gitb"]);
    let mut suggest = catalog_suggest();
    let won = step_word("gi", &tied, &mut suggest).expect("a tie still answers");
    assert_eq!(won.suffix, "ta", "the alphabetically-first of equal length");
}

#[test]
fn a_one_character_command_word_is_silence_from_the_catalog() {
    // The no-information floor (suggest-accuracy spec): a
    // one-character strict prefix over the uncurated PATH namespace
    // carries no intent — shortest-wins among hundreds of names is a
    // coin flip. Two characters is the flagship's own threshold:
    // `gi` → `git` survives, pinned beside the silence.
    let names = catalog(&["g++", "git", "grep"]);
    let mut suggest = catalog_suggest();
    assert_eq!(
        step_word("g", &names, &mut suggest),
        None,
        "a one-character word carries no intent over the PATH catalog"
    );
    let mut suggest = catalog_suggest();
    let shown = step_word("gi", &names, &mut suggest).expect("two characters still answers");
    assert_eq!(shown.suffix, "t");
    assert_eq!(shown.source, SuggestionSource::Catalog);
}

#[test]
fn a_history_backed_one_character_word_still_suggests() {
    // History is untouched by the floor: on a lived-in tab `g`
    // completes from the tab's own ring — only the fresh-tab
    // one-character catalog flash goes quiet.
    let names = catalog(&["g++"]);
    let mut suggest = adopted();
    let shown = step_word("g", &names, &mut suggest).expect("history answers one character");
    assert_eq!(shown.suffix, "it status");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn an_exactly_typed_command_word_yields_no_catalog_candidate() {
    // The match must extend the word: `git` with `git` present
    // suggests nothing — and a bare space is no word at all.
    let names = catalog(&["git"]);
    let mut suggest = catalog_suggest();
    assert_eq!(step_word("git", &names, &mut suggest), None);
    let mut suggest = catalog_suggest();
    assert_eq!(step_word(" ", &names, &mut suggest), None);
}

#[test]
fn history_outranks_the_catalog_when_both_match() {
    // The merge's ruled priority: the tab's own past answers
    // first — after one real `git status`, the catalog's `gitk`
    // never gets a seat.
    let mut suggest = adopted();
    let names = catalog(&["gitk"]);
    let shown = step_word("gi", &names, &mut suggest).expect("someone answers");
    assert_eq!(shown.suffix, "t status", "the tab's own truth first");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn the_catalog_rides_the_same_spawn_gate_as_paths() {
    // The ssh honesty line, model-side: an ineligible tab never
    // suggests command names, whatever catalog an observation
    // carries — the catalog describes the local machine.
    let names = catalog(&["git"]);
    let mut suggest = catalog_suggest();
    let before = String::from("$ gi");
    let gated = Observation {
        paths_eligible: false,
        before_cursor: &before,
        cursor_column: before.len(),
        command_catalog: &names,
        ..obs()
    };
    assert_eq!(step(&gated, &mut suggest), None);
}

#[test]
fn the_commands_gate_off_restores_phase_one_exactly() {
    // One mutated field: the catalog stays silent for a command
    // word — and history keeps suggesting "gi" exactly as phase 1
    // did, catalog or not.
    let names = catalog(&["git"]);
    let mut suggest = catalog_suggest();
    let before = String::from("$ gi");
    let gated = Observation {
        commands_enabled: false,
        before_cursor: &before,
        cursor_column: before.len(),
        command_catalog: &names,
        ..obs()
    };
    assert_eq!(step(&gated, &mut suggest), None);
    let mut suggest = adopted();
    let history = Observation {
        commands_enabled: false,
        command_catalog: &names,
        ..obs()
    };
    let shown = step(&history, &mut suggest).expect("history is unaffected");
    assert_eq!(shown.suffix, "t status");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn a_catalog_name_the_shell_would_mangle_escapes_quotes_or_silences() {
    // The suffix rides the path provider's escape rule: a
    // spaces-named executable completes to its backslashed form, a
    // printable non-ASCII name rides the quote tier, and a name
    // neither tier saves is silence, never a wrong write.
    let spaced = catalog(&["my cmd"]);
    let mut suggest = catalog_suggest();
    let shown = step_word("my", &spaced, &mut suggest).expect("the space escapes safely");
    assert_eq!(shown.suffix, "\\ cmd");
    let odd = catalog(&["caf\u{e9}"]);
    let mut suggest = catalog_suggest();
    let quoted = step_word("caf", &odd, &mut suggest).expect("the printable name quotes safely");
    assert_eq!(quoted.suffix, "'é'");
}
