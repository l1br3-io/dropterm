use super::*;
// --- the loadable spec table (suggest-specs-data) ---

/// The format's whole shape in miniature: one new command, one
/// described subcommand beside a bare one, one described flag —
/// every tier the schema owns.
const GH_FILE: &str = r#"
[[commands]]
name = "gh"

[[commands.subcommands]]
name = "pr"
description = "Manage pull requests"

[[commands.subcommands]]
name = "pr-check"

[[commands.flags]]
name = "--repo"
description = "Select another repository"
"#;

#[test]
fn a_minimal_file_parses_descriptions_opt_in() {
    // One command, one described subcommand, one bare flag: the
    // format's whole shape. A missing description is `None` — the
    // menu renders clean without it; a present one parses verbatim.
    let table = parse_completions(GH_FILE).expect("a minimal valid file parses");
    assert_eq!(table.len(), 1, "one command declared");
    assert_eq!(table[0].name, "gh");
    assert_eq!(
        table[0].subcommands[0].description.as_deref(),
        Some("Manage pull requests")
    );
    assert_eq!(
        table[0].subcommands[1].description, None,
        "a missing description is None"
    );
    assert_eq!(
        table[0].flags[0].description.as_deref(),
        Some("Select another repository")
    );
}

#[test]
fn the_nesting_scan_counts_pairs_and_finds_the_cap() {
    // The pre-parse depth guard: every open bracket deepens, every
    // close shallows, and the first level past the cap answers
    // false. Brackets in strings count too — the over-rejection is
    // a file invalid for the schema anyway.
    assert!(nesting_within_cap("name = \"a\"", 64));
    assert!(nesting_within_cap("[[commands]]\nname = \"a\"", 64));
    assert!(nesting_within_cap(&"{".repeat(64), 64));
    assert!(!nesting_within_cap(&"{".repeat(65), 64));
    assert!(
        nesting_within_cap(&format!("{}{}", "{".repeat(10), "}".repeat(10)), 10),
        "closed pairs free their depth"
    );
    assert!(
        !nesting_within_cap(&format!("{}{}", "[".repeat(5), "{".repeat(61)), 64),
        "bracket kinds share one depth"
    );
}

