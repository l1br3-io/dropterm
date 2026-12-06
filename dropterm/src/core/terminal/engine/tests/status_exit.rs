use super::*;
// --- the exit verdict (status-exit) ---
//
// The shell's own 133;D report rides the frozen pair's lifecycle:
// verbatim except success, set regardless of a witnessed start, and
// cleared by the next witnessed start beside the frozen duration —
// one rule for both facts.

#[test]
fn a_non_zero_verdict_holds_through_reads() {
    let mut timer = CommandTimer::default();
    timer.note_exit(1);
    assert_eq!(timer.last_exit(), Some(1));
    assert_eq!(
        timer.last_exit(),
        Some(1),
        "a held verdict is not drained by reads"
    );
}

#[test]
fn success_normalizes_to_the_unmarked_default() {
    let mut timer = CommandTimer::default();
    timer.note_exit(0);
    assert_eq!(timer.last_exit(), None);
}

#[test]
fn the_next_witnessed_start_clears_a_held_verdict() {
    let t0 = Instant::now();
    let mut timer = CommandTimer::default();
    timer.step(false, t0);
    timer.step(true, t0);
    timer.step(false, t0 + Duration::from_secs(3));
    timer.note_exit(1);
    assert_eq!(timer.last_exit(), Some(1));
    timer.step(true, t0 + Duration::from_secs(10));
    assert_eq!(
        timer.last_exit(),
        None,
        "the next start clears the verdict with the freeze"
    );
}

#[test]
fn an_unwitnessed_mid_run_timer_still_holds_a_verdict() {
    // OQ-3 default: the verdict needs no start, only the finish's own
    // report — a timer born mid-run freezes no duration yet holds the
    // verdict the shell reported after it.
    let t0 = Instant::now();
    let mut timer = CommandTimer::default();
    timer.step(true, t0);
    timer.step(false, t0 + Duration::from_secs(5));
    timer.note_exit(2);
    assert_eq!(timer.last_duration(), None);
    assert_eq!(timer.last_exit(), Some(2));
}

#[test]
fn removals_feed_the_frontend_handle_cache() {
    // Eviction, explicit removal, and clear all land their ids in
    // take_removed — the feed the frontend's handle cache drains so
    // dead handles die with their pixels (the shared-core split's
    // replacement for the in-store handle cache).
    let mut store = super::ImageStore::default();
    let one = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
    let two = image::RgbaImage::from_pixel(2, 2, image::Rgba([4, 5, 6, 255]));
    store.insert_with_budget(1, one, 16);
    store.insert_with_budget(2, two, 16); // evicts 1 under the 16-byte budget
    store.remove(2);
    store.clear();
    let removed = store.take_removed();
    assert!(removed.contains(&1), "the evicted id feeds the cache");
    assert!(removed.contains(&2), "the removed id feeds the cache");
    assert!(store.take_removed().is_empty(), "the feed is drained once");
}

#[test]
fn the_scrollback_worst_case_math_is_pinned_to_the_cells_size() {
    // ra-2's documented number (configuration.md's scrollback_lines
    // row): one Cell per column per line — history, visible rows,
    // and the storage's ≤1 000-row reallocation headroom. The Cell
    // size pinned here is that row's basis: if the fork's Cell grows,
    // the docs math moves with this test.
    use alacritty_terminal::term::cell::Cell;

    assert_eq!(std::mem::size_of::<Cell>(), 24);
    let history = crate::core::config::DropTermConfig::default().scrollback_lines;
    assert_eq!(history, 10_000);
    let lines = history + 40 /* visible rows */ + 1_000 /* storage headroom */;
    let bytes = lines as usize * 200 /* columns */ * std::mem::size_of::<Cell>();
    assert_eq!(bytes, 52_992_000); // ~53 MB (50.5 MiB) per saturated tab
}

#[test]
fn an_over_cap_inflate_refuses_whole() {
    // ra-3: the one unpinned branch of the kitty decode's ceilings —
    // a stream that inflates past IMAGE_PAYLOAD_CAP answers None
    // (detected one byte past, never silently truncated), while an
    // under-cap stream inflates whole.
    let small = zlib_bytes(&[0u8; 64]);
    assert_eq!(
        super::inflate_capped(&small).map(|bytes| bytes.len()),
        Some(64)
    );

    let over = zlib_bytes(&vec![0u8; super::IMAGE_PAYLOAD_CAP + 1]);
    assert_eq!(super::inflate_capped(&over), None);
}

