use super::*;
// --- the insert polish (suggest-depth, SP-D7) ---

#[test]
fn menu_accepts_append_the_trailing_space() {
    // Depth finding 5: an explicit insert that ends the line gains
    // one space — the next word is always wanted after a completed
    // command or argument.
    let mut menu = MenuState::new();
    assert!(menu.open(vec![MenuCandidate {
        label: "cargo test".to_string(),
        suffix: "est".to_string(),
        description: None,
        source: SuggestionSource::History,
    }]));
    assert_eq!(
        menu.press(MenuKey::Accept, "cargo t", MENU_VISIBLE_ROWS),
        MenuOutcome::Accepted {
            suffix: "est ".to_string()
        }
    );
}

#[test]
fn the_trailing_space_withholds_after_separators_and_assignments() {
    // A path separator invites the next path segment; an `=` ends an
    // assignment — neither wants the space.
    let mut menu = MenuState::new();
    assert!(menu.open(vec![MenuCandidate {
        label: "src/".to_string(),
        suffix: "rc/".to_string(),
        description: None,
        source: SuggestionSource::Path,
    }]));
    assert_eq!(
        menu.press(MenuKey::Accept, "s", MENU_VISIBLE_ROWS),
        MenuOutcome::Accepted {
            suffix: "rc/".to_string()
        }
    );
    let mut menu = MenuState::new();
    assert!(menu.open(vec![MenuCandidate {
        label: "FOO=".to_string(),
        suffix: "OO=".to_string(),
        description: None,
        source: SuggestionSource::History,
    }]));
    assert_eq!(
        menu.press(MenuKey::Accept, "F", MENU_VISIBLE_ROWS),
        MenuOutcome::Accepted {
            suffix: "OO=".to_string()
        },
        "the completed text ends in `=` — an assignment awaits its value, not a space"
    );
}

#[test]
fn the_trailing_space_withholds_on_an_empty_insert() {
    // A row that writes nothing (the ladder's exact-ci shape) never
    // degrades into a lone space; the exact-cs twin is the
    // two-stage Enter's Execute, not an insert at all.
    let mut menu = MenuState::new();
    assert!(menu.open(vec![MenuCandidate {
        label: "Cargo T".to_string(),
        suffix: String::new(),
        description: None,
        source: SuggestionSource::History,
    }]));
    assert_eq!(
        menu.press(MenuKey::Accept, "cargo t", MENU_VISIBLE_ROWS),
        MenuOutcome::Accepted {
            suffix: String::new()
        }
    );
}

#[test]
fn resolve_alias_returns_the_input_unmapped() {
    let aliases = HashMap::from([("gc".to_string(), "git checkout".to_string())]);
    assert_eq!(resolve_alias("git", &aliases), "git");
    assert_eq!(resolve_alias("vim", &aliases), "vim");
}

#[test]
fn resolve_alias_follows_a_chain_to_its_command() {
    // `a → gc → git checkout`: two hops, each expansion's first
    // word — the chain resolves to the command the user's
    // declaration ultimately names.
    let aliases = HashMap::from([
        ("a".to_string(), "gc".to_string()),
        ("gc".to_string(), "git checkout".to_string()),
    ]);
    assert_eq!(resolve_alias("a", &aliases), "git");
    assert_eq!(resolve_alias("gc", &aliases), "git");
}

#[test]
fn resolve_alias_terminates_a_cycle_unmapped() {
    // `a → b → a`: the walk stops at the word it would re-enter —
    // the input, as unmapped as if nothing were declared.
    let aliases = HashMap::from([
        ("a".to_string(), "b".to_string()),
        ("b".to_string(), "a".to_string()),
    ]);
    assert_eq!(resolve_alias("a", &aliases), "a");
}

