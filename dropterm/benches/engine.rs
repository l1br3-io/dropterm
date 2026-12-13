// SPDX-License-Identifier: GPL-3.0-only

//! The engine bench suite: criterion over the seam DropTerm owns — the
//! vte feed into the carried fork's `Term` (parse + damage), resize over
//! a populated scrollback, and the suggest data tier. `just bench` runs
//! it; the report is the deliverable.
//!
//! The discipline is ghostty's (`src/benchmark/AGENTS.md`, via the
//! performance-measurement record): the corpora are deterministic pure
//! functions of in-file constants, so revisions bench byte-identical
//! inputs; runs are never parallel (criterion is serial by
//! construction); and every bench asserts the release profile, which
//! `cargo bench`'s bench profile inherits and a debug run does not.

use std::hint::black_box;

use criterion::{Criterion, Throughput};
use gpui::{BenchMeasurement, bench_group, bench_main};
use serde::Deserialize;

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use dropterm::core::terminal::suggest::{SpecCommand, merge_tiers, trailing_token};

bench_group!(
    engine_benches,
    parse_ascii,
    parse_sgr,
    parse_cjk,
    feed_scroll,
    resize_scrollback,
    suggest_parse,
    suggest_merge,
    suggest_trailing_token
);
bench_main!(engine_benches);

/// The grid the benches build: a real pane shape whose setup cost stays
/// noise against a ~1 MiB feed.
const COLUMNS: usize = 80;
const SCREEN_LINES: usize = 24;

/// Per-iteration corpus size (the spec's ruled ~1 MiB sample), so the
/// whole suite measures in seconds.
const CORPUS_BYTES: usize = 1 << 20;

/// The prose vocabulary the ASCII and SGR corpora share.
const PROSE_WORDS: [&[u8]; 8] = [
    b"the",
    b"engine",
    b"parses",
    b"escape",
    b"sequences",
    b"into",
    b"grid",
    b"cells",
];

/// The scroll corpus' budget: four feeds of the parse corpora, the
/// damage-heavy shape where every line scrolls the grid.
const SCROLL_BYTES: usize = 4 << 20;

/// The resize bench's populate target: the fork's own scrollback default
/// (`Config::default().scrolling_history` is 10_000), so the grid starts
/// at its cap and a resize moves the most cells it ever will.
const SCROLLBACK_LINES: usize = 10_000;

/// The corpus generator: a fixed-seed xorshift, because a time-, env-,
/// or filesystem-derived corpus would not survive a revision comparison.
struct Xorshift(u32);

impl Xorshift {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: u32) -> u32 {
        self.next() % bound
    }
}

/// The ASCII corpus: prose-shaped lines with no escapes, the `cat` shape.
fn corpus_ascii() -> Vec<u8> {
    prose_lines(CORPUS_BYTES, 0x1D87_2B79)
}

/// Prose-shaped lines from a fixed-seed xorshift. The one generator three
/// corpora share: pure functions of the budget and the seed, so revisions
/// bench byte-identical inputs.
fn prose_lines(bytes: usize, seed: u32) -> Vec<u8> {
    let mut rng = Xorshift(seed);
    let mut corpus = Vec::with_capacity(bytes);
    while corpus.len() < bytes {
        let words = 3 + rng.below(9);
        for word in 0..words {
            if word > 0 {
                corpus.push(b' ');
            }
            corpus.extend_from_slice(PROSE_WORDS[rng.below(8) as usize]);
        }
        corpus.push(b'\n');
    }
    corpus
}

/// The SGR corpus: the prose lines with attribute runs interleaved, the
/// parse-heavy shape where every run restarts the cell styling.
fn corpus_sgr() -> Vec<u8> {
    const RUNS: [&[u8]; 6] = [b"1", b"3", b"4", b"31", b"32", b"0"];
    let mut rng = Xorshift(0x2F6E_2B17);
    let mut corpus = Vec::with_capacity(CORPUS_BYTES);
    while corpus.len() < CORPUS_BYTES {
        let words = 3 + rng.below(9);
        for word in 0..words {
            if word > 0 {
                corpus.push(b' ');
            }
            corpus.extend_from_slice(b"\x1b[");
            corpus.extend_from_slice(RUNS[rng.below(6) as usize]);
            corpus.extend_from_slice(b"m");
            corpus.extend_from_slice(PROSE_WORDS[rng.below(8) as usize]);
        }
        corpus.extend_from_slice(b"\x1b[0m\n");
    }
    corpus
}

