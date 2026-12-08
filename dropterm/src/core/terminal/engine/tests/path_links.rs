use std::io::Write as _;

use super::link_hover::feed_term;
use super::*;

use super::links::{PathAnswer, PathCheck};
use crate::core::links::path_candidates;

// --- the candidate pass and the seam (path-links Task 2) ---

/// The fake worker the spec's testing strategy asks for: the halves of
/// the engine's channel seam a test owns after `install_path_channels`,
/// the inlet the scan queues into and the outlet the test answers
/// through.
struct FakeWorker {
    checks: mpsc::Receiver<PathCheck>,
    answers: mpsc::UnboundedSender<PathAnswer>,
}

impl FakeWorker {
    /// Every check standing in the inlet, in the order the scan queued
    /// them.
    fn queued(&mut self) -> Vec<PathBuf> {
        drain(&mut self.checks)
    }
}

/// Every check standing in `inlet`, in the order the scan queued them.
fn drain(inlet: &mut mpsc::Receiver<PathCheck>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    while let Ok(check) = inlet.try_recv() {
        paths.push(check.path);
    }
    paths
}

/// A terminal whose own machine is `hostname`, with the test's channel
/// halves installed before the first scan: a `Some` name makes a
/// report naming it local, and `None` takes a named host at its word.
fn paths_terminal(hostname: Option<&str>) -> (Terminal, FakeWorker) {
    let (mut terminal, _events) = silent_rich_terminal_over_stat(
        |options| options.hostname = hostname.map(str::to_owned),
        Some(Arc::new(Path::exists)),
    );
    let (checks_tx, checks_rx) = mpsc::channel(64);
    let (answers_tx, answers_rx) = mpsc::unbounded_channel();
    terminal
        .path_links
        .install_path_channels(checks_tx, answers_rx);
    (
        terminal,
        FakeWorker {
            checks: checks_rx,
            answers: answers_tx,
        },
    )
}

/// Show `bytes` from the screen's top-left corner, the screen cleared
/// first: every row's text then stands where the fixture puts it,
/// whatever the shell printed before.
pub(super) fn show(terminal: &mut Terminal, bytes: &[u8]) {
    let mut screen = Vec::with_capacity(8 + bytes.len());
    screen.extend_from_slice(b"\x1b[H\x1b[2J");
    screen.extend_from_slice(bytes);
    feed_term(terminal, &screen);
}

/// The scan's kept candidates as (path as written, cells) pairs, in
/// the scan's order.
fn kept(terminal: &Terminal) -> Vec<(String, Match)> {
    terminal
        .path_links
        .spots
        .iter()
        .map(|spot| (spot.candidate.path.clone(), spot.range.clone()))
        .collect()
}

/// The scan's kept candidates as (cells, resolved path) pairs, in the
/// scan's order.
pub(super) fn resolved(terminal: &Terminal) -> Vec<(Match, PathBuf)> {
    terminal
        .path_links
        .spots
        .iter()
        .map(|spot| (spot.range.clone(), spot.resolved.clone()))
        .collect()
}

/// Every cell on screen carrying a hyperlink, in reading order.
fn tagged_points(terminal: &Terminal) -> Vec<Point> {
    let term = terminal.term.lock();
    let grid = term.grid();
    (0..grid.screen_lines())
        .flat_map(|line| (0..grid.columns()).map(move |column| (line, column)))
        .filter(|&(line, column)| {
            grid[Point::new(
                Line(i32::try_from(line).expect("screen line counts are far below i32::MAX")),
                Column(column),
            )]
            .hyperlink()
            .is_some()
        })
        .map(|(line, column)| {
            Point::new(
                Line(i32::try_from(line).expect("screen line counts are far below i32::MAX")),
                Column(column),
            )
        })
        .collect()
}

#[test]
fn a_candidate_inside_a_spotted_url_is_skipped() {
    // A URL the built-in scan spots and the grammar alone takes for a
    // path: an upper-case scheme, which the scan matches without
    // regard to case and the grammar's scheme words do not. The scan
    // yields it to the spotted match, and keeps the path beside it.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    show(&mut terminal, b"see FILE:/etc/hosts and /etc/hosts here");
    let spotted: Vec<String> = {
        let term = terminal.term.lock();
        terminal
            .regex_matches
            .iter()
            .map(|entry| grid_range_text(&term, &entry.range))
            .collect()
    };
    assert!(
        spotted.iter().any(|text| text == "FILE:/etc/hosts"),
        "the stage's own fact: the scan spots the url, {spotted:?}"
    );
    assert!(
        path_candidates("FILE:/etc/hosts")
            .iter()
            .any(|candidate| candidate.path == "FILE:/etc/hosts"),
        "the stage's own fact: the grammar alone reads the url as a candidate"
    );
    let top = Line(0);
    assert_eq!(
        kept(&terminal),
        [(
            "/etc/hosts".to_owned(),
            Point::new(top, Column(24))..=Point::new(top, Column(33)),
        )]
    );
    assert_eq!(worker.queued(), [PathBuf::from("/etc/hosts")]);
}

