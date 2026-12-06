use super::*;
// --- the alias map (suggest-aliases) ---

#[test]
fn a_mapped_alias_ghosts_its_expansion_subcommand() {
    // The flagship (the record's ruling): `gc = "git checkout"`
    // declared, `gc che` ghosts `ckout` — the specs table re-targeted
    // at git, the token keeping its own typed seat, the same ghost
    // and provenance `git che` gives.
    let aliases = HashMap::from([("gc".to_string(), "git checkout".to_string())]);
    let mut suggest = specs_suggest();
    let shown = step_typed_aliased("gc che", &aliases, &mut suggest)
        .expect("the mapped alias re-targets the specs table");
    assert_eq!(shown.suffix, "ckout");
    assert_eq!(shown.source, SuggestionSource::Specs);
}

#[test]
fn a_mapped_alias_ghosts_its_expansion_flags() {
    // The record's other flagship, corpus era: `gc --ba` ghosts
    // git's root `--bare` — the flag seat consults the expansion
    // command's own flag list, as for the typed command.
    let aliases = HashMap::from([("gc".to_string(), "git checkout".to_string())]);
    let mut suggest = specs_suggest();
    let shown = step_typed_aliased("gc --ba", &aliases, &mut suggest)
        .expect("the flag seat rides the expansion command");
    assert_eq!(shown.suffix, "re");
    assert_eq!(shown.source, SuggestionSource::Specs);
}

#[test]
fn an_unmapped_alias_behaves_exactly_as_today() {
    // `gc che` with no `gc` declared: the table never consults a
    // guess — an unknown command is silence, the shipped rule, and
    // the empty default is this case for every word.
    let mut suggest = specs_suggest();
    assert_eq!(step_typed("gc che", &mut suggest), None);
}
