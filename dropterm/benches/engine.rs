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

bench_group!(engine_benches, parse_ascii);
bench_main!(engine_benches);

/// The grid the benches build: a real pane shape whose setup cost stays
/// noise against a ~1 MiB feed.
const COLUMNS: usize = 80;
const SCREEN_LINES: usize = 24;

/// Per-iteration corpus size (the spec's ruled ~1 MiB sample), so the
/// whole suite measures in seconds.
const CORPUS_BYTES: usize = 1 << 20;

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
    const WORDS: [&[u8]; 8] = [
        b"the",
        b"engine",
        b"parses",
        b"escape",
        b"sequences",
        b"into",
        b"grid",
        b"cells",
    ];
    let mut rng = Xorshift(0x1D87_2B79);
    let mut corpus = Vec::with_capacity(CORPUS_BYTES);
    while corpus.len() < CORPUS_BYTES {
        let words = 3 + rng.below(9);
        for word in 0..words {
            if word > 0 {
                corpus.push(b' ');
            }
            corpus.extend_from_slice(WORDS[rng.below(8) as usize]);
        }
        corpus.push(b'\n');
    }
    corpus
}

/// The `Dimensions` stand-in: the fork's own tuple impl is
/// `#[cfg(test)]`-gated, so benches carry the same two numbers themselves.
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
// The const-block form clippy suggests would fail the debug `just
// clippy` build; the assert targets the bench run, which builds release.
#[expect(
    clippy::assertions_on_constants,
    reason = "the profile is compile-constant; the guard fails a debug bench run at runtime"
)]
fn parse_ascii(c: &mut Criterion<BenchMeasurement>) {
    assert!(
        !cfg!(debug_assertions),
        "benches measure the release profile - run them through just bench"
    );
    let corpus = corpus_ascii();
    let mut group = c.benchmark_group("parse_ascii");
    group.throughput(Throughput::Bytes(corpus.len() as u64));
    group.bench_function("1mib", |b| {
        b.iter(|| {
            let mut term = bench_term();
            let mut processor: Processor<StdSyncHandler> = Processor::new();
            processor.advance(&mut term, &corpus);
            black_box(term.grid().cursor.point);
        });
    });
    group.finish();
}
