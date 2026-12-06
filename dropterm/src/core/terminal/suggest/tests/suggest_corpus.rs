use super::*;
// --- the generated corpus tiers (suggest-corpus) ---

static EXTENDED_TABLE: std::sync::LazyLock<Vec<SpecCommand>> = std::sync::LazyLock::new(|| {
    parse_completions(EXTENDED_TIER).expect("the generated extended tier parses under the schema")
});

/// The completions sidecar, the extractor's own input beside the core
/// list: `DropTerm`'s CLI is not in the withfig corpus, so the core
/// tier's `dropterm` entry is hand-maintained (beside cli.rs, whose
/// clap surface it mirrors) and the extractor seats it into the tier.
const DROPTERM_SIDECAR: &str = include_str!("../../../../../../scripts/completions-dropterm.json");

/// The sidecar's declared names, every depth: subcommand names under
/// `subcommands`, and long flag names under `options` (a name may be
/// one string or a list of forms; only the `--` long forms seat).
fn sidecar_names(value: &serde_json::Value, subs: &mut Vec<String>, flags: &mut Vec<String>) {
    if let Some(list) = value.get("subcommands").and_then(|v| v.as_array()) {
        for sub in list {
            if let Some(name) = sub.get("name").and_then(|v| v.as_str()) {
                subs.push(name.to_string());
                sidecar_names(sub, subs, flags);
            }
        }
    }
    if let Some(list) = value.get("options").and_then(|v| v.as_array()) {
        for flag in list {
            let forms: Vec<&str> = match flag.get("name") {
                Some(serde_json::Value::String(text)) => vec![text.as_str()],
                Some(serde_json::Value::Array(forms)) => {
                    forms.iter().filter_map(|v| v.as_str()).collect()
                }
                _ => vec![],
            };
            for form in forms.into_iter().filter(|form| form.starts_with("--")) {
                flags.push(form.to_string());
            }
        }
    }
}

/// A spec tree's declared names, every depth: subcommand and flag
/// names, the floor side of the sidecar parity.
fn spec_tree_names(command: &SpecCommand, subs: &mut Vec<String>, flags: &mut Vec<String>) {
    for sub in &command.subcommands {
        subs.push(sub.name.clone());
        spec_tree_names(sub, subs, flags);
    }
    for flag in &command.flags {
        flags.push(flag.name.clone());
    }
}

/// The floor-side gate of the sidecar chain (cli.rs's suite gates the
/// sidecar against the clap surface; this one closes the chain to the
/// shipped bytes): the embedded floor's `dropterm` entry must carry
/// the sidecar's tree, name for name at every depth, both directions —
/// a regeneration that skipped the sidecar, or a spec edit that never
/// regenerated, drifts here by name.
#[test]
fn the_floor_seats_dropterms_own_cli_whole() {
    let sidecar: serde_json::Value =
        serde_json::from_str(DROPTERM_SIDECAR).expect("the sidecar parses as JSON");

    let floor = builtin_specs()
        .iter()
        .find(|command| command.name == "dropterm")
        .expect("dropterm keeps its seat in the embedded floor");
    let mut side_subs = Vec::new();
    let mut side_flags = Vec::new();
    sidecar_names(&sidecar, &mut side_subs, &mut side_flags);
    let mut floor_subs = Vec::new();
    let mut floor_flags = Vec::new();
    spec_tree_names(floor, &mut floor_subs, &mut floor_flags);

    for name in &side_subs {
        assert!(
            floor_subs.contains(name),
            "the floor's dropterm misses the sidecar subcommand '{name}' — \
             regenerate data/ from the sidecar"
        );
    }
    for name in &floor_subs {
        assert!(
            side_subs.contains(name),
            "the floor's dropterm declares '{name}', a subcommand no sidecar declares — \
             a stale regeneration rode into the tier"
        );
    }
    for name in &side_flags {
        assert!(
            floor_flags.contains(name),
            "the floor's dropterm misses the sidecar flag '--{name}' — \
             regenerate data/ from the sidecar"
        );
    }
    for name in &floor_flags {
        assert!(
            side_flags.contains(name),
            "the floor's dropterm declares '--{name}', a flag no sidecar declares — \
             a stale regeneration rode into the tier"
        );
    }
}