/// `/proc/self/status`'s `VmRSS` in KiB — the same field the
/// telemetry spec samples, read straight from the procfs text (no
/// dependency for one number). Linux-only with the churn probe it
/// serves (mb-2's gate).
#[cfg(target_os = "linux")]
fn vm_rss_kib() -> u64 {
    let status =
        std::fs::read_to_string("/proc/self/status").expect("/proc/self/status is readable");
    let line = status
        .lines()
        .find(|l| l.starts_with("VmRSS:"))
        .expect("VmRSS is present in /proc/self/status");
    line.split_whitespace()
        .nth(1)
        .and_then(|kib| kib.parse().ok())
        .expect("VmRSS's value parses as a KiB count")
}

/// The 2026-11-17 incident's capped reproduction (ram-leak rl-1): the
/// kernel OOM-killed this repo's own lib-test binary at 47.1 GB
/// anon-rss over ~12 s of the app's exact show churn under the
/// owner's real login rc. This is that probe formalized: spawn
/// `/bin/bash -i` with the full inherited environment — the real rc,
/// hence `#[ignore]`: the prompt and its readline redraws are
/// machine-dependent, and the growth path must only ever run under a
/// memory cap. Churn is deadline-bounded, and `VmRSS` is sampled per
/// cycle so the curve survives even a cap kill.
///
/// Run recipe (every time — never uncapped): `just mem-churn` —
/// the justfile recipe holding the pinned systemd-run scope
/// (`MemoryMax=2G`, `MemoryHigh=1536M`, `MemorySwapMax=0`), the
/// one home of the caps.
// Linux-only (macos-build mb-2): the probe reads /proc VmRSS and
// yama's prctl — neither exists on the mac target, and the recipe's
// systemd-run scope is Linux's own.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the real login rc and a hard memory cap; run via `just mem-churn` (the pinned scope)"]
fn real_rc_toggle_churn_rss_curve() {
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;

    // Attribution aid (ram-leak rl-2): yama's ptrace_scope is 1, so
    // no external unwinder may attach to this process mid-wedge.
    // This run's whole point is to be inspected while a churn resize
    // stalls at the cgroup watermark, so open tracing to any tracer
    // (eu-stack) for the life of the process. Test-only, and only
    // ever executed under the capped recipe.
    // SAFETY: PR_SET_PTRACER with PR_SET_PTRACER_ANY widens the
    // ptrace policy for this process only; no memory is touched.
    unsafe {
        libc::prctl(libc::PR_SET_PTRACER, libc::PR_SET_PTRACER_ANY);
    }

    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut env: HashMap<String, String> = std::env::vars().collect();
    env.entry("TERM".to_string())
        .or_insert_with(|| "xterm-256color".to_string());
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/bash".to_owned(), vec!["-i".to_owned()])),
            drain_on_exit: true,
            env,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn an interactive bash with the login rc");

    // The churn only means anything once readline owns the grid: the
    // reflow's row expansion multiplies the rc's prompt reprints, and
    // before the first prompt there is nothing to reprint. The marker
    // is the login prompt's user@host '@'.
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while !visible_text(&terminal).contains('@') {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the rc's first prompt; grid so far: {:?}",
            visible_text(&terminal)
        );
        while rx.try_recv().is_ok() {}
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // The incident's exact churn: the degenerate 1-col first paint,
    // then the full-width drawer (304 cols × 25 rows — the live grid
    // the resource-audit measured) two frames later.
    let size = terminal.size();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell px are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let tiny_w = size.cell_width.ceil() as u32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell px products with small row/col counts are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let (tiny_h, full_w, full_h) = (
        (25.0 * size.cell_height).ceil() as u32,
        (304.0 * size.cell_width).ceil() as u32,
        (25.0 * size.cell_height).ceil() as u32,
    );

    // Deadline-bounded, not count-bounded: pre-fix the growth is
    // GB/s-scale (three cycles reached 47 GB), so a long count only
    // pads the run — the cap or the deadline ends it.
    let markers = visible_text(&terminal).matches('@').count();
    // eprintln, not println: stdout to a pipe is block-buffered, so a
    // wedged run's per-cycle lines die unflushed — stderr survives.
    eprintln!(
        "curve start: VmRSS {} KiB, {markers} prompt markers",
        vm_rss_kib()
    );
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    let mut cycle = 0;
    while Instant::now() < deadline {
        terminal.resize(tiny_w, tiny_h);
        std::thread::sleep(std::time::Duration::from_millis(60));
        terminal.resize(full_w, full_h);
        std::thread::sleep(std::time::Duration::from_millis(400));
        while rx.try_recv().is_ok() {}
        let markers = visible_text(&terminal).matches('@').count();
        eprintln!(
            "cycle {cycle}: VmRSS {} KiB, {markers} prompt markers",
            vm_rss_kib()
        );
        cycle += 1;
    }
    assert!(
        cycle > 0,
        "the deadline must admit at least one churn cycle"
    );
}

