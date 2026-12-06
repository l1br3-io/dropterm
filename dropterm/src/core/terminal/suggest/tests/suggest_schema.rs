use super::*;
// --- the recursive spec tree (suggest-schema) ---

/// The seed's flat projection — every command, then its subcommand
/// and flag names beside their descriptions, one tab-separated line
/// per row in parse order: the shape today's parse answered before
/// the schema grew (suggest-schema spec, criterion 1), pinned in
/// `fixtures/seed-golden.txt`. Reads only `name` and `description`,
/// the two keys every tier kept, so the pin is the superset proof.
fn seed_projection(table: &[SpecCommand]) -> Vec<String> {
    let mut lines = Vec::new();
    // The golden is line-oriented; some upstream descriptions carry
    // literal newlines (`less`'s help text), so a row escapes them or
    // `golden.lines()` would split one row into many.
    let flat = |description: &str| description.replace(['\n', '\r'], "\\n");
    for command in table {
        lines.push(format!("command\t{}", command.name));
        for entry in &command.subcommands {
            lines.push(format!(
                "sub\t{}\t{}",
                entry.name,
                flat(entry.description.as_deref().unwrap_or_default())
            ));
        }
        for entry in &command.flags {
            lines.push(format!(
                "flag\t{}\t{}",
                entry.name,
                flat(entry.description.as_deref().unwrap_or_default())
            ));
        }
    }
    lines
}

/// A `script` key on a third-level subcommand (criterion 3) — valid
/// but for that one line.
const DEEP_SCRIPT_FILE: &str = include_str!("../fixtures/deep-script.toml");

#[test]
fn the_seed_parses_golden_equal_to_todays_table() {
    // The superset proof, corpus era (suggest-corpus spec): the seed
    // is now GENERATED, and it exercises the grown schema by design —
    // so the golden pins what must stay stable across a regeneration,
    // the flat names-and-descriptions rows (the row diff reads
    // first), while the every-grown-key-at-default proof moved to
    // `a_nested_fixture_round_trips_every_new_key`, which seats each
    // key explicitly. The rows were captured from the generated
    // file's own parse.
    let golden = include_str!("../fixtures/seed-golden.txt");
    let table = &*CORE_TABLE;
    let rows: Vec<&str> = golden.lines().collect();
    assert_eq!(
        seed_projection(table),
        rows,
        "the seed's names and descriptions are today's"
    );
}