#[test]
fn both_generated_tiers_parse_through_the_schema() {
    // The extractor's contract (suggest-corpus spec): the Rust parser
    // is the gate — if either generated file fails the schema, the
    // script is wrong, not the schema. Both files are committed, so
    // this pin holds the committed bytes to it. The parses live in
    // the shared fixtures above, whose expects are that gate —
    // touching either table here runs it — and the non-empty floors
    // ride along.
    assert!(!CORE_TABLE.is_empty(), "the core tier carries its commands");
    assert!(
        !EXTENDED_TABLE.is_empty(),
        "the extended tier carries its commands"
    );
}

#[test]
fn the_core_tier_never_shrinks_a_command() {
    // The no-shrink golden, generalized per regeneration (suggest-
    // corpus spec): every command of the previous core file — the
    // hand-converted seed's own list — still seats in the generated
    // core tier. A regeneration that loses a command fails here; the
    // list grows when a regeneration adds names worth keeping.
    const PREVIOUS_CORE: &[&str] = &[
        "apt",
        "cargo",
        "curl",
        "docker",
        "gh",
        "git",
        "kubectl",
        "make",
        "npm",
        "pip",
        "rsync",
        "systemctl",
        "tar",
    ];
    let core = &*CORE_TABLE;
    for name in PREVIOUS_CORE {
        assert!(
            core.iter().any(|command| command.name == *name),
            "'{name}' survives every regeneration"
        );
    }
}

#[test]
fn the_two_generated_tiers_are_disjoint() {
    // The extractor refuses a name in both tiers at run time; this
    // pin holds the committed bytes to the same rule, so a hand edit
    // or a bad regeneration cannot seat one command twice.
    let core = &*CORE_TABLE;
    let extended = &*EXTENDED_TABLE;
    for command in extended {
        assert!(
            !core.iter().any(|seat| seat.name == command.name),
            "'{}' sits in both tiers — the extractor's disjointness broke",
            command.name
        );
    }
}

/// Collects every flag name in a spec tree at every depth — the
/// command's own flags, then each subcommand's whole tree — into
/// `sink` in walk order.
fn flag_names(command: &SpecCommand, sink: &mut Vec<String>) {
    for flag in &command.flags {
        sink.push(flag.name.clone());
    }
    for sub in &command.subcommands {
        flag_names(sub, sink);
    }
}

#[test]
fn every_generated_flag_name_keeps_its_dash() {
    // The seed audit's conversion rule, enforced (suggest-corpus
    // spec): every flag `name` in either tier starts with `-` — the
    // extractor asserts it at run time over the reduced trees; this
    // holds the committed bytes to the same truth.
    for (tier, table) in [("core", &*CORE_TABLE), ("extended", &*EXTENDED_TABLE)] {
        let mut flags = Vec::new();
        for command in table {
            flag_names(command, &mut flags);
        }
        for name in flags {
            assert!(
                name.starts_with('-'),
                "the {tier} tier's flag '{name}' lost its dash"
            );
        }
    }
}

#[test]
fn both_generated_headers_carry_the_notice_and_the_pin() {
    // The provenance the spec demands in both headers: the MIT notice
    // verbatim, the pinned version, the pinned sha256 — so a file
    // separated from its recipe still tells where it came from.
    for (tier, text) in [("core", CORE_TIER), ("extended", EXTENDED_TIER)] {
        assert!(
            text.contains("MIT License"),
            "the {tier} header carries the notice"
        );
        assert!(
            text.contains("2.692.3"),
            "the {tier} header carries the pinned version"
        );
        assert!(
            text.contains("b07159ef0811bc8cec28e3a3016e6ba9568d774b75b8333dc6a5f2acf7d2c3af"),
            "the {tier} header carries the pinned sha256"
        );
    }
}

#[test]
fn the_ghost_ignores_descriptions() {
    // Locked (suggest-specs-data spec, OQ 3): descriptions are the
    // menu's — the ghost is single-choice text, and a described
    // entry ghosts exactly the suffix it would bare. `Showing`
    // carries no description field, so the lock is structural;
    // this pins the behavior it buys: a re-declared, described
    // checkout ghosts the same `ckout` the bare built-in does.
    let table = merge_tiers(
        &[],
        parse_completions(
            r#"
[[commands]]
name = "git"

[[commands.subcommands]]
name = "checkout"
description = "Switch branches or restore working tree files"
"#,
        )
        .expect("valid"),
    );
    let mut suggest = specs_suggest();
    let before = String::from("$ git che");
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        specs_table: &table,
        ..obs()
    };
    let shown = step(&observation, &mut suggest).expect("the ghost answers the same");
    assert_eq!(shown.suffix, "ckout");
    assert_eq!(shown.source, SuggestionSource::Specs);
}