#[test]
fn resolve_alias_stops_at_five_expansions() {
    // The cap is Warp's own limit now (suggest-depth spec, LG4 /
    // OQ default): five hops followed, the sixth never —
    // `a1→…→a6→git` resolves a1 to a6, and a five-hop chain whose
    // end maps to `git` resolves git whole.
    let six = HashMap::from([
        ("a1".to_string(), "a2".to_string()),
        ("a2".to_string(), "a3".to_string()),
        ("a3".to_string(), "a4".to_string()),
        ("a4".to_string(), "a5".to_string()),
        ("a5".to_string(), "a6".to_string()),
        ("a6".to_string(), "git".to_string()),
    ]);
    assert_eq!(resolve_alias("a1", &six), "a6");
    let five = HashMap::from([
        ("b1".to_string(), "b2".to_string()),
        ("b2".to_string(), "b3".to_string()),
        ("b3".to_string(), "b4".to_string()),
        ("b4".to_string(), "b5".to_string()),
        ("b5".to_string(), "git status".to_string()),
    ]);
    assert_eq!(resolve_alias("b1", &five), "git");
}

#[test]
fn history_outranks_a_mapped_alias() {
    // The shipped rule verbatim: after one real `gc cheese`, the
    // tab's own truth answers before the re-targeted table ever
    // gets the seat.
    let aliases = HashMap::from([("gc".to_string(), "git checkout".to_string())]);
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("gc cheese".to_string());
    suggest.ring = ring;
    let shown = step_typed_aliased("gc che", &aliases, &mut suggest).expect("someone answers");
    assert_eq!(shown.suffix, "ese", "the tab's own truth first");
    assert_eq!(shown.source, SuggestionSource::History);
}

#[test]
fn the_ssh_gate_silences_the_alias_tier() {
    // The map is local-machine truth the user declared for their
    // local shell: on a tab spawned as ssh it stays silent, riding
    // the same `paths_eligible` gate paths/catalog/specs already
    // ride.
    let aliases = HashMap::from([("gc".to_string(), "git checkout".to_string())]);
    let before = String::from("$ gc che");
    let observation = Observation {
        paths_eligible: false,
        before_cursor: &before,
        cursor_column: before.len(),
        aliases: &aliases,
        ..obs()
    };
    let mut suggest = specs_suggest();
    assert_eq!(step(&observation, &mut suggest), None);
}

// --- the history store (suggest-depth) ---