/// The immortal-row pin (ram-leak rl-3): the incident's mechanism —
/// a wide-flagged cell leading a row with cells behind it — drove
/// the fork's `shrink_columns` into an infinite rebuild loop at one
/// column (one row allocation per iteration; 47.1 GB in ~12 s
/// uncapped). The carried fork fix guards the wide-char carry at one
/// column. This pin drives the engine exactly as the app does — a
/// plain `/bin/bash --norc` with a deterministic prompt (no login
/// rc, so `just check` runs it), a wide glyph plus trailing content
/// fed through the pty, then the app's degenerate 1-col↔full show
/// churn — and demands the churn complete with the grid inside a
/// stated row bound. Pre-fix this shape wedges forever (the capped
/// evidence in the chunk); the fix and this pin land together.
#[test]
fn a_one_col_churn_over_wide_glyphs_stays_bounded() {
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;

    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut env = HashMap::new();
    env.insert("PS1".to_string(), "P$ ".to_string());
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new(
                "/bin/bash".to_owned(),
                vec!["--norc".to_owned(), "-i".to_owned()],
            )),
            drain_on_exit: true,
            env,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn an interactive bash");

    // The prompt first, then the trigger content: 🤘 (U+1F918, East-
    // Asian wide) with cells behind it on the same row — readline's
    // echo and printf's output both put that shape on the grid.
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while !visible_text(&terminal).contains("P$") {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for bash's first prompt; grid so far: {:?}",
            visible_text(&terminal)
        );
        while rx.try_recv().is_ok() {}
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    terminal.input_no_scroll(&b"printf '\xF0\x9F\xA4\x98xxx yyy\n'\r"[..]);
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while !visible_text(&terminal).contains("yyy") {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the wide-glyph content; grid so far: {:?}",
            visible_text(&terminal)
        );
        while rx.try_recv().is_ok() {}
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // The app's degenerate churn against it: 1-col first paint ↔ the
    // terminal's own full size, three cycles.
    let size = terminal.size();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell px are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let tiny_w = size.cell_width.ceil() as u32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell px are positive and far below u32::MAX; ceil keeps a partial cell whole"
    )]
    let tiny_h = (25.0 * size.cell_height).ceil() as u32;
    for _ in 0..3 {
        terminal.resize(tiny_w, tiny_h);
        std::thread::sleep(std::time::Duration::from_millis(60));
        terminal.resize(size.width, size.height);
        std::thread::sleep(std::time::Duration::from_millis(400));
        while rx.try_recv().is_ok() {}
    }

    // The bound, stated as grid rows — hermetic where process RSS is
    // not (the suite runs tests in parallel, and their allocations
    // ride the same VmRSS). The churn's own content is a few dozen
    // rows; 1024 total (history + screen) is the generous ceiling.
    // The pre-fix bomb never completes this test at all — it wedges
    // in the first resize — and a bloated-but-bounded reflow
    // regression shows here. (The capped isolated RSS numbers live in
    // the chunk: +488 KiB for this pin, flat for the real-rc repro.)
    let term = terminal.term.lock();
    let total_rows = term.grid().history_size() + term.grid().screen_lines();
    drop(term);
    assert!(
        total_rows <= 1024,
        "the wide-glyph churn left {total_rows} grid rows — above the 1024 bound"
    );
}