#[test]
fn a_nested_fixture_round_trips_every_new_key() {
    // Three levels (docker → compose → up) carrying every key the
    // engine-rea §5 census admits plus `aliases` and
    // `filter_strategy`: a flag's short-form aliases and persistence,
    // `exclusive_on`, `hidden` on a flag and on a subcommand,
    // `priority` on two tiers, a fuzzy `filter_strategy`, arguments
    // with `template`, `optional`, `variadic`, literal `suggestions`,
    // and the sudo shape (`command = true`). Lists arrive normalized;
    // arguments keep their positional order.
    let table = parse_completions(NESTED_FILE).expect("the nested fixture parses");
    let expected = vec![SpecCommand {
        name: "docker".into(),
        description: Some("A self-sufficient runtime for containers".into()),
        aliases: vec!["dock".into()],
        priority: Some(60),
        filter_strategy: FilterStrategy::Fuzzy,
        flags: vec![SpecFlag {
            name: "--config".into(),
            description: Some("Location of client config files".into()),
            aliases: vec!["-c".into()],
            persistent: true,
            args: vec![SpecArg {
                name: "path".into(),
                template: Some(ArgTemplate::Folders),
                ..Default::default()
            }],
            ..Default::default()
        }],
        subcommands: vec![
            SpecCommand {
                name: "compose".into(),
                description: Some("Define and run multi-container applications".into()),
                flags: vec![SpecFlag {
                    name: "--file".into(),
                    description: Some("Compose configuration files".into()),
                    aliases: vec!["-f".into()],
                    args: vec![SpecArg {
                        name: "file".into(),
                        template: Some(ArgTemplate::Filepaths),
                        variadic: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                subcommands: vec![SpecCommand {
                    name: "up".into(),
                    description: Some("Create and start containers".into()),
                    priority: Some(80),
                    flags: vec![
                        SpecFlag {
                            name: "--attach".into(),
                            description: Some("Attach to dependent containers".into()),
                            hidden: true,
                            ..Default::default()
                        },
                        SpecFlag {
                            name: "--detach".into(),
                            description: Some(
                                "Detached mode: run containers in the background".into(),
                            ),
                            aliases: vec!["-d".into()],
                            exclusive_on: vec!["--attach".into()],
                            ..Default::default()
                        },
                    ],
                    args: vec![SpecArg {
                        name: "service".into(),
                        optional: true,
                        variadic: true,
                        suggestions: vec![
                            SpecEntry {
                                name: "db".into(),
                                description: None,
                            },
                            SpecEntry {
                                name: "web".into(),
                                description: Some("The web service".into()),
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            SpecCommand {
                name: "exec".into(),
                description: Some("Execute a command in a running container".into()),
                args: vec![
                    SpecArg {
                        name: "container".into(),
                        ..Default::default()
                    },
                    SpecArg {
                        name: "command".into(),
                        command: true,
                        variadic: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            SpecCommand {
                name: "trust".into(),
                hidden: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    }];
    assert_eq!(table, expected);
}

#[test]
fn an_unknown_key_at_any_depth_rejects_the_file_whole() {
    // The no-scripts boundary, as deep as the tree (suggest-schema
    // spec, criterion 3): `deny_unknown_fields` on every tier means
    // a `script` key on a third-level subcommand, a `generators` key
    // on an argument, and an unknown key on a suggestion each fail
    // the whole file. Each case carries its positive control — the
    // same file without the offending line parses — so the rejection
    // is the key's, never a tier the schema lacks.
    let valid_deep = DEEP_SCRIPT_FILE
        .lines()
        .filter(|line| !line.starts_with("script"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        parse_completions(&valid_deep).is_ok(),
        "the deep fixture is valid but for its script line"
    );
    assert!(
        parse_completions(DEEP_SCRIPT_FILE).is_err(),
        "a third-level `script` rejects the file"
    );
    let arg_tier = r#"
[[commands]]
name = "gh"

[[commands.subcommands]]
name = "pr"

[[commands.subcommands.args]]
name = "number"
"#;
    assert!(parse_completions(arg_tier).is_ok(), "the arg tier is valid");
    assert!(
        parse_completions(&format!("{arg_tier}generators = [\"gh pr list\"]\n")).is_err(),
        "a `generators` key on an arg rejects the file"
    );
    let suggestion_tier = format!(
        "{arg_tier}
[[commands.subcommands.args.suggestions]]
name = \"42\"
"
    );
    assert!(
        parse_completions(&suggestion_tier).is_ok(),
        "the suggestion tier is valid"
    );
    assert!(
        parse_completions(&format!("{suggestion_tier}icon = \"🔢\"\n")).is_err(),
        "an unknown key on a suggestion rejects the file"
    );
    let dir = completions_fixture("deep-script");
    std::fs::write(dir.join("completions.toml"), DEEP_SCRIPT_FILE).expect("fixture file");
    assert_eq!(
        load_completions_from(Some(&dir), None).as_ref(),
        builtin_specs(),
        "a deep script answers the built-in floor"
    );
}

#[test]
fn sort_normalization_holds_at_every_tier() {
    // The ruled order, recursive (suggest-schema spec, criterion 5):
    // nested subcommands, nested flags, and literal suggestions —
    // under a command's and a flag's arguments alike — sort by name
    // at parse, stable among equals (two `--a` keep their file
    // order, told apart by description); arguments are positional and
    // keep their file order whole.
    let unsorted = r#"
[[commands]]
name = "zz"

[[commands]]
name = "aa"

[[commands.subcommands]]
name = "sub-b"

[[commands.subcommands.subcommands]]
name = "deep-z"

[[commands.subcommands.subcommands]]
name = "deep-a"

[[commands.subcommands.subcommands.flags]]
name = "--z"

[[commands.subcommands.subcommands.flags.args]]
name = "level"

[[commands.subcommands.subcommands.flags.args.suggestions]]
name = "zf"

[[commands.subcommands.subcommands.flags.args.suggestions]]
name = "af"

[[commands.subcommands.subcommands.flags]]
name = "--a"

[[commands.subcommands.subcommands.flags]]
name = "--a"
description = "the second --a"

[[commands.subcommands.subcommands.args]]
name = "zeta"

[[commands.subcommands.subcommands.args]]
name = "alpha"

[[commands.subcommands.subcommands.args.suggestions]]
name = "zs"

[[commands.subcommands.subcommands.args.suggestions]]
name = "as"

[[commands.subcommands]]
name = "sub-a"
"#;
    let table = parse_completions(unsorted).expect("an unsorted nested file parses");
    let names = |commands: &[SpecCommand]| -> Vec<String> {
        commands.iter().map(|c| c.name.clone()).collect()
    };
    assert_eq!(names(&table), ["aa", "zz"], "commands sort by name");
    let aa = &table[0];
    assert_eq!(
        names(&aa.subcommands),
        ["sub-a", "sub-b"],
        "subcommands sort"
    );
    let sub_b = &aa.subcommands[1];
    assert_eq!(
        names(&sub_b.subcommands),
        ["deep-a", "deep-z"],
        "nested subcommands sort"
    );
    let deep_a = &sub_b.subcommands[0];
    let flags: Vec<(&str, Option<&str>)> = deep_a
        .flags
        .iter()
        .map(|f| (f.name.as_str(), f.description.as_deref()))
        .collect();
    assert_eq!(
        flags,
        [
            ("--a", None),
            ("--a", Some("the second --a")),
            ("--z", None)
        ],
        "nested flags sort by name, stable among equals"
    );
    let args: Vec<&str> = deep_a.args.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        args,
        ["zeta", "alpha"],
        "arguments keep positional file order"
    );
    let suggestions: Vec<&str> = deep_a.args[1]
        .suggestions
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(suggestions, ["as", "zs"], "an argument's suggestions sort");
    let flag_suggestions: Vec<&str> = deep_a.flags[2].args[0]
        .suggestions
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        flag_suggestions,
        ["af", "zf"],
        "a flag argument's suggestions sort alike"
    );
}

#[test]
fn an_accepted_flag_never_suggests_again() {
    // The dressing, end to end: `git --no-pager log --no-p` — the
    // persistent flag accepted before the descent never lists inside
    // the child, so the ghost stays silent on its own name.
    let mut suggest = specs_suggest();
    assert_eq!(
        step_typed_table("git --no-pager log --no-p", &WALKER_TABLE, &mut suggest),
        None,
        "the accepted flag does not complete itself"
    );
}

#[test]
fn a_fuzzy_node_routes_its_rows_through_filter_rank() {
    // `filter_strategy = "fuzzy"` (locked at the map gate): the docker
    // fixture's node routes through the pinned filter_rank — the
    // ranker's first caller — with the partial as the query. The
    // honest-write discipline holds under it too: a subsequence hit
    // that does not extend the typed word has no append-only suffix,
    // so it never lists (an accept writes only what extends).
    assert!(
        menu_table("docker cse", &NESTED_TABLE).is_empty(),
        "a subsequence hit that does not extend the word never carries a suffix"
    );
    assert_eq!(
        menu_labels(&menu_table("docker co", &NESTED_TABLE)),
        ["compose"],
        "an extending prefix at the fuzzy node still answers"
    );
}
