use super::*;
// --- the command timer (command-lifecycle spec) ---
//
// The live pins ride the foreground_check harness: a real /bin/sh
// whose foreground edges update() itself observes at its diff site.
// The engine owns the timing beside the diff that feeds it (the
// status-glance lesson), a fresh Terminal carries a fresh timer (the
// respawn reset by construction), and the timestamps always run —
// the autosuggest toggle gates nothing here.

/// The live pins' frozen-duration floor. The witness is a 50 ms poll
/// over a real `/bin/sh`: the start edge lands after the fork and the
/// finish after the exit, so the measured window is the sleep's own
/// 0.3 s plus the finish's observation latency minus the start's. The
/// 50 ms cadence can shave ~50 ms per edge, and the full suite's own
/// parallelism can slip the witnessed start well past that (2026-11-08:
/// two reds at default parallelism, green in isolation and at
/// `--test-threads=2` — the suite's own concurrency is the load).
/// 100 ms floors the run's signal (never 0, never garbage) while
/// tolerating that slip; 5 s caps it, and the wall time since Enter
/// bounds it above. A higher floor re-flakes the same way: the second
/// live pin's 200 ms went red under that same load (2026-11-27).
const LIVE_DURATION_FLOOR: Duration = Duration::from_millis(100);

/// Assert a live-frozen duration lands in the harness's bounded window
/// (see [`LIVE_DURATION_FLOOR`]): the floor, the 5 s cap, and the wall
/// clock since Enter as the upper truth.
fn assert_bounded_live_duration(duration: Duration, since_enter: Instant, pin: &str) {
    assert!(
        duration >= LIVE_DURATION_FLOOR,
        "{pin}: the frozen duration {duration:?} slipped under the {LIVE_DURATION_FLOOR:?} floor"
    );
    assert!(
        duration < Duration::from_secs(5),
        "{pin}: the frozen duration {duration:?} ran past the 5 s cap"
    );
    assert!(
        duration <= since_enter.elapsed() + Duration::from_secs(1),
        "{pin}: the frozen duration {duration:?} outran the wall clock since Enter"
    );
}
#[test]
fn command_timer_freezes_a_bounded_duration_and_drains_the_latch_once() {
    let mut terminal = autosuggest_terminal();
    // The fresh-terminal shape (the respawn note): nothing running
    // the timer witnessed, nothing frozen, nothing latched.
    let (running, elapsed) = terminal.command_live();
    assert!(!running);
    assert_eq!(elapsed, None);
    assert_eq!(terminal.command_frozen(), None);
    assert_eq!(terminal.take_command_finished(), None);

    // Witness idle first — the honesty input the start edge diffs
    // against.
    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0,
        "the idle shell holds the foreground",
    );

    let started = Instant::now();
    terminal.input_no_scroll(&b"sleep 0.3\r"[..]);
    poll_update_until(
        &mut terminal,
        |t| t.command_live().1.is_some(),
        "the witnessed start runs a live elapsed",
    );
    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0 && t.command_frozen().is_some(),
        "the finish freezes the duration",
    );

    // Bounded window: the floor and cap live in
    // [`LIVE_DURATION_FLOOR`]/[`assert_bounded_live_duration`].
    let duration = terminal.command_frozen().expect("the frozen duration");
    assert_bounded_live_duration(duration, started, "the first live pin");

    // The latch drains exactly once; the frozen display keeps
    // serving until the next start.
    assert_eq!(terminal.take_command_finished(), Some(duration));
    assert_eq!(terminal.take_command_finished(), None);
    assert_eq!(terminal.command_frozen(), Some(duration));
}

#[test]
fn command_timer_re_freezes_a_second_command_fresh() {
    let mut terminal = autosuggest_terminal();
    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0,
        "the idle shell holds the foreground",
    );

    terminal.input_no_scroll(&b"sleep 0.3\r"[..]);
    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0 && t.command_frozen().is_some(),
        "the first finish freezes",
    );
    let first = terminal
        .command_frozen()
        .expect("the first frozen duration");
    assert_eq!(terminal.take_command_finished(), Some(first));

    // The next witnessed start clears the freeze and re-arms — the
    // window between proves the second freeze is the second
    // command's own, never the first's survivor.
    // sleep 1.0 (the other timer tests run 0.3): the floor below
    // wants the suite's witness-latency slip to stay noise. 0.3 left
    // this test a ~50% full-suite flake on a loaded machine
    // (2026-11-28: three reds at default parallelism, green in
    // isolation every time; the sibling test's 2026-11-08 ruling
    // records the same phenomenon against half this budget).
    terminal.input_no_scroll(&b"sleep 1.0\r"[..]);
    poll_update_until(
        &mut terminal,
        |t| t.command_frozen().is_none() && t.command_live().1.is_some(),
        "the next start clears the freeze and re-arms",
    );
    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0 && t.command_frozen().is_some(),
        "the second finish freezes",
    );
    let second = terminal
        .command_frozen()
        .expect("the second frozen duration");
    assert!(second >= std::time::Duration::from_millis(500));
    assert!(second < std::time::Duration::from_secs(5));
    assert_eq!(terminal.take_command_finished(), Some(second));
    assert_eq!(terminal.take_command_finished(), None);
}

#[test]
fn command_timer_steps_with_autosuggestions_disabled() {
    // Toggle independence: the timer rides the engine's own
    // foreground diff, never suggest's — a disabled kill switch
    // changes nothing about the edges or the freeze.
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;
    let (tx, _rx) = mpsc::unbounded_channel();
    let mut terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            env: HashMap::from([("PS1".to_string(), "$ ".to_string())]),
            ..Options::default()
        },
        &TerminalOptions {
            autosuggestions_enabled: false,
            ..isolated_options()
        },
        &Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal");

    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0,
        "the idle shell holds the foreground",
    );
    terminal.input_no_scroll(&b"sleep 0.3\r"[..]);
    poll_update_until(
        &mut terminal,
        |t| !t.command_live().0 && t.command_frozen().is_some(),
        "the finish freezes with suggestions off",
    );
    let duration = terminal.command_frozen().expect("the frozen duration");
    assert_eq!(terminal.take_command_finished(), Some(duration));
}

#[test]
fn the_path_spawn_gate_reads_spawn_resolved_truth_from_the_options() {
    // Options → terminal → the observation's `paths_eligible` gate
    // (path-suggest spec): an allowlisted shell opens it, a
    // spawned-as-ssh program keeps it shut — whatever shell the pty
    // wraps the command in. The pty here runs /bin/sh for both; only
    // the spawn truth differs.
    use alacritty_terminal::tty::Shell as PtyShell;

    let gate = |spawned_program: &str| {
        let (tx, _rx) = mpsc::unbounded_channel();
        let terminal = Terminal::new(
            Box::new(PlainHost::default()),
            TabId(0),
            tx,
            Config::default(),
            &Options {
                shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
                drain_on_exit: true,
                ..Options::default()
            },
            &TerminalOptions {
                spawned_program: spawned_program.to_owned(),
                ..isolated_options()
            },
            &Colors::default(),
        )
        .expect("spawn a /bin/sh test terminal");
        terminal.paths_eligible()
    };
    assert!(gate("/bin/bash"), "a spawned bash tab may suggest paths");
    assert!(!gate("ssh"), "a spawned-as-ssh tab never does");
}
