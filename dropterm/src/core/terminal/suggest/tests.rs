use super::*;

/// The alias map's empty default (suggest-aliases spec): the
/// no-declaration case every pre-existing test rides — an empty map
/// resolves every word to itself, today bit-for-bit.
static NO_ALIASES: std::sync::LazyLock<HashMap<String, String>> =
    std::sync::LazyLock::new(HashMap::new);

/// The clear case's defaults: an anchored idle prompt, "gi"
/// typed, and a two-entry ring. Every guard test mutates exactly
/// one field away from this.
fn obs() -> Observation<'static> {
    Observation {
        enabled: true,
        paths_eligible: true,
        paths_enabled: true,
        path_listing: None,
        commands_enabled: true,
        specs_enabled: true,
        aliases: &NO_ALIASES,
        // The loadable table's built-in default (suggest-specs-data
        // spec): every pre-existing test rides today's table,
        // bit-for-bit — no file, the curated five.
        specs_table: builtin_specs(),
        command_catalog: &[],
        // The generator stopgap (suggest-generators spec): no cached
        // sets by default — every pre-existing test rides today's
        // bit-for-bit silence.
        generator_candidates: None,
        focused: true,
        foreground_child: false,
        display_offset: 0,
        cursor_on_bottom_row: true,
        columns: 80,
        cursor_column: 4,
        before_cursor: "$ gi",
        after_cursor_blank: true,
        fresh_prompt: false,
        // The idle-delay gate's clear case (suggest-delay spec):
        // no delay, a line stable forever — today, bit-for-bit.
        delay_ms: 0,
        typed_idle_ms: u16::MAX,
        // The history-context clear case (suggest-depth spec): no
        // readable cwd, the toggle on — commits record contextless,
        // today's ring behavior bit-for-bit.
        working_cwd: None,
        history_context: true,
        // The fuzzy rung's clear case (suggest-depth spec): on, the
        // full ladder.
        menu_fuzzy: true,
        // The env tier's empty default: no names, a silent tier —
        // every pre-existing test rides today bit-for-bit.
        env_names: &[],
    }
}

/// A suggest adopted at the "$ " settle prompt, seeded with
/// history: "git push" older, "git status" most recent.
fn adopted() -> Suggest {
    let mut suggest = Suggest::new();
    let settle = Observation {
        before_cursor: "$ ",
        cursor_column: 2,
        fresh_prompt: true,
        ..obs()
    };
    step(&settle, &mut suggest);
    let mut ring = VecDeque::new();
    ring.push_back("git push".to_string());
    ring.push_back("git status".to_string());
    suggest.ring = ring;
    suggest
}

// --- the common-prefix helper ---

#[test]
fn the_shared_prefix_cuts_on_a_char_boundary() {
    // "café" and "cafe" share only "caf": the é's lead byte never
    // survives the cut.
    assert_eq!(shared_prefix("café", "cafe"), "caf");
    assert_eq!(shared_prefix("src", "src-cache"), "src");
    assert_eq!(shared_prefix("src", "srv"), "sr");
    assert_eq!(shared_prefix("alpha", "beta"), "");
}

/// The tiers parsed once per run and shared: a 4 MiB parse costs
/// seconds and the corpus and seed pins all read the same two tables
/// (the shared-fixture rule, testing.md §2), so each tier parses here
/// exactly once. Each `expect` is the schema gate — the committed
/// bytes failing it fails every consumer together, the tier named in
/// the panic.
static CORE_TABLE: std::sync::LazyLock<Vec<SpecCommand>> = std::sync::LazyLock::new(|| {
    parse_completions(CORE_TIER).expect("the generated core tier parses under the schema")
});

/// The core tier's committed bytes, named beside its companion: the
/// header pin reads this text, every parse-reading pin the fixtures
/// below, so each raw path seats in exactly one place.
const CORE_TIER: &str = include_str!("../../../../../data/completions.toml");

/// The extended tier, never embedded: installed as a data file behind
/// `autosuggestions_completions_extended` (suggest-embed).
const EXTENDED_TIER: &str = include_str!("../../../../../data/completions-extended.toml");

/// The schema's whole shape at three levels, every new key seated
/// (criterion 2); the file writes its lists out of order so the
/// expected tree below is the normalized one.
const NESTED_FILE: &str = include_str!("fixtures/nested.toml");

/// The schema fixture's docker tree, parsed once — the nesting and
/// persistence shapes its file seats at every depth.
static NESTED_TABLE: LazyLock<Vec<SpecCommand>> =
    LazyLock::new(|| parse_completions(NESTED_FILE).expect("the nested fixture parses"));

/// The walker fixture's table, parsed once per run (the shared-fixture
/// rule): the §7 shapes as one table, seated beside the built-in five
/// the way a user's file seats them.
static WALKER_TABLE: LazyLock<Vec<SpecCommand>> = LazyLock::new(|| {
    parse_completions(include_str!("fixtures/walker.toml")).expect("the walker fixture parses")
});