#[test]
fn a_commit_records_the_cwd_the_command_ran_in() {
    let mut suggest = adopted();
    // Idle typing refreshes the capture but records nothing.
    step(
        &Observation {
            before_cursor: "$ cargo test",
            cursor_column: 12,
            ..obs()
        },
        &mut suggest,
    );
    // Enter: the child takes the foreground, and the commit pairs
    // the command with the cwd the observation carried.
    step(
        &Observation {
            foreground_child: true,
            working_cwd: Some("/src/dropterm"),
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(
        suggest.cwd_by_command.get("cargo test").map(String::as_str),
        Some("/src/dropterm"),
        "the commit records the command's working directory"
    );
}

#[test]
fn a_commit_hands_the_store_the_command_and_its_cwd() {
    let mut suggest = adopted();
    step(
        &Observation {
            before_cursor: "$ just check",
            cursor_column: 12,
            ..obs()
        },
        &mut suggest,
    );
    step(
        &Observation {
            foreground_child: true,
            working_cwd: Some("/src/dropterm"),
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(
        suggest.take_store_commit(),
        Some(("just check".to_string(), Some("/src/dropterm".to_string()))),
        "the persistence cue carries the command and its context"
    );
    assert_eq!(suggest.take_store_commit(), None, "the handoff is one-shot");
}

#[test]
fn the_store_round_trips_a_restart_with_order_and_context() {
    let mut store = HistoryStore::new();
    commit_store(&mut store, "cargo test", Some("/src/dropterm"));
    commit_store(&mut store, "just check", Some("/just"));
    commit_store(&mut store, "ls", None);
    let text = history_store_text(&store).expect("the store serializes");
    let parsed = parse_history_store(&text).expect("the store parses back");
    assert_eq!(parsed.version, HISTORY_STORE_VERSION);
    let mut revived = Suggest::new();
    revived.seed_history_contexted(
        parsed
            .entries
            .into_iter()
            .map(|entry| (entry.command, entry.cwd)),
    );
    assert_eq!(
        revived.ring.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["cargo test", "just check", "ls"],
        "the revived ring keeps the store's order"
    );
    assert_eq!(
        revived.cwd_by_command.get("cargo test").map(String::as_str),
        Some("/src/dropterm"),
        "the context rides through the restart"
    );
    assert!(
        !revived.cwd_by_command.contains_key("ls"),
        "a contextless entry stays contextless"
    );
}

#[test]
fn the_store_rejects_garbage_and_wrong_versions() {
    assert_eq!(parse_history_store("not ron at all"), None);
    let wrong = HistoryStore {
        version: HISTORY_STORE_VERSION + 1,
        ..HistoryStore::new()
    };
    let text = history_store_text(&wrong).expect("serializes");
    assert_eq!(
        parse_history_store(&text),
        None,
        "an unknown version never loads"
    );
}

#[test]
fn the_cap_and_dedupe_hold_with_context_present() {
    let mut suggest = Suggest::new();
    suggest.seed_history_contexted([
        ("ls".to_string(), Some("/a".to_string())),
        ("cd".to_string(), Some("/b".to_string())),
    ]);
    // A retype promotes the command and moves its context — one cwd
    // per command, the most recent.
    suggest.seed_history_contexted([("ls".to_string(), Some("/c".to_string()))]);
    assert_eq!(
        suggest.ring.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["cd", "ls"],
        "the retype promoted, never duplicated"
    );
    assert_eq!(
        suggest.cwd_by_command.get("ls").map(String::as_str),
        Some("/c")
    );
    assert_eq!(
        suggest.cwd_by_command.get("cd").map(String::as_str),
        Some("/b")
    );
    // The cap: the overflow evicts the oldest seats and their
    // contexts die with them.
    let overflow: Vec<(String, Option<String>)> = (1..=RING_CAP)
        .map(|i| (format!("cmd-{i}"), Some(format!("/dir-{i}"))))
        .collect();
    suggest.seed_history_contexted(overflow);
    assert_eq!(suggest.ring.len(), RING_CAP);
    assert!(
        !suggest.cwd_by_command.contains_key("cd"),
        "the evicted entry's context died with its seat"
    );
    assert!(!suggest.cwd_by_command.contains_key("ls"));
    assert_eq!(suggest.ring.front().map(String::as_str), Some("cmd-1"));
    assert_eq!(
        suggest.cwd_by_command.get("cmd-256").map(String::as_str),
        Some("/dir-256")
    );
}

#[test]
fn history_context_off_returns_the_recency_only_ring() {
    let mut suggest = adopted();
    step(
        &Observation {
            before_cursor: "$ git stash",
            cursor_column: 11,
            ..obs()
        },
        &mut suggest,
    );
    step(
        &Observation {
            foreground_child: true,
            working_cwd: Some("/src/dropterm"),
            history_context: false,
            ..obs()
        },
        &mut suggest,
    );
    assert_eq!(
        suggest.ring.back().map(String::as_str),
        Some("git stash"),
        "the ring still records, recency-only"
    );
    assert!(suggest.cwd_by_command.is_empty(), "no context captured");
    assert_eq!(suggest.take_store_commit(), None, "no persistence cue");
}

// --- the context-first ranking (suggest-depth, SP-D3) ---

#[test]
fn menu_history_ranks_cwd_matches_first_recency_among_equals() {
    let suggest = context_suggest();
    let o = Observation {
        before_cursor: "$ git",
        cursor_column: 5,
        working_cwd: Some("/a"),
        ..obs()
    };
    assert_eq!(
        context_history_rows(&suggest, &o),
        vec![
            "git push".to_string(),
            "git status".to_string(),
            "git log".to_string(),
            "git pull".to_string(),
        ],
        "the /a entries lead (recency among them), then the rest recency-first"
    );
}

#[test]
fn the_ghosts_history_choice_agrees_with_the_menus_first_row() {
    let mut suggest = context_suggest();
    let o = Observation {
        before_cursor: "$ git",
        cursor_column: 5,
        working_cwd: Some("/a"),
        ..obs()
    };
    let showing = step(&o, &mut suggest).expect("history answers");
    assert_eq!(
        showing.suffix, " push",
        "the cwd-matching entry wins the ghost"
    );
    let rows = context_history_rows(&suggest, &o);
    assert_eq!(
        rows.first().map(String::as_str),
        Some("git push"),
        "the ghost's single choice is the menu's first history row"
    );
}

// --- the match ladder (suggest-depth, SP-D4) ---

/// The menu's history rows for a typed segment, labels only.
fn ladder_history_rows(suggest: &Suggest, o: &Observation<'_>, typed: &str) -> Vec<String> {
    candidates(typed, suggest, o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::History)
        .map(|row| row.label)
        .collect()
}

#[test]
fn the_ladder_orders_exact_cs_exact_ci_prefix_then_fuzzy() {
    let mut suggest = Suggest::new();
    // Oldest first: a fuzzy-only shape, an exact-ci twin, a prefix
    // extension, and the exact-cs entry itself.
    suggest.seed_history([
        "cargo".to_string(),
        "CrGO".to_string(),
        "crgo-test".to_string(),
        "crgo".to_string(),
    ]);
    let o = Observation {
        before_cursor: "$ crgo",
        cursor_column: 6,
        ..obs()
    };
    let rows = candidates("crgo", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::History)
        .map(|row| (row.label, row.suffix))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![
            ("crgo".to_string(), String::new()),
            ("CrGO".to_string(), String::new()),
            ("crgo-test".to_string(), "-test".to_string()),
            ("cargo".to_string(), String::new()),
        ],
        "exact-cs leads exact-ci leads prefix, fuzzy last — and a row that does not cs-extend the line carries no suffix (the honest-write rule)"
    );
}

#[test]
fn fuzzy_rows_order_by_descending_score_not_recency() {
    let mut suggest = Suggest::new();
    // Recency answers clock first; the scorer's contiguous `lk` in
    // slack beats the gapped one in clock (the record's consecutive-
    // run bonus and gap penalties), so score order must win.
    suggest.seed_history(["hat".to_string(), "cart".to_string()]);
    let o = Observation {
        before_cursor: "$ at",
        cursor_column: 4,
        ..obs()
    };
    assert_eq!(
        ladder_history_rows(&suggest, &o, "at"),
        vec!["hat".to_string(), "cart".to_string()]
    );
}

#[test]
fn punctuation_only_queries_never_fuzz() {
    let mut suggest = Suggest::new();
    suggest.seed_history(["rm -rf /tmp".to_string(), "--flag x".to_string()]);
    let o = Observation {
        before_cursor: "$ -",
        cursor_column: 3,
        ..obs()
    };
    assert_eq!(
        ladder_history_rows(&suggest, &o, "-"),
        vec!["--flag x".to_string()],
        "the punctuation gate keeps rm -rf out of the fuzzy rung (a subsequence of one dash is noise)"
    );
}

#[test]
fn the_fuzzy_toggle_restores_the_prefix_ladder() {
    let mut suggest = Suggest::new();
    suggest.seed_history(["hat".to_string(), "atlas".to_string(), "cart".to_string()]);
    let on = Observation {
        before_cursor: "$ at",
        cursor_column: 4,
        ..obs()
    };
    assert_eq!(
        ladder_history_rows(&suggest, &on, "at"),
        vec!["atlas".to_string(), "hat".to_string(), "cart".to_string()],
        "the prefix rung stays ahead of the fuzzy rows while the toggle is on"
    );
    let off = Observation {
        before_cursor: "$ at",
        cursor_column: 4,
        menu_fuzzy: false,
        ..obs()
    };
    assert_eq!(
        ladder_history_rows(&suggest, &off, "at"),
        vec!["atlas".to_string()],
        "off removes the fuzzy rung alone — exact and prefix rows stay"
    );
}

// --- the env-var tier (suggest-depth, SP-D5) ---

/// A tiny spawn-truth name set for the env tier's pins.
static ENV_NAMES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
    vec![
        "HOME".to_string(),
        "HOSTNAME".to_string(),
        "PATH".to_string(),
    ]
});

fn env_obs(before_cursor: &'static str, column: usize) -> Observation<'static> {
    Observation {
        before_cursor,
        cursor_column: column,
        env_names: &ENV_NAMES,
        ..obs()
    }
}

#[test]
fn env_fragments_complete_at_the_argument_position() {
    let suggest = adopted();
    let o = env_obs("$ echo $HO", 10);
    let mut ghost = adopted();
    let showing = step(&o, &mut ghost).expect("the env tier answers");
    assert_eq!(showing.suffix, "ME", "$HO ghosts to the plain $HOME form");
    let rows = candidates("echo $HO", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Env)
        .map(|row| (row.label, row.suffix))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![
            ("$HOME".to_string(), "ME".to_string()),
            ("$HOSTNAME".to_string(), "STNAME".to_string()),
        ],
        "the ladder over the names, each row carrying its append-only suffix"
    );
}

#[test]
fn env_fragments_complete_at_the_command_position() {
    let suggest = adopted();
    let o = env_obs("$ $HO", 5);
    let rows = candidates("$HO", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Env)
        .map(|row| row.label)
        .collect::<Vec<_>>();
    assert_eq!(rows, vec!["$HOME".to_string(), "$HOSTNAME".to_string()]);
}

#[test]
fn the_braced_fragment_completes_the_closed_name_form() {
    let suggest = adopted();
    let o = env_obs("$ echo ${HO", 11);
    let mut ghost = adopted();
    let showing = step(&o, &mut ghost).expect("the env tier answers");
    assert_eq!(
        showing.suffix, "ME}",
        "${{HO}} ghosts to the closed ${{HOME}} form"
    );
    let rows = candidates("echo ${HO", &suggest, &o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::Env)
        .map(|row| (row.label, row.suffix))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec![
            ("${HOME}".to_string(), "ME}".to_string()),
            ("${HOSTNAME}".to_string(), "STNAME}".to_string()),
        ],
        "the braced form closes itself — the ${{name}} replacement, append-only"
    );
}