#[test]
fn a_candidate_inside_a_tagged_link_is_skipped() {
    // One row, the same path three times: the first wholly tagged, the
    // second tagged over its second half, the third plain. Only the
    // third is a candidate.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    show(
        &mut terminal,
        b"\x1b]8;;https://example.org\x1b\\/etc/hosts\x1b]8;;\x1b\\ /et\x1b]8;;https://example.org\x1b\\c/hosts\x1b]8;;\x1b\\ /etc/hosts",
    );
    let tagged = tagged_points(&terminal);
    let tagged_columns: Vec<usize> = tagged.iter().map(|point| point.column.0).collect();
    assert_eq!(
        tagged_columns,
        (0..10).chain(14..21).collect::<Vec<_>>(),
        "the stage's own fact: the first path is tagged whole, the second from its c"
    );
    assert!(
        kept(&terminal)
            .iter()
            .all(|(_, range)| tagged.iter().all(|point| !range.contains(point))),
        "no kept candidate covers a tagged cell"
    );
    let top = Line(0);
    assert_eq!(
        kept(&terminal),
        [(
            "/etc/hosts".to_owned(),
            Point::new(top, Column(22))..=Point::new(top, Column(31)),
        )]
    );
    assert_eq!(worker.queued(), [PathBuf::from("/etc/hosts")]);
}

#[test]
fn a_path_broken_by_a_soft_wrap_stays_two_candidates() {
    // A path longer than the row: the grid folds it, and the scan
    // reads each row alone, so it stays two candidates on two rows and
    // is never stitched back into one token.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    terminal.note_current_directory("file://mybox/home/me/proj");
    resize_cols(&mut terminal, 20);
    show(&mut terminal, b"/tmp/aa/bb/cc/dd/ee/ff/gg/hh/ii/jj");
    let top = Line(0);
    let below = Line(1);
    let folded = {
        let term = terminal.term.lock();
        term.grid()[Point::new(top, Column(19))]
            .flags
            .contains(Flags::WRAPLINE)
    };
    assert!(
        folded,
        "the stage's own fact: the grid folded the path at the row's last cell"
    );
    let found = kept(&terminal);
    assert_eq!(
        found,
        [
            (
                "/tmp/aa/bb/cc/dd/ee/".to_owned(),
                Point::new(top, Column(0))..=Point::new(top, Column(19)),
            ),
            (
                "ff/gg/hh/ii/jj".to_owned(),
                Point::new(below, Column(0))..=Point::new(below, Column(13)),
            ),
        ]
    );
    assert_eq!(
        worker.queued(),
        [
            PathBuf::from("/tmp/aa/bb/cc/dd/ee/"),
            PathBuf::from("/home/me/proj/ff/gg/hh/ii/jj"),
        ]
    );
}

