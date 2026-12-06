use super::*;
// --- the path provider's spawn gate (path-suggest) ---

#[test]
fn the_shell_allowlist_admits_the_etc_shells_regulars() {
    // The ruled default set, pinned as data: the eight
    // `/etc/shells` regulars. `nu` and `elvish` are deliberately
    // absent — an unknown shell degrades to silence, never a
    // guess.
    for shell in SHELL_ALLOWLIST {
        assert!(is_allowlisted_shell(shell), "{shell} is allowlisted");
    }
}

#[test]
fn the_spawn_gate_reads_the_spawned_programs_basename() {
    // Spawn truth arrives as the resolved program word — a path
    // for configured and recorded shells, a bare name for a
    // profile command's leading program; the gate reads the
    // basename either way.
    assert!(is_allowlisted_shell("/bin/bash"));
    assert!(is_allowlisted_shell("/usr/bin/fish"));
}

#[test]
fn the_spawn_gate_rejects_non_shells_unknown_shells_and_nothing_at_all() {
    // `ssh` and `python3` are the honesty line — those tabs never
    // suggest local paths. `nu`/`elvish` are unknown shells; a
    // custom-path shell outside the list is not a regular; the
    // empty string is the options default. All silent.
    for program in ["ssh", "python3", "nu", "elvish", "/opt/fancysh", ""] {
        assert!(
            !is_allowlisted_shell(program),
            "{program} is not allowlisted"
        );
    }
}

// --- the path provider (path-suggest) ---

#[test]
fn the_path_provider_completes_the_final_component_with_the_dir_slash() {
    let mut suggest = adopted();
    let unique = listing(&[("src", true)]);
    let shown = step_path("~/sr", Some(&unique), &mut suggest).expect("the unique match completes");
    assert_eq!(shown.suffix, "c/");
    assert_eq!(shown.source, SuggestionSource::Path);
}

#[test]
fn an_ambiguous_field_completes_its_shared_prefix_not_a_guess() {
    // src and srv both live ahead of `~/sr`: guessing `c/` is wrong
    // half the time, so the shared prefix answers — nothing new at
    // `sr`, `r` at `s` (no slash: the boundary itself is ambiguous).
    let entries = listing(&[("src", true), ("srv", true)]);
    let mut suggest = adopted();
    assert_eq!(
        step_path("~/sr", Some(&entries), &mut suggest),
        None,
        "no shared extension beyond the typed component"
    );
    let mut suggest = adopted();
    let shown =
        step_path("~/s", Some(&entries), &mut suggest).expect("the shared prefix completes");
    assert_eq!(shown.suffix, "r");
}

#[test]
fn a_name_that_prefixes_another_extends_only_to_the_prefix() {
    // `src` and `src-cache`: the shared prefix is `src`, so `~/sr`
    // completes `c` — without the slash, since the boundary between
    // the two names is ambiguous.
    let entries = listing(&[("src", true), ("src-cache", false)]);
    let mut suggest = adopted();
    let shown =
        step_path("~/sr", Some(&entries), &mut suggest).expect("the shared prefix completes");
    assert_eq!(shown.suffix, "c");
}

#[test]
fn the_trailing_token_completes_from_any_word_of_the_line() {
    // `~/sr`, `../co`, `./te`, `/usr/bi`, `sr/x` — the trailing
    // token is what completes, wherever it sits; the listing is
    // whatever the engine reduced for that token's parent.
    let entries = listing(&[("xt", true)]);
    let mut suggest = adopted();
    let shown = step_path("cd sr/x", Some(&entries), &mut suggest)
        .expect("the trailing token reaches the provider");
    assert_eq!(shown.suffix, "t/");
}

#[test]
fn plain_words_and_flags_never_reach_the_path_provider() {
    let entries = listing(&[("src", true), ("la", true)]);
    let mut suggest = adopted();
    assert_eq!(step_path("vim src", Some(&entries), &mut suggest), None);
    assert_eq!(step_path("ls -la", Some(&entries), &mut suggest), None);
}