#[test]
fn env_rows_stay_silent_over_ssh() {
    let suggest = adopted();
    let o = Observation {
        paths_eligible: false,
        ..env_obs("$ echo $HO", 10)
    };
    assert!(
        candidates("echo $HO", &suggest, &o)
            .into_iter()
            .all(|row| row.source != SuggestionSource::Env),
        "the wrong machine's env is silence (the shared spawn gate)"
    );
}

// --- the corpus audit (suggest-depth, SP-D8) ---

/// Warp's command-signatures coverage list, the audit's yardstick
/// (suggest-depth spec, LG3): the pinned rev's 496 top-level command
/// names, vendored offline with attribution.
const WARP_CORPUS: &str = include_str!("../../../../../../scripts/warp-corpus-coverage.txt");

/// The audit's name view of a tier: the loader's own parse, so the
/// audit and the runtime agree on what a command is.
fn tier_names(text: &str) -> Vec<String> {
    parse_completions(text)
        .expect("the tier parses under the schema")
        .into_iter()
        .map(|command| command.name)
        .collect()
}

/// The yardstick's names: the vendored list's non-comment lines.
fn warp_corpus_names() -> Vec<String> {
    WARP_CORPUS
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn the_corpus_audit_names_its_gaps_against_warp() {
    // The audit (suggest-depth spec, LG3 / SP-D8): DropTerm's merged
    // corpus — the core floor plus the extended tier, unique names —
    // diffed against Warp's pinned corpus offline. The merged count,
    // the coverage count, and the gap list itself are pinned: any
    // corpus regeneration or yardstick drift names exactly what
    // moved. The 98 gaps are shell builtins with nothing static to
    // extract (cd, export, while …) and generator-only specs (php,
    // composer …) — filling them wants generator support, recorded
    // as the follow-up, never guessed here.
    let mut merged: Vec<String> = tier_names(CORE_TIER);
    merged.extend(tier_names(EXTENDED_TIER));
    merged.sort();
    merged.dedup();
    // 93 core + 527 extended. The extractor seats the tier by
    // DECLARED name because several Fig spec files declare one
    // command (`autojump` and `j`, `broot` and `br`, `ns`, `tns` and
    // `nativescript`, `swagger-typescript-api` and `sta`), so a
    // census by spec file overcounts what a user can type. The 93rd
    // core name is `dropterm` itself, seated from the hand-maintained
    // sidecar beside the corpus specs.
    assert_eq!(merged.len(), 620, "the merged corpus's unique commands");

    let warp = warp_corpus_names();
    assert_eq!(warp.len(), 496, "the yardstick's commands");
    let merged_set: std::collections::HashSet<&str> = merged.iter().map(String::as_str).collect();
    let covered: Vec<&String> = warp
        .iter()
        .filter(|name| merged_set.contains(name.as_str()))
        .collect();
    assert_eq!(
        covered.len(),
        398,
        "Warp's commands the merged corpus covers"
    );
    let gaps: Vec<String> = warp
        .into_iter()
        .filter(|name| !merged_set.contains(name.as_str()))
        .collect();
    assert_eq!(
        gaps,
        vec![
            "ack",
            "apt-get",
            "aptitude",
            "atlas",
            "awk",
            "az",
            "cd",
            "claude",
            "cloudflared",
            "codex",
            "composer",
            "copilot",
            "cosign",
            "create-video",
            "dd",
            "dirname",
            "django-admin",
            "dnf",
            "do",
            "doppler",
            "dotslash",
            "drush",
            "elif",
            "else",
            "exec",
            "expo",
            "expo-cli",
            "export",
            "fastly",
            "fig-teams@latest",
            "flutter",
            "fly",
            "flyctl",
            "for",
            "fvm",
            "gsutil",
            "hasura",
            "heroku",
            "hub",
            "hugo",
            "if",
            "index",
            "ip",
            "j",
            "journalctl",
            "kubecolor",
            "mask",
            "meteor",
            "mise",
            "mongocli",
            "mpv",
            "nano",
            "nativescript",
            "nocorrect",
            "noglob",
            "nylas",
            "oc",
            "okteto",
            "openssl",
            "pacman",
            "paru",
            "pass",
            "php",
            "pipenv",
            "pprof",
            "pscale",
            "pulumi",
            "pushd",
            "rails",
            "repeat",
            "ros2",
            "ruff",
            "sdk",
            "sfdx",
            "shopify",
            "source",
            "st2",
            "stripe",
            "task",
            "tcpdump",
            "terragrunt",
            "then",
            "time",
            "timedatectl",
            "tns",
            "tsh",
            "twilio",
            "until",
            "vagrant",
            "valet",
            "vault",
            "watch",
            "webpack",
            "while",
            "wp",
            "yay",
            "yc",
            "z",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>(),
        "the audit names its gaps — builtins and generator-only specs, never a guess"
    );
}

#[test]
fn curated_entries_win_conflicts() {
    // The overlay's conflict rule (suggest-depth spec, LG3): the
    // user's curated entry replaces the extended tier's same-named
    // command, and the embedded floor beats the extended tier —
    // curation always wins over bulk.
    let mut extended = parse_completions(EXTENDED_TIER).expect("the tier parses");
    extended.truncate(3);
    let sample = extended[0].name.clone();
    let user = vec![SpecCommand {
        name: sample.clone(),
        ..extended[0].clone()
    }];
    // Distinct-by-construction: give the curated entry a sentinel
    // description the tier's own entry does not carry.
    let mut user = user;
    user[0].description = Some("the curated verdict".to_string());
    let merged = merge_tiers(&extended, user);
    let winner = merged
        .iter()
        .find(|command| command.name == sample)
        .expect("the conflicted name survives the merge");
    assert_eq!(
        winner.description.as_deref(),
        Some("the curated verdict"),
        "the user's curated entry replaced the tier's"
    );
    // The embedded floor's own names never yield to the tier either.
    for builtin in builtin_specs() {
        let still = merged
            .iter()
            .find(|command| command.name == builtin.name)
            .expect("the floor's name survives");
        assert_eq!(
            still.description, builtin.description,
            "the floor beats the tier"
        );
    }
}

#[test]
fn the_command_counter_counts_only_top_level_tables() {
    // The caption's count (suggest-embed spec): one line opening a
    // top-level `[[commands]]` table is one command — nested
    // `[[commands.…]]` tables are a command's own shape, never
    // another command — pinned against the generated tier itself
    // (527 commands, one per declared name).
    assert_eq!(count_commands(b"[[commands]]\nname = \"a\""), 1);
    assert_eq!(
        count_commands(b"# header\n[[commands]]\n[[commands.subcommands]]\n[[commands]]"),
        2,
        "nested tables are not commands"
    );
    assert_eq!(count_commands(b""), 0);
    assert_eq!(
        count_commands(EXTENDED_TIER.as_bytes()),
        527,
        "the generated extended tier carries its 527 commands, one per declared name"
    );
}