#[test]
fn a_tab_reported_on_another_host_yields_no_candidates() {
    let screen = b"cat /etc/hosts and src/main.rs";

    // The report names a host other than ours.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    terminal.note_current_directory("file://otherserver/home/me");
    show(&mut terminal, screen);
    assert!(kept(&terminal).is_empty());
    assert!(worker.queued().is_empty());

    // Without our own name, a named host is taken at its word.
    let (mut terminal, mut worker) = paths_terminal(None);
    terminal.note_current_directory("file://otherserver/home/me");
    show(&mut terminal, screen);
    assert!(kept(&terminal).is_empty());
    assert!(worker.queued().is_empty());

    // An empty host is local by convention.
    let (mut terminal, mut worker) = paths_terminal(None);
    terminal.note_current_directory("file:///home/me");
    show(&mut terminal, screen);
    assert_eq!(
        worker.queued(),
        [
            PathBuf::from("/etc/hosts"),
            PathBuf::from("/home/me/src/main.rs"),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_tab_without_a_report_is_treated_as_local() {
    // No report: the tab is local, and the folder is the one `/proc`
    // reads off the shell, this test's own working directory.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    show(&mut terminal, b"cat ./notes/a.md and /etc/hosts");
    let cwd = std::env::current_dir().expect("the test's working directory");
    assert_eq!(
        worker.queued(),
        [cwd.join("notes/a.md"), PathBuf::from("/etc/hosts")]
    );

    // A local report, by the DNS rule without regard to case: its path
    // is the folder, before the `/proc` one.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    terminal.note_current_directory("file://MyBox/home/me/proj");
    show(&mut terminal, b"cat src/main.rs");
    assert_eq!(
        worker.queued(),
        [PathBuf::from("/home/me/proj/src/main.rs")]
    );
}

#[test]
fn one_scan_queues_at_most_64_checks() {
    // A screen of 24 rows, each packed with distinct absolute paths up
    // to its 80 columns: more than two hundred candidates, all kept.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    let mut screen = Vec::new();
    let mut number = 0usize;
    for row in 0..24 {
        let mut width = 0usize;
        // Room for one more token, its space included, inside the row.
        while width + "/p/000 ".len() <= 78 {
            number += 1;
            let token = format!("/p/{number} ");
            width += token.len();
            write!(&mut screen, "{token}").expect("write into a Vec<u8>");
        }
        if row < 23 {
            screen.extend_from_slice(b"\r\n");
        }
    }
    let total = number;
    assert!(
        total >= 200,
        "the stage's own fact: two hundred candidates at least ({total})"
    );
    show(&mut terminal, &screen);
    let all = resolved(&terminal);
    assert_eq!(all.len(), total, "every candidate is kept");
    assert_eq!(all[0].1, PathBuf::from("/p/1"));
    assert_eq!(
        all[total - 1].1,
        PathBuf::from(format!("/p/{total}")),
        "the screen's last row is still on screen"
    );
    let first_batch: Vec<PathBuf> = all[..64].iter().map(|(_, path)| path.clone()).collect();
    assert_eq!(
        worker.queued(),
        first_batch,
        "one scan queues exactly 64, in reading order"
    );
    assert_eq!(terminal.path_links.pending.len(), 64);

    // The rest wait for the next scan: it queues the next 64, and none
    // of the first 64 again, their checks standing unanswered.
    terminal.update();
    let next_batch: Vec<PathBuf> = all[64..128].iter().map(|(_, path)| path.clone()).collect();
    assert_eq!(worker.queued(), next_batch);
    assert_eq!(terminal.path_links.pending.len(), 128);
}

#[test]
fn a_pending_check_is_not_queued_twice() {
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    show(
        &mut terminal,
        b"cp /etc/hosts /etc/hosts.bak; cat /etc/hosts",
    );
    // The path written twice on the screen is queued once.
    assert_eq!(
        worker.queued(),
        [PathBuf::from("/etc/hosts"), PathBuf::from("/etc/hosts.bak")]
    );

    // The next scan, nothing answered: nothing again.
    terminal.update();
    assert!(worker.queued().is_empty());

    // The screen changes around the pending path: only the new path is
    // queued.
    show(
        &mut terminal,
        b"cp /etc/hosts /etc/hostname; cat /etc/hosts",
    );
    assert_eq!(worker.queued(), [PathBuf::from("/etc/hostname")]);
}

#[test]
fn a_confirmed_path_is_not_queued_again() {
    // The store hand-filled, as the worker's answers fill it later: a
    // path known to stand is not asked for again, and the budget goes
    // to the candidates not known yet. Were it asked for, the first 64
    // confirmed paths on screen would take the whole budget every scan.
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    show(&mut terminal, b"cat /etc/hosts");
    assert_eq!(worker.queued(), [PathBuf::from("/etc/hosts")]);
    let path = PathBuf::from("/etc/hosts");
    let _ = terminal.path_links.pending.remove(&path);
    terminal.path_links.confirmed.insert(path);
    terminal.update();
    assert!(worker.queued().is_empty());
}

#[test]
fn a_full_inlet_costs_a_skip_and_a_retry_at_the_next_scan() {
    // An inlet with room for one check, nobody draining it.
    let (mut terminal, _events) = silent_rich_terminal_over_stat(
        |options| options.hostname = Some("mybox".to_owned()),
        Some(Arc::new(Path::exists)),
    );
    let (checks_tx, mut checks_rx) = mpsc::channel(1);
    let (_answers_tx, answers_rx) = mpsc::unbounded_channel();
    terminal
        .path_links
        .install_path_channels(checks_tx, answers_rx);

    show(&mut terminal, b"cat /etc/a /etc/b /etc/c");
    assert_eq!(drain(&mut checks_rx), [PathBuf::from("/etc/a")]);
    assert_eq!(
        kept(&terminal).len(),
        3,
        "the two the inlet had no room for are kept as candidates"
    );
    assert_eq!(
        terminal.path_links.pending.len(),
        1,
        "and do not stand as pending"
    );

    // Room again at the next scan: the second goes in, the first
    // standing unanswered, and the third waits once more.
    terminal.update();
    assert_eq!(drain(&mut checks_rx), [PathBuf::from("/etc/b")]);
    terminal.update();
    assert_eq!(drain(&mut checks_rx), [PathBuf::from("/etc/c")]);
}

#[test]
fn a_dead_inlet_costs_a_skip_never_a_block() {
    let (mut terminal, worker) = paths_terminal(Some("mybox"));
    let FakeWorker {
        checks: dead_inlet,
        answers: _answers,
    } = worker;
    drop(dead_inlet);
    // The scan returns, which is the proof it did not block, and the
    // candidate stands as a candidate.
    show(&mut terminal, b"cat /etc/hosts");
    assert_eq!(
        kept(&terminal)
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["/etc/hosts"]
    );
    assert!(terminal.path_links.pending.is_empty());

    // A live inlet installed: the next scan queues what the dead one
    // refused.
    let (checks_tx, mut checks_rx) = mpsc::channel(64);
    let (_answers_tx, answers_rx) = mpsc::unbounded_channel();
    terminal
        .path_links
        .install_path_channels(checks_tx, answers_rx);
    terminal.update();
    assert_eq!(drain(&mut checks_rx), [PathBuf::from("/etc/hosts")]);
}

#[test]
fn with_no_worker_standing_the_scan_queues_nothing_and_keeps_the_candidates() {
    // A terminal built with no worker, the state a thread that cannot
    // start leaves too: no inlet, and nothing queued.
    let (mut terminal, _events) =
        silent_rich_terminal_over_stat(|options| options.hostname = Some("mybox".to_owned()), None);
    show(&mut terminal, b"cat /etc/hosts");
    assert!(terminal.path_links.path_checks.is_none());
    assert!(terminal.path_links.pending.is_empty());
    assert_eq!(
        kept(&terminal)
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["/etc/hosts"]
    );
}

#[test]
fn install_path_channels_hands_the_engine_the_tests_own_halves() {
    let (mut terminal, mut worker) = paths_terminal(Some("mybox"));
    show(&mut terminal, b"cat /etc/hosts");
    // The scan's queueing lands in the test's receiver.
    assert_eq!(worker.queued(), [PathBuf::from("/etc/hosts")]);

    // An answer goes in through the test's sender and arrives at the
    // engine's outlet. The outlet is unbounded: the send cannot wait.
    let answer = PathAnswer {
        path: PathBuf::from("/etc/hosts"),
        exists: true,
    };
    worker
        .answers
        .send(answer.clone())
        .expect("the engine holds the outlet");
    assert_eq!(terminal.path_links.path_answers.try_recv(), Ok(answer));
}

// --- the lookup's third tier (path-links Task 2, the store hand-filled) ---

#[test]
fn the_lookup_answers_a_stored_path_with_its_bounds_and_no_unstored_one() {
    let (mut terminal, _worker) = paths_terminal(Some("mybox"));
    terminal.note_current_directory("file://mybox/home/me/proj");
    show(&mut terminal, b"cat /etc/hosts:12:7 and src/main.rs");
    let found = resolved(&terminal);
    assert_eq!(found.len(), 2, "the stage's own fact: two candidates");
    let (first, second) = (&found[0].0, &found[1].0);

    // The store empty: no path is a link, the spine's answer exactly.
    assert_eq!(terminal.link_under_point(*first.start()), None);
    assert_eq!(terminal.link_under_point(*second.start()), None);

    // The store hand-filled, as the worker's answers fill it in Task 3.
    terminal
        .path_links
        .confirmed
        .insert(PathBuf::from("/etc/hosts"));
    let under = terminal
        .link_under_point(*first.start())
        .expect("a stored candidate is a link");
    assert_eq!(under.hit.kind, LinkKind::Path);
    assert_eq!(under.hit.url, "/etc/hosts");
    assert_eq!(under.hit.text, "/etc/hosts:12:7");
    assert_eq!(under.hit.path, Some(PathBuf::from("/etc/hosts")));
    assert_eq!((under.hit.line, under.hit.col), (Some(12), Some(7)));
    // Its bounds are the range the underline hook draws.
    assert_eq!(under.tagged_id, None);
    assert_eq!(under.range, Some(first.clone()));
    // A point inside the candidate answers the same link.
    let inside = Point::new(first.start().line, Column(first.start().column.0 + 9));
    assert_eq!(terminal.link_under_point(inside), Some(under.clone()));

    // The other candidate is not in the store: still no link.
    assert_eq!(terminal.link_under_point(*second.start()), None);
}