#[test]
fn a_hostile_nesting_depth_rejects_the_layer_without_parsing() {
    // The toml 0.5 parser recurses per nesting level; a file a few
    // thousand levels deep overflows the stack — an abort no error
    // path catches, killing the app (verified against the locked
    // toml 0.5.11 with an out-of-tree probe). The depth cap hands
    // such a file the ordinary rejection: the embedded floor
    // answers, the process lives.
    let dir = completions_fixture("hostile-nesting");
    let hostile = format!("x = {}1{}", "{a = ".repeat(5000), "}".repeat(5000));
    std::fs::write(dir.join("completions.toml"), hostile).expect("seed hostile file");
    assert!(
        user_completions(&dir).is_none(),
        "a file nested past the cap is rejected, not parsed"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_script_key_rejects_the_file_whole() {
    // The no-scripts boundary, made structural (the generators
    // record's permanent rejection): a `script` key is unknown to
    // the schema and `deny_unknown_fields` rejects the whole file —
    // pinned by name at the entry tier where the Fig format
    // carries it, and joined by the `generators` shape at the
    // tiers above.
    let entry_tier = r#"
[[commands]]
name = "gh"

[[commands.subcommands]]
name = "pr"
script = "gh pr list"
"#;
    assert!(
        parse_completions(entry_tier).is_err(),
        "an entry-level `script` rejects the file"
    );
    let command_tier = r#"
[[commands]]
name = "gh"
script = "echo hi"
"#;
    assert!(
        parse_completions(command_tier).is_err(),
        "a command-level unknown key rejects the file"
    );
    let root_tier = r#"
generators = []

[[commands]]
name = "gh"
"#;
    assert!(
        parse_completions(root_tier).is_err(),
        "a root-level `generators` key rejects the file"
    );
}

#[test]
fn a_parsed_table_normalizes_to_the_ruled_order() {
    // The match policy rides sorted lists — shortest wins, ties
    // alphabetical, both falling out of `min_by_key` the way the
    // built-in's do — so parsing normalizes: commands and every
    // entry list sort by name, stable among equals.
    let unsorted = r#"
[[commands]]
name = "zb"

[[commands]]
name = "gh"

[[commands.subcommands]]
name = "zebra"

[[commands.subcommands]]
name = "pr"

[[commands.flags]]
name = "--b"

[[commands.flags]]
name = "--a"
"#;
    let table = parse_completions(unsorted).expect("an unsorted file still parses");
    let names: Vec<&str> = table.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["gh", "zb"], "commands sort by name");
    let subcommands: Vec<&str> = table[0]
        .subcommands
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(subcommands, ["pr", "zebra"], "subcommands sort by name");
    let flags: Vec<&str> = table[0].flags.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(flags, ["--a", "--b"], "flags sort by name");
}

#[test]
fn the_embedded_floor_is_the_core_tier() {
    // The compressed floor IS the generated core tier (suggest-embed
    // spec, the 2026-11-07 amendment): the `.gz` carries gzip's magic
    // and stays under the 1 MiB pin on its compressed bytes, it
    // inflates to exactly the raw file's bytes — the two cannot drift
    // apart — the parsed table is byte-identical to the corpus
    // fixture's own parse of the same text, and the old five all
    // keep their seats in it.
    use std::io::Read as _;

    let raw = include_str!("../../../../../../data/completions.toml");
    let compressed: &[u8] = include_bytes!("../../../../../../data/completions.toml.gz");
    assert_eq!(
        &compressed[..2],
        &[0x1f, 0x8b],
        "the embedded floor carries gzip's magic bytes"
    );
    assert!(
        !compressed.is_empty() && compressed.len() <= 1024 * 1024,
        "the compressed floor stays under the 1 MiB pin ({} bytes)",
        compressed.len()
    );
    let mut inflated = String::new();
    flate2::read::GzDecoder::new(compressed)
        .read_to_string(&mut inflated)
        .expect("the embedded bytes inflate");
    assert_eq!(inflated, raw, "the .gz and the raw file cannot drift apart");
    assert_eq!(
        builtin_specs(),
        &*CORE_TABLE,
        "the floor is the core tier's own parse"
    );
    for name in ["cargo", "docker", "git", "npm", "systemctl"] {
        assert!(
            builtin_specs().iter().any(|command| command.name == name),
            "{name} keeps its seat in the embedded floor"
        );
    }
}

#[test]
fn the_file_extends_the_builtin_and_redeclarations_replace() {
    // The merge ruling: the built-in five are the floor — a file
    // command adds beside them, and a re-declared command replaces
    // its built-in whole (no per-entry merging: a re-declaration is
    // the user's table for that command).
    let file = parse_completions(
        r#"
[[commands]]
name = "gh"

[[commands]]
name = "git"

[[commands.subcommands]]
name = "worktree"
"#,
    )
    .expect("a valid file parses");
    let merged = merge_tiers(&[], file);
    let names: Vec<&str> = merged.iter().map(|c| c.name.as_str()).collect();
    let floor: Vec<&str> = builtin_specs().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names, floor,
        "the floor keeps every seat (gh already seated — re-declared whole)"
    );
    let git = merged
        .iter()
        .find(|c| c.name == "git")
        .expect("git is re-declared");
    assert_eq!(
        git.subcommands.len(),
        1,
        "a re-declaration replaces the built-in whole"
    );
    assert_eq!(git.subcommands[0].name, "worktree");
}

#[test]
fn merge_whole_leaks_nothing_either_direction_at_depth() {
    // The merge rule against the grown tree (suggest-schema spec,
    // criterion 4, pinned for the three-layer merge suggest-embed
    // builds on it): a re-declared command with nested content
    // replaces its built-in whole — the built-in's flags never leak
    // into the re-declaration, the re-declaration's nested tiers
    // arrive intact, and no other command loses a leaf. Whole-tree
    // equality is the pin: PartialEq now reaches every depth.
    let file = parse_completions(
        r#"
[[commands]]
name = "git"

[[commands.subcommands]]
name = "worktree"
description = "Manage multiple working trees"

[[commands.subcommands.flags]]
name = "--quiet"

[[commands.subcommands.subcommands]]
name = "add"
"#,
    )
    .expect("a valid nested file parses");
    let merged = merge_tiers(&[], file);
    let git = merged
        .iter()
        .find(|c| c.name == "git")
        .expect("git is re-declared");
    assert!(
        git.flags.is_empty(),
        "the built-in's flags never leak into the re-declaration"
    );
    assert_eq!(
        git.subcommands.len(),
        1,
        "the built-in's subcommands are gone whole"
    );
    let worktree = &git.subcommands[0];
    assert_eq!(worktree.name, "worktree");
    assert_eq!(
        worktree.description.as_deref(),
        Some("Manage multiple working trees")
    );
    assert_eq!(worktree.flags.len(), 1, "a flag on the nested tier arrives");
    assert_eq!(worktree.flags[0].name, "--quiet");
    assert_eq!(
        worktree.subcommands.len(),
        1,
        "a third level arrives through the merge intact"
    );
    assert_eq!(worktree.subcommands[0].name, "add");
    let untouched = |name: &str| {
        let merged_command = merged
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} keeps its seat"));
        let builtin_command = builtin_specs()
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} is built in"));
        assert_eq!(
            *merged_command, *builtin_command,
            "{name} is untouched to the last leaf"
        );
    };
    untouched("docker");
    untouched("cargo");
}

