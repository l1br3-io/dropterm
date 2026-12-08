use std::sync::Condvar;

use super::links::{PATH_ANSWER_TTL, PathSpot, PathStat};
use super::path_links::{resolved, show};
use super::*;

use crate::core::links::PathCandidate;

// --- the worker (path-links Task 3) ---

/// The pins' clock: what a landed answer is given, and what a read
/// that never answers is not.
const DEADLINE: Duration = Duration::from_secs(10);

/// A scratch folder under the temp dir, one per pin, removed with the
/// guard: the paths a pin shows are real files, made and unmade by the
/// pin alone.
struct Scratch {
    folder: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Self {
        // The pins show their paths on the grid's 80 columns, so the
        // root must be short: macOS's default temp root
        // (/var/folders/…, 60+ characters) soft-wrapped every path
        // into two candidates and six candidates stood where three
        // were pinned (the macOS red of 2026-12-09). /tmp is short on
        // every unix these pins run on (Linux CI, macOS); the default
        // stays the fallback.
        let root = if Path::new("/tmp").is_dir() {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        let folder = root.join(format!(
            "dropterm-path-worker-{}-{name}",
            std::process::id()
        ));
        // A run that died before its guard leaves the folder behind.
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the pin's scratch folder");
        Self { folder }
    }

    /// A path under the scratch folder, its own folders made.
    fn path(&self, relative: &str) -> PathBuf {
        let path = self.folder.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the path's folders");
        }
        path
    }