/// The CJK corpus: wide-glyph content, the double-width cell path.
fn corpus_cjk() -> Vec<u8> {
    const PHRASES: [&str; 6] = [
        "設定ファイル",
        "を読み込みます",
        "端末エミュレータ",
        "描画の性能",
        "測定します",
        "グリッド",
    ];
    let mut rng = Xorshift(0x51ED_2701);
    let mut corpus = Vec::with_capacity(CORPUS_BYTES);
    while corpus.len() < CORPUS_BYTES {
        let phrases = 3 + rng.below(9);
        for phrase in 0..phrases {
            if phrase > 0 {
                corpus.push(b' ');
            }
            corpus.extend_from_slice(PHRASES[rng.below(6) as usize].as_bytes());
        }
        corpus.push(b'\n');
    }
    corpus
}

/// The scroll corpus: a four-feed budget of the prose shape, where every
/// line scrolls the grid and scars the scrollback.
fn corpus_scroll() -> Vec<u8> {
    prose_lines(SCROLL_BYTES, 0x6A09_E667)
}

/// The `Dimensions` stand-in: the fork's own tuple impl is
/// `#[cfg(test)]`-gated, so benches carry the same two numbers themselves.
#[derive(Clone, Copy)]
struct BenchSize {
    columns: usize,
    screen_lines: usize,
}

impl Dimensions for BenchSize {
    fn columns(&self) -> usize {
        self.columns
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn total_lines(&self) -> usize {
        self.screen_lines
    }
}

/// A bare `Term`: no PTY, no shell, no GPUI app — the suite measures the
/// carried fork, and a spawned process would measure the machine instead.
fn bench_term() -> Term<VoidListener> {
    let size = BenchSize {
        columns: COLUMNS,
        screen_lines: SCREEN_LINES,
    };
    Term::new(Config::default(), &size, VoidListener)
}

/// One criterion group per bench, named after its target fn, so a
/// `just bench parse_ascii` filter matches the report section directly.
/// The group carries the throughput; the case carries the iter loop.
fn parse_ascii(c: &mut Criterion<BenchMeasurement>) {
    feed_bench(c, "parse_ascii", &corpus_ascii());
}

fn parse_sgr(c: &mut Criterion<BenchMeasurement>) {
    feed_bench(c, "parse_sgr", &corpus_sgr());
}

fn parse_cjk(c: &mut Criterion<BenchMeasurement>) {
    feed_bench(c, "parse_cjk", &corpus_cjk());
}

fn feed_scroll(c: &mut Criterion<BenchMeasurement>) {
    feed_bench(c, "feed_scroll", &corpus_scroll());
}

/// The app's resize shape is `term.lock().resize(size)` with a
/// `Dimensions` impl (`Size` in the engine, `BenchSize` here), so the
/// bench drives the same call over a grid populated to the fork's
/// scrollback cap. One iteration is a round trip out to the wide shape
/// and back, so the grid starts and ends each iteration at the base
/// shape; the elements unit counts the scrollback lines one refill
/// moves.
//
// The const-block form clippy suggests would fail the debug `just
// clippy` build; the assert targets the bench run, which builds release.
#[expect(
    clippy::assertions_on_constants,
    reason = "the profile is compile-constant; the guard fails a debug bench run at runtime"
)]
fn resize_scrollback(c: &mut Criterion<BenchMeasurement>) {
    assert!(
        !cfg!(debug_assertions),
        "benches measure the release profile - run them through just bench"
    );
    let corpus = corpus_scroll();
    let mut term = bench_term();
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    while term.total_lines() < SCROLLBACK_LINES + SCREEN_LINES {
        processor.advance(&mut term, &corpus);
    }

    let wide = BenchSize {
        columns: 120,
        screen_lines: 40,
    };
    let narrow = BenchSize {
        columns: COLUMNS,
        screen_lines: SCREEN_LINES,
    };

    let mut group = c.benchmark_group("resize_scrollback");
    group.throughput(Throughput::Elements(SCROLLBACK_LINES as u64));
    group.bench_function("10klines", |b| {
        b.iter(|| {
            term.resize(wide);
            term.resize(narrow);
            black_box(term.grid().cursor.point);
        });
    });
    // The one-column shrink: the shape the ram-leak guard pins (the
    // immortal rebuild row), its cost distinct from a reflow.
    group.bench_function("shrink", |b| {
        b.iter(|| {
            term.resize(BenchSize {
                columns: COLUMNS - 1,
                screen_lines: SCREEN_LINES,
            });
            term.resize(narrow);
            black_box(term.grid().cursor.point);
        });
    });
    group.finish();
}