#[test]
fn no_file_and_no_config_dir_answer_the_builtin_table() {
    // The fallback contract: an absent directory and an absent
    // file are both today's table — the default state is
    // byte-equivalent to the built-in (criterion 2).
    let dir = completions_fixture("absent");
    assert_eq!(
        load_completions_from(Some(&dir), None).as_ref(),
        builtin_specs(),
        "no file answers the built-in"
    );
    assert_eq!(
        load_completions_from(None, None).as_ref(),
        builtin_specs(),
        "no config directory answers the built-in"
    );
}

#[test]
fn an_invalid_or_scripted_file_answers_the_builtin_table() {
    // A file that fails to parse — broken TOML, or a `script` key
    // the schema structurally rejects — never half-loads: the
    // whole file falls back to the built-in table.
    let dir = completions_fixture("invalid");
    std::fs::write(dir.join("completions.toml"), b"[[commands\nname = broken")
        .expect("fixture file");
    assert_eq!(
        load_completions_from(Some(&dir), None).as_ref(),
        builtin_specs(),
        "broken TOML answers the built-in"
    );
    let dir = completions_fixture("scripted");
    std::fs::write(
        dir.join("completions.toml"),
        b"[[commands]]\nname = \"gh\"\n\n[[commands.subcommands]]\nname = \"pr\"\nscript = \"gh pr list\"\n",
    )
    .expect("fixture file");
    assert_eq!(
        load_completions_from(Some(&dir), None).as_ref(),
        builtin_specs(),
        "a scripted entry answers the built-in"
    );
}

#[test]
fn a_valid_file_answers_the_merged_table() {
    let dir = completions_fixture("valid");
    std::fs::write(dir.join("completions.toml"), GH_FILE).expect("fixture file");
    let table = load_completions_from(Some(&dir), None);
    let names: Vec<&str> = table.iter().map(|c| c.name.as_str()).collect();
    let floor: Vec<&str> = builtin_specs().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names, floor,
        "a valid file's table is the merge over the floor"
    );
}

#[test]
fn the_ghosts_spec_tier_answers_from_a_wider_table() {
    // The data file widens the table; it changes no rules
    // (criterion 1): the file-declared `gh` completes at the
    // subcommand seat under the unchanged strict-prefix,
    // must-extend, shortest-wins policy — `gh pr` finishing to
    // `pr-check` past the exactly-typed `pr` — and the flag seat
    // answers from the file's flags alike.
    let table = merge_tiers(&[], parse_completions(GH_FILE).expect("valid"));
    let mut suggest = specs_suggest();
    let before = String::from("$ gh pr");
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        specs_table: &table,
        ..obs()
    };
    let shown = step(&observation, &mut suggest).expect("the wider table answers");
    assert_eq!(shown.suffix, "-check");
    assert_eq!(shown.source, SuggestionSource::Specs);
    let mut suggest = specs_suggest();
    let before = String::from("$ gh --re");
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        specs_table: &table,
        ..obs()
    };
    let shown = step(&observation, &mut suggest).expect("the flag seat answers");
    assert_eq!(shown.suffix, "po");
}

#[test]
fn file_descriptions_reach_the_menu_rows() {
    // End-to-end (suggest-specs-data spec, criterion 1): a
    // description declared in the file rides the table into the
    // menu's Specs rows — the dim second column the renderer
    // already shapes — while an entry without one stays clean
    // (`None`), and every other provider's rows stay as bare as
    // ever.
    let table = merge_tiers(&[], parse_completions(GH_FILE).expect("valid"));
    let suggest = specs_suggest();
    let observation = Observation {
        specs_table: &table,
        ..obs()
    };
    // `p` is a strict prefix of both entries: the described `pr`
    // lists beside the bare `pr-check`, in the table's sorted order.
    let menu = candidates("gh p", &suggest, &observation);
    let descriptions: Vec<Option<&str>> = menu.iter().map(|c| c.description.as_deref()).collect();
    assert_eq!(
        descriptions,
        [Some("Manage pull requests"), None],
        "the described entry carries it, the bare one stays None"
    );
    let menu = candidates("gh --rep", &suggest, &observation);
    assert_eq!(
        menu[0].description.as_deref(),
        Some("Select another repository"),
        "flag entries carry descriptions alike"
    );
}