#[test]
fn a_file_match_carries_no_slash() {
    let entries = listing(&[("alpha.txt", false), ("beta", true)]);
    let mut suggest = adopted();
    let file =
        step_path("/usr/a", Some(&entries), &mut suggest).expect("the file matches the component");
    assert_eq!(file.suffix, "lpha.txt");
    let dir = step_path("/usr/b", Some(&entries), &mut suggest)
        .expect("the directory matches the component");
    assert_eq!(dir.suffix, "eta/");
}

#[test]
fn a_fully_typed_directory_suggests_its_slash_a_file_suggests_nothing() {
    let dirs = listing(&[("src", true)]);
    let mut suggest = adopted();
    assert_eq!(
        step_path("~/src", Some(&dirs), &mut suggest).map(|s| s.suffix),
        Some("/".to_string()),
        "the slash alone completes a fully typed directory"
    );
    let files = listing(&[("src", false)]);
    assert_eq!(
        step_path("~/src", Some(&files), &mut suggest),
        None,
        "a fully typed file has nothing left to add"
    );
}

#[test]
fn dotfiles_match_only_a_dot_prefixed_component() {
    let entries = listing(&[(".hidden", true), ("afile", false)]);
    let mut suggest = adopted();
    let dot = step_path("~/.", Some(&entries), &mut suggest).expect("the dot reaches the dotfile");
    assert_eq!(dot.suffix, "hidden/");
    let plain = step_path("~/a", Some(&entries), &mut suggest)
        .expect("the plain component sees the plain entry");
    assert_eq!(plain.suffix, "file");
    assert_eq!(
        step_path("~/h", Some(&entries), &mut suggest),
        None,
        "h cannot see .hidden without the leading dot"
    );
}

#[test]
fn the_bare_home_root_completes_the_first_plain_entry() {
    // The empty component honors the dotfile convention too: the
    // first non-dot entry wins.
    let entries = listing(&[(".config", true), ("Documents", true)]);
    let mut suggest = adopted();
    let shown =
        step_path("~", Some(&entries), &mut suggest).expect("the HOME root lists its entries");
    assert_eq!(shown.suffix, "Documents/");
}

#[test]
fn escapable_characters_take_a_backslash() {
    let entries = listing(&[("my file.txt", false), ("a(b)c", true)]);
    let mut suggest = adopted();
    let spaced = step_path("~/my", Some(&entries), &mut suggest).expect("a space escapes safely");
    assert_eq!(spaced.suffix, "\\ file.txt");
    let parens =
        step_path("~/a", Some(&entries), &mut suggest).expect("the metacharacters escape safely");
    assert_eq!(parens.suffix, "\\(b\\)c/");
}

#[test]
fn the_whitelist_rides_verbatim() {
    // Every whitelisted punctuation mark in one entry, plus the
    // directory slash.
    let entries = listing(&[("a-_./:=,+@%^{}z", true)]);
    let mut suggest = adopted();
    let shown = step_path("~/a", Some(&entries), &mut suggest)
        .expect("whitelisted bytes are safe to write");
    assert_eq!(shown.suffix, "-_./:=,+@%^{}z/");
}

#[test]
fn anything_the_quote_tier_cannot_save_is_silence() {
    // A newline and a control character stay unwritable in every
    // form — backslash, quote — so the entry silences.
    for (name, typed) in [
        ("bad\nname", "~/bad"),
        ("bad\x07bell", "~/bad"),
        // A name needing the quote tier that itself carries a quote:
        // the `\''` dance is voodoo, so silence.
        ("it's naïve", "~/i"),
    ] {
        let entries = listing(&[(name, true)]);
        let mut suggest = adopted();
        assert_eq!(
            step_path(typed, Some(&entries), &mut suggest),
            None,
            "{name:?} must not be suggested"
        );
    }
}