/// The one loop every corpus bench runs: a fresh bare `Term` per
/// iteration, the whole corpus through the fork's parser, then the
/// damage taken and reset the way the app's frame takes it. One criterion
/// group per corpus, named after its target fn, so a `just bench
/// parse_ascii` filter matches the report section directly.
//
// The const-block form clippy suggests would fail the debug `just
// clippy` build; the assert targets the bench run, which builds release.
#[expect(
    clippy::assertions_on_constants,
    reason = "the profile is compile-constant; the guard fails a debug bench run at runtime"
)]
fn feed_bench(c: &mut Criterion<BenchMeasurement>, group_name: &str, corpus: &[u8]) {
    assert!(
        !cfg!(debug_assertions),
        "benches measure the release profile - run them through just bench"
    );
    let mut group = c.benchmark_group(group_name.to_string());
    group.throughput(Throughput::Bytes(corpus.len() as u64));
    group.bench_function(format!("{}mib", corpus.len() >> 20), |b| {
        b.iter(|| {
            let mut term = bench_term();
            let mut processor: Processor<StdSyncHandler> = Processor::new();
            processor.advance(&mut term, corpus);
            black_box(term.damage());
            term.reset_damage();
            black_box(term.grid().cursor.point);
        });
    });
    group.finish();
}

// --- the suggest data tier ---

/// The completions file's root: the `[[commands]]` array-of-tables
/// wrapper, the shape `data/completions.toml` ships and the app's own
/// `parse_completions` reads. A bench-local mirror, because the app's
/// wrapper is private and the tier's fields are public for exactly this
/// deserialization.
#[derive(Deserialize)]
struct CompletionsFile {
    commands: Vec<SpecCommand>,
}

/// The extended-tier fixture: twenty commands with subcommands and
/// flags, the merge's heavy side. In-file TOML, the tier's own grammar.
const EXTENDED_TIER_TOML: &str = r#"
[[commands]]
name = "docker"
description = "The container runtime's front end"

[[commands.subcommands]]
name = "run"
description = "Run a command in a new container"

[[commands.subcommands.flags]]
name = "--rm"
description = "Remove the container on exit"

[[commands.subcommands.flags]]
name = "-it"
description = "Interactive with a tty"

[[commands.subcommands]]
name = "build"
description = "Build an image from a Dockerfile"

[[commands.subcommands.flags]]
name = "--tag"
description = "Name and optionally a tag"

[[commands.subcommands]]
name = "compose"
description = "Multi-container orchestration"

[[commands]]
name = "kubectl"
description = "The Kubernetes cluster's front end"

[[commands.subcommands]]
name = "get"
description = "Show one or many resources"

[[commands.subcommands.flags]]
name = "-n"
description = "Namespace for this request"

[[commands.subcommands]]
name = "apply"
description = "Apply a configuration by file or stdin"

[[commands]]
name = "cargo"
description = "The Rust package manager"

[[commands.subcommands]]
name = "build"
description = "Compile the current package"

[[commands.subcommands.flags]]
name = "--release"
description = "Build in release mode"

[[commands]]
name = "git"
description = "The stupid content tracker"

[[commands.subcommands]]
name = "commit"
description = "Record changes to the repository"

[[commands.subcommands.flags]]
name = "--amend"
description = "Replace the tip with a new commit"

[[commands.subcommands.flags]]
name = "-m"
description = "Use the given message"

[[commands.subcommands]]
name = "rebase"
description = "Reapply commits on top of another base"

[[commands]]
name = "ssh"
description = "The OpenSSH remote login client"
aliases = ["slogin"]

[[commands]]
name = "rg"
description = "The line-oriented search tool"
aliases = ["ripgrep"]

[[commands]]
name = "fd"
description = "A simple, fast alternative to find"

[[commands]]
name = "jq"
description = "The JSON processor"

[[commands]]
name = "bat"
description = "A cat clone with syntax highlighting"

[[commands]]
name = "exa"
description = "A modern replacement for ls"

[[commands]]
name = "zoxide"
description = "A smarter cd command"

[[commands]]
name = "hyperfine"
description = "A command-line benchmarking tool"

[[commands]]
name = "just"
description = "A command runner, the make stand-in"

[[commands]]
name = "nushell"
description = "A shell where data flows as tables"

[[commands]]
name = "fish"
description = "The friendly interactive shell"

[[commands]]
name = "zellij"
description = "A terminal workspace with sessions"

[[commands]]
name = "neovim"
description = "The Vim-based editor, forked"