/// A catalog snapshot from names — sorted, as the engine's walk
/// leaves it.
fn catalog(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

/// The catalog provider's anchored suggest: adopted with a ring
/// that never matches, so history's seat stays empty and the
/// catalog is the one answering.
fn catalog_suggest() -> Suggest {
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("vim notes".to_string());
    suggest.ring = ring;
    suggest
}

/// A fixture directory under the temp root, unique per name — the
/// engine tests' std-only convention, wiped for the next run.
fn completions_fixture(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dropterm-specs-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture directory");
    dir
}

/// The menu's history rows under a working observation at "$ git"
/// in /a.
fn context_history_rows(suggest: &Suggest, o: &Observation<'_>) -> Vec<String> {
    candidates("git", suggest, o)
        .into_iter()
        .filter(|row| row.source == SuggestionSource::History)
        .map(|row| row.label)
        .collect()
}

/// An anchored suggest seeded with mixed contexts: `git status` ran
/// in /a (oldest), `git pull` in /b, `git push` in /a, and `git log`
/// contextless (newest overall — so a recency-only walk answers
/// `log`, a context-first one `push` from /a).
fn context_suggest() -> Suggest {
    let mut suggest = Suggest::new();
    let settle = Observation {
        before_cursor: "$ ",
        cursor_column: 2,
        fresh_prompt: true,
        ..obs()
    };
    step(&settle, &mut suggest);
    suggest.seed_history_contexted([
        ("git status".to_string(), Some("/a".to_string())),
        ("git pull".to_string(), Some("/b".to_string())),
        ("git push".to_string(), Some("/a".to_string())),
        ("git log".to_string(), None),
    ]);
    suggest
}

/// A reduced listing from (&str, is-dir) pairs.
fn listing(entries: &[(&str, bool)]) -> Vec<(String, bool)> {
    entries
        .iter()
        .map(|(name, dir)| (name.to_string(), *dir))
        .collect()
}

/// One collection's labels, in display order.
fn menu_labels(rows: &[MenuCandidate]) -> Vec<&str> {
    rows.iter().map(|row| row.label.as_str()).collect()
}

/// The menu's whole collection against a walker fixture table — the
/// walker's end-to-end list shape.
fn menu_table(typed: &str, table: &[SpecCommand]) -> Vec<MenuCandidate> {
    let suggest = specs_suggest();
    let observation = Observation {
        specs_table: table,
        ..obs()
    };
    candidates(typed, &suggest, &observation)
}

/// The specs provider's suggest: adopted with a ring that never
/// matches, so history's seat stays empty and the specs table is
/// the one answering.
fn specs_suggest() -> Suggest {
    let mut suggest = adopted();
    let mut ring = VecDeque::new();
    ring.push_back("vim notes".to_string());
    suggest.ring = ring;
    suggest
}

/// One anchored step with `typed` after the "$ " anchor and the
/// given parent listing — the provider's end-to-end shape.
fn step_path(
    typed: &str,
    listing: Option<&[(String, bool)]>,
    suggest: &mut Suggest,
) -> Option<Showing> {
    let mut before = String::from("$ ");
    before.push_str(typed);
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        path_listing: listing,
        ..obs()
    };
    step(&observation, suggest)
}

/// One anchored step with `typed` after the "$ " anchor — the
/// specs provider's end-to-end shape (no listing, no catalog: the
/// specs table is the only provider that can answer).
fn step_typed(typed: &str, suggest: &mut Suggest) -> Option<Showing> {
    let mut before = String::from("$ ");
    before.push_str(typed);
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        ..obs()
    };
    step(&observation, suggest)
}

/// One anchored step with `typed` after the "$ " anchor and a
/// declared alias map — the alias tier's end-to-end shape (the
/// specs table re-targeted, every other seat as `step_typed`
/// builds it).
fn step_typed_aliased(
    typed: &str,
    aliases: &HashMap<String, String>,
    suggest: &mut Suggest,
) -> Option<Showing> {
    let mut before = String::from("$ ");
    before.push_str(typed);
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        aliases,
        ..obs()
    };
    step(&observation, suggest)
}

/// One anchored step with `typed` after the "$ " anchor against a
/// walker fixture table — the walker's end-to-end ghost shape.
fn step_typed_table(typed: &str, table: &[SpecCommand], suggest: &mut Suggest) -> Option<Showing> {
    let mut before = String::from("$ ");
    before.push_str(typed);
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        specs_table: table,
        ..obs()
    };
    step(&observation, suggest)
}

/// One anchored step with `typed` after the "$ " anchor and a
/// catalog snapshot — the provider's end-to-end shape.
fn step_word(typed: &str, names: &[String], suggest: &mut Suggest) -> Option<Showing> {
    let mut before = String::from("$ ");
    before.push_str(typed);
    let observation = Observation {
        before_cursor: &before,
        cursor_column: before.len(),
        command_catalog: names,
        ..obs()
    };
    step(&observation, suggest)
}

mod command_catalog;
mod flag_specs;
mod ghost;
mod guard_table;
mod history_seed;
mod merged_seam;
mod path_suggest;
mod rich_input;
mod suggest_aliases;
mod suggest_corpus;
mod suggest_delay;
mod suggest_depth;
mod suggest_embed;
mod suggest_generators;
mod suggest_menu;
mod suggest_overlay;
mod suggest_parity;
mod suggest_schema;
mod suggest_specs_data;
mod suggest_walker;
