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

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

bench_group!(
    engine_benches,
    parse_ascii,
    parse_sgr,
    parse_cjk,
    feed_scroll,
    resize_scrollback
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
