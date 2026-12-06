use super::*;
// --- the spawn-grid settle (status-glance criterion 1) ---
//
// The band's grid segment reports only a resize away from the
// grid the tab started at, and a fresh terminal's first resizes
// are not that: the construction default, an opening surface's
// measuring stretch, and the granted-size stream all land before
// the resting grid exists. The settle state machine below
// records the resting grid and freezes it — engine-owned, per
// the 2026-10-11 ruling.

#[test]
fn a_fresh_terminal_carries_the_default_grid_as_its_spawn_grid() {
    let terminal = spawn_grid_terminal();
    assert_eq!(terminal.grid(), (80, 24));
    assert_eq!(terminal.spawn_grid(), (80, 24));
}

#[test]
fn arming_makes_the_next_resize_record_the_resting_grid_and_freeze() {
    // The shown-surface spawn: one settling resize to the
    // resting grid, then the record is frozen — later resizes
    // are the deviations the band reports, and resizing back
    // to the resting grid reads as returned (live == record).
    let mut terminal = spawn_grid_terminal();
    terminal.arm_spawn_grid_next_resize();
    resize_cols(&mut terminal, 40);
    assert_eq!(terminal.spawn_grid().0, 40);
    resize_cols(&mut terminal, 60);
    assert_eq!(
        terminal.spawn_grid().0,
        40,
        "a settled record never follows a later resize"
    );
    resize_cols(&mut terminal, 40);
    assert_eq!(terminal.spawn_grid().0, 40);
    assert_eq!(
        terminal.grid().0,
        40,
        "returning to rest reads as un-resized"
    );
}

#[test]
fn opening_churn_rebaselines_until_the_adoption_arms() {
    // The startup spawn: the measuring stretch and the granted
    // stream both land before any adoption — each re-baselines
    // (churn, not deviation) — and only the resize after the
    // adoption's arm freezes the record.
    let mut terminal = spawn_grid_terminal();
    resize_cols(&mut terminal, 120);
    assert_eq!(terminal.spawn_grid().0, 120, "the stretch re-baselines");
    resize_cols(&mut terminal, 90);
    assert_eq!(terminal.spawn_grid().0, 90, "the grant re-baselines");
    terminal.arm_spawn_grid_next_resize();
    resize_cols(&mut terminal, 45);
    assert_eq!(terminal.spawn_grid().0, 45);
    resize_cols(&mut terminal, 70);
    assert_eq!(
        terminal.spawn_grid().0,
        45,
        "the record froze at the resting grid"
    );
}

#[test]
fn arming_a_settled_spawn_grid_is_a_no_op() {
    // Every re-show runs an adoption; one must never resurrect
    // or re-snapshot a record that already settled — a geometry
    // change made while hidden stays a visible deviation.
    let mut terminal = spawn_grid_terminal();
    terminal.arm_spawn_grid_next_resize();
    resize_cols(&mut terminal, 40);
    terminal.arm_spawn_grid_next_resize();
    resize_cols(&mut terminal, 55);
    assert_eq!(
        terminal.spawn_grid().0,
        40,
        "the second arm changes nothing"
    );
}

#[test]
fn settling_after_the_grant_applied_records_the_grid_already_held() {
    // The fresh-start hardware shape (2026-10-24 trace): the
    // granted size applies first (the draw resized), and the pin
    // funnel's adoption lands after — but `resize` no-ops on
    // unchanged sizes, so an arm at that point waits for a changed
    // resize that never comes: the settle (and its fresh-prompt
    // latch) never closed, the anchor never adopted, and the tab
    // never suggested. `settle_spawn_grid_now` closes at the grid
    // already held; a settled record still never re-snapshots.
    let mut terminal = spawn_grid_terminal();
    resize_cols(&mut terminal, 45); // the grant applied first
    // The close itself: `true` is the close — the caller may owe the
    // fresh-prompt adoption one update. The value is the paint's
    // `needs_update` contract (the funnel's return drives it).
    assert!(
        terminal.settle_spawn_grid_now(),
        "the first close on a waiting record must report the close"
    ); // the funnel's close, after
    assert_eq!(terminal.spawn_grid().0, 45);
    resize_cols(&mut terminal, 70);
    assert_eq!(
        terminal.spawn_grid().0,
        45,
        "settled: later resizes deviate"
    );
    // Every re-show adoption: `false` — an already-settled record,
    // nothing owed.
    assert!(
        !terminal.settle_spawn_grid_now(),
        "a settled record must report no close"
    ); // every re-show adoption: no-op
    resize_cols(&mut terminal, 80);
    assert_eq!(
        terminal.spawn_grid().0,
        45,
        "a settled record never re-snapshots"
    );
}

#[test]
fn cell_metric_changes_after_settle_deviates_without_rebaselining() {
    // A zoom press funnels through `set_config`: it recomputes
    // metrics from the live `zoom_adj` and re-fires the cell
    // resize. `update_cell_size` alone measures with the
    // buffer's *current* metrics — the ported zoom arm once
    // called only it, so the band's percent moved while the
    // font stood (the scale-only bug). A settled record must
    // read neither a zoom nor an options change as a
    // re-baseline: the grid segment narrates the deviation, and
    // the metrics' return restores the rest.
    let mut terminal = spawn_grid_terminal();
    terminal.arm_spawn_grid_next_resize();
    resize_cols(&mut terminal, 40);
    let resting = terminal.spawn_grid();

    // The app's zoom sequence: adjust, then reapply *unchanged*
    // options — `set_config` reads the live `zoom_adj`, so the
    // zoom lands with no options edit at all.
    terminal.set_zoom_adj(2);
    terminal.set_config(&isolated_options(), &Colors::default());
    assert_eq!(terminal.spawn_grid(), resting);
    assert_ne!(terminal.grid().0, 40, "zoomed cells deviate from rest");

    let enlarged = TerminalOptions {
        font_size: 24,
        ..isolated_options()
    };
    terminal.set_config(&enlarged, &Colors::default());
    assert_eq!(terminal.spawn_grid(), resting);
    assert_ne!(terminal.grid().0, 40, "bigger cells deviate from rest");

    terminal.set_zoom_adj(0);
    terminal.set_config(&isolated_options(), &Colors::default());
    assert_eq!(
        terminal.grid().0,
        40,
        "the metrics' return restores the rest"
    );
}

#[test]
fn process_name_reads_none_without_inputs() {
    // The fail-open shape, mirrored from the bool check: missing
    // inputs read as "nothing to name" — never a fake process.
    assert_eq!(foreground_process_name(None, Some(1234)), None);
    let master = fs::File::open("/dev/null").expect("open a non-pty fd");
    assert_eq!(foreground_process_name(Some(&master), None), None);
}

#[test]
fn process_name_tracks_a_live_pty_from_idle_to_child_and_back() {
    // The name variant of the bool check's live-pty pin: an idle
    // shell has nothing to name, a foreground child is named by
    // its own comm (the kernel's name for `sleep` is "sleep"),
    // and SIGINT hands the foreground back.
    use alacritty_terminal::tty::Shell as PtyShell;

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
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/sh test terminal");

    assert_eq!(terminal.foreground_process_name(), None);

    terminal.input_no_scroll(&b"sleep 30\r"[..]);
    poll_until_process_name(&terminal, Some("sleep"), "the child's comm names it");

    terminal.input_no_scroll(&b"\x03"[..]);
    poll_until_process_name(
        &terminal,
        None,
        "SIGINT returns the foreground to the shell",
    );

    terminal.input_no_scroll(&b"exit\r"[..]);
    poll_until_process_name(&terminal, None, "shell exit reads as no process");
}