[[commands]]
name = "lazygit"
description = "A terminal UI for git"

[[commands]]
name = "bottom"
description = "A cross-platform graphical process monitor"
aliases = ["btm"]
"#;

/// The user-tier fixture: six commands, the first re-declaring an
/// extended entry whole (the merge's override path), the rest new.
const USER_TIER_TOML: &str = r#"
[[commands]]
name = "docker"
description = "The container runtime, user-described"

[[commands]]
name = "mydeploy"
description = "The project's deploy script"

[[commands]]
name = "mybuild"
description = "The project's build script"

[[commands]]
name = "watch"
description = "Rebuild on change"

[[commands]]
name = "lint"
description = "Lint the tree"

[[commands]]
name = "fmt"
description = "Format the tree"
"#;

/// The typed lines the token sweep walks: prefixes mid-word, flags
/// mid-flag, and one bare prompt, the shapes the token carve answers.
const TYPED_LINES: [&str; 10] = [
    "git chec",
    "git commit --am",
    "docker run -it --rm ubuntu b",
    "cargo build --release --f",
    "ssh workst",
    "kubectl get pods -n kube-system -",
    "apt upgrade -",
    "rg --files | xargs ",
    "ls -",
    "",
];

fn tier_fixture(toml: &str) -> Vec<SpecCommand> {
    toml::from_str::<CompletionsFile>(toml)
        .expect("the bench tier fixtures are the tier's own grammar")
        .commands
}

/// The tier's parse: the user file's read cost, the loader's first hop
/// after the read itself. Bytes throughput over the fixture source.
//
// The const-block form clippy suggests would fail the debug `just
// clippy` build; the assert targets the bench run, which builds release.
#[expect(
    clippy::assertions_on_constants,
    reason = "the profile is compile-constant; the guard fails a debug bench run at runtime"
)]
fn suggest_parse(c: &mut Criterion<BenchMeasurement>) {
    assert!(
        !cfg!(debug_assertions),
        "benches measure the release profile - run them through just bench"
    );
    let mut group = c.benchmark_group("suggest_parse");
    group.throughput(Throughput::Bytes(EXTENDED_TIER_TOML.len() as u64));
    group.bench_function("extended", |b| {
        b.iter(|| {
            black_box(toml::from_str::<CompletionsFile>(EXTENDED_TIER_TOML).expect("fixture"))
        });
    });
    group.finish();
}

/// The three-layer merge over the parsed fixtures: the floor plus the
/// extended tier plus the user file, the loader's per-load cost. The
/// elements unit is the merged table's size, measured once at setup.
//
// The const-block form clippy suggests would fail the debug `just
// clippy` build; the assert targets the bench run, which builds release.
#[expect(
    clippy::assertions_on_constants,
    reason = "the profile is compile-constant; the guard fails a debug bench run at runtime"
)]
fn suggest_merge(c: &mut Criterion<BenchMeasurement>) {
    assert!(
        !cfg!(debug_assertions),
        "benches measure the release profile - run them through just bench"
    );
    let extended = tier_fixture(EXTENDED_TIER_TOML);
    let user = tier_fixture(USER_TIER_TOML);
    let merged_len = merge_tiers(&extended, user.clone()).len();
    let mut group = c.benchmark_group("suggest_merge");
    group.throughput(Throughput::Elements(merged_len as u64));
    group.bench_function("tiers", |b| {
        b.iter(|| {
            // merge_tiers consumes its user side, so each iteration
            // clones it; the fixture's clone is the smallest honest cost
            // that keeps the parse out of the merge's attribution.
            black_box(merge_tiers(&extended, user.clone()));
        });
    });
    group.finish();
}

/// The token carve over realistic typed lines, the per-keystroke cost
/// the eligibility chain pays. The elements unit is the line count.
//
// The const-block form clippy suggests would fail the debug `just
// clippy` build; the assert targets the bench run, which builds release.
#[expect(
    clippy::assertions_on_constants,
    reason = "the profile is compile-constant; the guard fails a debug bench run at runtime"
)]
fn suggest_trailing_token(c: &mut Criterion<BenchMeasurement>) {
    assert!(
        !cfg!(debug_assertions),
        "benches measure the release profile - run them through just bench"
    );
    let mut group = c.benchmark_group("suggest_trailing_token");
    group.throughput(Throughput::Elements(TYPED_LINES.len() as u64));
    group.bench_function("lines", |b| {
        b.iter(|| {
            for line in TYPED_LINES {
                black_box(trailing_token(line).len());
            }
        });
    });
    group.finish();
}