#[test]
fn printable_unusual_bytes_complete_single_quoted() {
    // The quote tier: a remainder reaching past the backslash sets,
    // all printable and quote-free, rides whole inside single quotes
    // — certainly safe to write in the POSIX shells and fish alike.
    let files = listing(&[("café", false)]);
    let mut suggest = adopted();
    let shown =
        step_path("~/caf", Some(&files), &mut suggest).expect("the printable name quotes safely");
    assert_eq!(shown.suffix, "'é'");
    let dirs = listing(&[("bad`tick", true)]);
    let mut suggest = adopted();
    let ticked =
        step_path("~/bad", Some(&dirs), &mut suggest).expect("a backtick is literal inside quotes");
    assert_eq!(ticked.suffix, "'`tick/'");
}

#[test]
fn history_outranks_the_path_provider_when_both_match() {
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("~/src/project".to_string());
    suggest.ring = ring;
    let entries = listing(&[("src", true)]);
    let shown =
        step_path("~/sr", Some(&entries), &mut suggest).expect("someone answers the path token");
    assert_eq!(shown.suffix, "c/project", "the tab's own truth first");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn the_paths_config_gate_off_restores_phase_one_exactly() {
    // One mutated field: the path provider stays silent for a
    // path token — and history keeps suggesting "gi" exactly as
    // phase 1 did, listing or not.
    let entries = listing(&[("src", true)]);
    let mut suggest = adopted();
    let before = String::from("$ ~/sr");
    let gated = Observation {
        paths_enabled: false,
        before_cursor: &before,
        cursor_column: before.len(),
        path_listing: Some(&entries),
        ..obs()
    };
    assert_eq!(step(&gated, &mut suggest), None);
    let mut suggest = adopted();
    let history = Observation {
        paths_enabled: false,
        path_listing: Some(&entries),
        ..obs()
    };
    let shown = step(&history, &mut suggest).expect("history is unaffected");
    assert_eq!(shown.suffix, "t status");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn a_spawn_gate_shut_silences_the_path_provider() {
    // The ssh honesty line, model-side: an ineligible tab never
    // suggests paths, whatever listing an observation carries.
    let entries = listing(&[("src", true)]);
    let mut suggest = adopted();
    let before = String::from("$ ~/sr");
    let gated = Observation {
        paths_eligible: false,
        before_cursor: &before,
        cursor_column: before.len(),
        path_listing: Some(&entries),
        ..obs()
    };
    assert_eq!(step(&gated, &mut suggest), None);
}

#[test]
fn the_clip_measures_the_escaped_form() {
    // "\ file.txt" is ten cells; the cursor sits at column 6, so
    // seventeen columns fit it whole and sixteen clip it — the clip
    // measures the escaped form, budgeting seven cells of prefix
    // plus the two-cell `…`.
    let entries = listing(&[("my file.txt", false)]);
    let mut suggest = adopted();
    let before = String::from("$ ~/my");
    let fits = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        columns: 17,
        path_listing: Some(&entries),
        ..obs()
    };
    let clips = Observation {
        columns: 16,
        ..fits
    };
    let whole = step(&fits, &mut suggest).expect("the escaped suffix fits whole");
    assert_eq!(whole.suffix, "\\ file.txt");
    assert_eq!(whole.visible, "\\ file.txt");
    let clipped =
        step(&clips, &mut suggest).expect("a too-wide escaped suffix still shows, clipped");
    assert_eq!(clipped.suffix, "\\ file.txt");
    assert_eq!(clipped.visible, "\\ file.…");
}

#[test]
fn no_listing_is_no_path_context() {
    // The engine reduces no listing (a plain word, an ineligible
    // tab): the provider has nothing to say.
    let mut suggest = adopted();
    assert_eq!(step_path("~/sr", None, &mut suggest), None);
}