    /// A path under the scratch folder that stands on the disk: an
    /// empty file.
    fn file(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        std::fs::write(&path, b"").expect("the pin's file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The read the engine's own construction hands the worker.
fn real_stat() -> PathStat {
    Arc::new(Path::exists)
}

/// The gate a held read stands at: the paths whose read waits, and
/// whether they were let through.
#[derive(Default)]
struct Gate {
    held: Vec<PathBuf>,
    open: bool,
}

/// An existence read the pin shapes (path-links spec, criterion 3):
/// every read is recorded, and a read of a held path does not return
/// until the pin lets it through, the check that never answers.
#[derive(Clone, Default)]
struct StatGate {
    /// The reads so far, in order, and the signal a new one sends.
    log: Arc<(Mutex<Vec<PathBuf>>, Condvar)>,
    /// The gate the held reads stand at.
    gate: Arc<(Mutex<Gate>, Condvar)>,
}

impl StatGate {
    /// A read that records itself and holds each of `held`.
    fn holding(held: &[PathBuf]) -> Self {
        Self {
            gate: Arc::new((
                Mutex::new(Gate {
                    held: held.to_vec(),
                    open: false,
                }),
                Condvar::new(),
            )),
            ..Self::default()
        }
    }

    /// The read itself, to hand the construction.
    fn stat(&self) -> PathStat {
        let log = Arc::clone(&self.log);
        let gate = Arc::clone(&self.gate);
        Arc::new(move |path: &Path| {
            {
                let (lock, signal) = &*log;
                let mut seen = lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                seen.push(path.to_path_buf());
                signal.notify_all();
            }
            let (lock, signal) = &*gate;
            let mut state = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while !state.open && state.held.iter().any(|held| held == path) {
                state = signal
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            drop(state);
            path.exists()
        })
    }

    /// How many times `path` was read.
    fn reads_of(&self, path: &Path) -> usize {
        self.log
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|seen| seen.as_path() == path)
            .count()
    }

    /// Whether `path` was read at all.
    fn has_read(&self, path: &Path) -> bool {
        self.reads_of(path) > 0
    }

    /// Wait until at least `count` reads have happened: a look that
    /// sees nothing proves nothing.
    fn wait_for_reads(&self, count: usize) {
        let (lock, signal) = &*self.log;
        let seen = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (seen, timed_out) = signal
            .wait_timeout_while(seen, DEADLINE, |seen| seen.len() < count)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(
            !timed_out.timed_out(),
            "the worker never read {count} paths (it read {:?})",
            *seen
        );
    }

    /// Let every held read through.
    fn release(&self) {
        let (lock, signal) = &*self.gate;
        let mut state = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.open = true;
        drop(state);
        signal.notify_all();
    }

    /// Let the reads of `path` through, the rest still held.
    fn let_through(&self, path: &Path) {
        let (lock, signal) = &*self.gate;
        let mut state = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.held.retain(|held| held != path);
        drop(state);
        signal.notify_all();
    }
}

/// A rich-mode terminal over a real worker reading existence through
/// `stat`, and the channel its wakeup arrives through. Autosuggestions
/// are off: the generators' construction pre-warm would nudge the same
/// channel, and the pins read the worker's nudge alone.
fn worker_terminal(stat: PathStat) -> (Terminal, mpsc::UnboundedReceiver<(TabId, Event)>) {
    silent_rich_terminal_over_stat(
        |options| options.autosuggestions_enabled = false,
        Some(stat),
    )
}

/// Drive `update()` until `want` holds, inside the pin's clock: every
/// look is a full engine update, the cadence the app's Wakeup loop
/// produces. Answers how many were driven.
fn update_until(terminal: &mut Terminal, want: impl Fn(&Terminal) -> bool, what: &str) -> u32 {
    let deadline = Instant::now() + DEADLINE;
    let mut updates = 0u32;
    loop {
        terminal.update();
        updates += 1;
        if want(terminal) {
            return updates;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what} (pending {:?}, confirmed {:?})",
            terminal.path_links.pending,
            terminal.path_links.confirmed
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Wait until `holds`, inside the pin's clock.
fn wait_until(holds: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + DEADLINE;
    while !holds() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Take every event standing in the tagged channel.
fn drain_events(events: &mut mpsc::UnboundedReceiver<(TabId, Event)>) {
    while events.try_recv().is_ok() {}
}

/// Wait for the channel's next `Wakeup`, inside the pin's clock, and
/// whose it is.
fn next_wakeup(events: &mut mpsc::UnboundedReceiver<(TabId, Event)>) -> TabId {
    let deadline = Instant::now() + DEADLINE;
    loop {
        match events.try_recv() {
            Ok((tab_id, Event::Wakeup)) => return tab_id,
            Ok(_) | Err(mpsc::error::TryRecvError::Empty) => {}
            Err(mpsc::error::TryRecvError::Disconnected) => {
                panic!("the tagged channel closed before the worker's wakeup")
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the worker's wakeup"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The link standing on a candidate's first cell, as its address.
fn url_at(terminal: &Terminal, cells: &Match) -> Option<String> {
    terminal.link_at(*cells.start()).map(|hit| hit.url)
}

// --- the lookup's third tier, filled by the worker ---

#[test]
fn a_confirmed_candidate_becomes_a_path_link_with_its_fields() {
    // A file that stands, shown with a position: the worker's answer
    // makes it the hit of criterion 5, the kind `Path`, the absolute
    // path, the text as written, and the position.
    let scratch = Scratch::new("fields");
    let file = scratch.file("src/main.rs");
    let shown = format!("{}:42:7", file.display());
    let (mut terminal, _events) = worker_terminal(real_stat());
    show(&mut terminal, format!("{shown}\r\n").as_bytes());
    let found = resolved(&terminal);
    assert_eq!(found.len(), 1, "the stage's own fact: one candidate");
    let cells = &found[0].0;

    // The answer has not been drained: the spine's answer still.
    assert_eq!(terminal.link_at(*cells.start()), None);

    update_until(
        &mut terminal,
        |terminal| terminal.path_links.confirmed.contains(&file),
        "the worker to confirm the file",
    );
    let hit = terminal
        .link_at(*cells.start())
        .expect("a confirmed candidate is a link");
    assert_eq!(hit.kind, LinkKind::Path);
    assert_eq!(hit.url, file.display().to_string());
    assert_eq!(hit.text, shown);
    assert_eq!(hit.path, Some(file.clone()));
    assert_eq!((hit.line, hit.col), (Some(42), Some(7)));
    // A point inside the candidate answers the same link, and the
    // underline's range is the candidate's cells.
    let inside = Point::new(cells.start().line, Column(cells.start().column.0 + 3));
    let under = terminal
        .link_under_point(inside)
        .expect("a point inside the confirmed candidate");
    assert_eq!(under.hit, hit);
    assert_eq!(under.tagged_id, None);
    assert_eq!(under.range, Some(cells.clone()));

    // A position on screen is optional: a path alone is a hit without
    // one.
    let bare = scratch.file("readme.md");
    show(
        &mut terminal,
        format!("{}\r\n{}\r\n", shown, bare.display()).as_bytes(),
    );
    let found = resolved(&terminal);
    assert_eq!(found.len(), 2);
    update_until(
        &mut terminal,
        |terminal| terminal.path_links.confirmed.contains(&bare),
        "the worker to confirm the second file",
    );
    let hit = terminal
        .link_at(*found[1].0.start())
        .expect("the bare path is a link");
    assert_eq!(hit.kind, LinkKind::Path);
    assert_eq!(hit.text, bare.display().to_string());
    assert_eq!((hit.line, hit.col), (None, None));
}

#[test]
fn an_unconfirmed_candidate_is_no_link() {
    // One read held, never answering, and one answered missing: both
    // candidates are kept, and neither is a link.
    let scratch = Scratch::new("unconfirmed");
    let held = scratch.file("held.rs");
    let missing = scratch.path("missing.rs");
    let gate = StatGate::holding(std::slice::from_ref(&held));
    let (mut terminal, _events) = worker_terminal(gate.stat());
    show(
        &mut terminal,
        format!("{}\r\n{}\r\n", held.display(), missing.display()).as_bytes(),
    );
    let found = resolved(&terminal);
    assert_eq!(found.len(), 2, "the stage's own fact: two candidates");
    let (held_cells, missing_cells) = (&found[0].0, &found[1].0);

    // Both were asked for: the held read was taken and stands at the
    // gate, and the missing path's answer landed.
    gate.wait_for_reads(2);
    update_until(
        &mut terminal,
        |terminal| !terminal.path_links.pending.contains(&missing),
        "the missing path's answer to land",
    );
    assert!(gate.has_read(&held) && gate.has_read(&missing));
    assert!(terminal.path_links.pending.contains(&held));

    assert_eq!(terminal.link_at(*held_cells.start()), None);
    assert_eq!(terminal.link_at(*missing_cells.start()), None);
    assert_eq!(resolved(&terminal).len(), 2, "both stay candidates");
    gate.release();
}

// --- the rank (criterion 6) ---

#[test]
fn a_confirmed_candidate_inside_a_spotted_link_yields_to_it() {
    // The scan never keeps a candidate that a spotted match or a tagged
    // cell overlaps, so the rank is pinned on state built by hand: a
    // confirmed path under a URL the scan spots, one under a tagged
    // label, and one no other link covers, all on one row.
    let scratch = Scratch::new("yields");
    let url = "https://example.com/x";
    let row = format!("see {url} then ");
    let shown = format!("{row}\x1b]8;;https://example.org\x1b\\label\x1b]8;;\x1b\\");
    let (mut terminal, _events) = worker_terminal(real_stat());
    show(&mut terminal, shown.as_bytes());
    let top = Line(0);
    let cells = |text: &str, at: usize| {
        Point::new(top, Column(at))..=Point::new(top, Column(at + text.len() - 1))
    };
    let url_cells = cells(url, "see ".len());
    let then_cells = cells("then", "see ".len() + url.len() + 1);
    let label_cells = cells("label", row.len());

    // The stage's own facts: the URL is a spotted link, the label a
    // tagged one, and the row's third word is no link.
    let under_url = terminal
        .link_at(*url_cells.start())
        .expect("the url is a spotted link");
    assert_eq!(under_url.kind, LinkKind::Spotted);
    assert_eq!(under_url.url, url);
    let under_label = terminal
        .link_under_point(*label_cells.start())
        .expect("the label is a tagged link");
    assert_eq!(under_label.hit.kind, LinkKind::Tagged);
    assert!(under_label.tagged_id.is_some());
    assert_eq!(terminal.link_at(*then_cells.start()), None);

    // The store hand-filled, as a scan that kept the three before the
    // links came to cover two of them would have it. No update from
    // here: a scan would rebuild the candidates.
    let under_url_file = scratch.path("under-url.rs");
    let under_label_file = scratch.path("under-label.rs");
    let then_file = scratch.path("then.rs");
    let spot = |range: Match, file: &Path| PathSpot {
        range,
        candidate: PathCandidate {
            path: file.display().to_string(),
            line: None,
            col: None,
            span: 0..0,
        },
        resolved: file.to_path_buf(),
    };
    terminal.path_links.spots = vec![
        spot(url_cells.clone(), &under_url_file),
        spot(label_cells.clone(), &under_label_file),
        spot(then_cells.clone(), &then_file),
    ];
    terminal.path_links.confirmed.extend([
        under_url_file.clone(),
        under_label_file.clone(),
        then_file.clone(),
    ]);

    // Tagged first, the spotted match next, the confirmed path last.
    assert_eq!(terminal.link_at(*url_cells.start()), Some(under_url));
    assert_eq!(
        terminal.link_under_point(*label_cells.start()),
        Some(under_label)
    );
    let hit = terminal
        .link_at(*then_cells.start())
        .expect("the confirmed path no other link covers");
    assert_eq!(hit.kind, LinkKind::Path);
    assert_eq!(hit.path, Some(then_file));
}

// --- criterion 3: off the UI thread, a hang delays its own path ---

#[test]
fn a_check_that_never_answers_delays_only_its_own_path() {
    // The held path stands first on the screen; two files that stand
    // come after it. Update is driven inside the pin's own clock, twice
    // at least, while the first read never answers.
    let scratch = Scratch::new("hang");
    let held = scratch.file("held.rs");
    let first = scratch.file("one.rs");
    let second = scratch.file("two.rs");
    let gate = StatGate::holding(std::slice::from_ref(&held));
    let (mut terminal, _events) = worker_terminal(gate.stat());
    show(
        &mut terminal,
        format!(
            "{}\r\n{}\r\n{}\r\n",
            held.display(),
            first.display(),
            second.display()
        )
        .as_bytes(),
    );
    let found = resolved(&terminal);
    assert_eq!(found.len(), 3, "the stage's own fact: three candidates");
    let (held_cells, first_cells, second_cells) = (&found[0].0, &found[1].0, &found[2].0);

    // The three reads were taken, the first of them at the gate. The
    // first update drains nothing of theirs, and the clock's updates
    // after it are what land the two that can answer.
    gate.wait_for_reads(3);
    terminal.update();
    let later = update_until(
        &mut terminal,
        |terminal| {
            terminal.path_links.confirmed.contains(&first)
                && terminal.path_links.confirmed.contains(&second)
        },
        "the two reads that can answer to land",
    );
    assert!(
        later >= 1,
        "the pin drove update twice inside its own clock ({})",
        later + 1
    );

    // The two that could answer are links.
    assert_eq!(
        url_at(&terminal, first_cells),
        Some(first.display().to_string())
    );
    assert_eq!(
        url_at(&terminal, second_cells),
        Some(second.display().to_string())
    );
    // The one that could not is no link yet, and still stands pending.
    assert_eq!(url_at(&terminal, held_cells), None);
    assert!(terminal.path_links.pending.contains(&held));

    // Let through, it lands like any other.
    gate.release();
    update_until(
        &mut terminal,
        |terminal| terminal.path_links.confirmed.contains(&held),
        "the released read to land",
    );
    assert_eq!(
        url_at(&terminal, held_cells),
        Some(held.display().to_string())
    );
}

// --- criterion 4: cached briefly, a path created later ---

#[test]
fn a_path_created_later_becomes_a_link_on_a_later_scan() {
    let scratch = Scratch::new("later");
    let file = scratch.path("later.rs");
    // The real read, counted: nothing is held.
    let gate = StatGate::default();
    let (mut terminal, _events) = worker_terminal(gate.stat());
    show(&mut terminal, format!("{}\r\n", file.display()).as_bytes());
    let cells = resolved(&terminal)[0].0.clone();

    // The first scan asks, and the answer is that nothing stands there.
    update_until(
        &mut terminal,
        |terminal| !terminal.path_links.pending.contains(&file),
        "the first read's answer",
    );
    assert_eq!(gate.reads_of(&file), 1);
    assert_eq!(terminal.link_at(*cells.start()), None);

    // A burst of updates inside the span asks nothing again.
    let until = Instant::now() + PATH_ANSWER_TTL / 4;
    let mut updates = 0u32;
    while Instant::now() < until {
        terminal.update();
        updates += 1;
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(updates >= 3, "a burst is several updates ({updates})");
    assert_eq!(
        gate.reads_of(&file),
        1,
        "a burst of updates does not ask twice inside the span"
    );

    // The file comes to stand, still inside the span: not asked yet.
    std::fs::write(&file, b"").expect("the pin's file");
    terminal.update();
    assert_eq!(
        gate.reads_of(&file),
        1,
        "the answer stands cached for the span"
    );

    // The answer expires: a later scan asks again, and the path that
    // came to stand is a link, after one read more and no more.
    update_until(
        &mut terminal,
        |terminal| terminal.link_at(*cells.start()).is_some(),
        "the path created later to be a link on a later scan",
    );
    assert_eq!(gate.reads_of(&file), 2);
}

// --- criterion 5: a landed answer demands a repaint ---

#[test]
fn a_landed_answer_demands_a_repaint() {
    // Two reads held at the gate: a file behind one, a path that stands
    // nowhere behind the other.
    let scratch = Scratch::new("repaint");
    let held = scratch.file("held.rs");
    let missing = scratch.path("missing.rs");
    let gate = StatGate::holding(&[held.clone(), missing.clone()]);
    let (mut terminal, mut events) = worker_terminal(gate.stat());
    // `worker_terminal` runs `/bin/cat`, so no shell prompt shares the
    // channel with the worker's wakeups.
    show(
        &mut terminal,
        format!("{}\r\n{}\r\n", held.display(), missing.display()).as_bytes(),
    );
    let found = resolved(&terminal);
    assert_eq!(found.len(), 2, "the stage's own fact: two candidates");
    let (held_cells, missing_cells) = (&found[0].0, &found[1].0);

    // Both reads taken and parked. The channel quiet, the missing path
    // let through: its answer lands, and draws nothing, so it nudges
    // nothing.
    gate.wait_for_reads(2);
    drain_events(&mut events);
    gate.let_through(&missing);
    update_until(
        &mut terminal,
        |terminal| !terminal.path_links.pending.contains(&missing),
        "the missing path's answer to land",
    );
    assert_eq!(terminal.link_at(*missing_cells.start()), None);
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        matches!(events.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
        "an answer that confirms nothing nudges nothing"
    );

    // Nothing has landed that draws: an update drains nothing and
    // demands nothing.
    terminal.needs_update = false;
    terminal.update();
    assert!(!terminal.needs_update);

    // The file's read let through: the confirming answer's nudge
    // arrives, for this tab.
    gate.release();
    assert_eq!(next_wakeup(&mut events), TabId(0));

    // The update that drains the answer is the one that arms the
    // repaint, and the link stands after it.
    assert!(!terminal.needs_update);
    terminal.update();
    assert!(
        terminal.needs_update,
        "the update that drained the answer demands a repaint"
    );
    assert!(terminal.link_at(*held_cells.start()).is_some());
}

// --- the worker's life ---

#[test]
fn dropping_the_terminal_retires_its_worker_and_a_late_answer_is_a_silent_skip() {
    // A check outstanding when the terminal drops: the coordinator
    // goes with the terminal, and the hung read, let through later,
    // finds the outlet gone and the channel closed, and skips out.
    let scratch = Scratch::new("retire");
    let held = scratch.file("held.rs");
    let gate = StatGate::holding(std::slice::from_ref(&held));
    let (mut terminal, events) = worker_terminal(gate.stat());
    show(&mut terminal, format!("{}\r\n", held.display()).as_bytes());
    gate.wait_for_reads(1);
    let shared = Arc::downgrade(
        terminal
            .path_links
            .worker
            .as_ref()
            .expect("the engine holds the worker's handle")
            .shared(),
    );
    // The engine's handle, the coordinator and the hung check.
    assert_eq!(shared.strong_count(), 3);

    drop(terminal);
    drop(events);
    wait_until(
        || shared.strong_count() <= 1,
        "the coordinator to retire with the terminal",
    );
    assert_eq!(shared.strong_count(), 1, "the hung check still stands");

    // Let through: its answer has no outlet and its nudge no receiver.
    // A silent skip, and the thread goes.
    gate.release();
    wait_until(
        || shared.strong_count() == 0,
        "the late check to land and retire",
    );
}
