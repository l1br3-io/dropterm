// SPDX-License-Identifier: GPL-3.0-only
// Copyright 2023 System76 <info@system76.com>
//
// Originated from cosmic-term
// (<https://github.com/pop-os/cosmic-term>) src/terminal.rs at commit
// 9129277. The file has since diverged substantially from that pin
// while remaining recognizably derived.
//
// Changes from upstream: this is a drop-down terminal without
// panes/profiles/context-menu/password-manager, so
// `TerminalPaneGrid`, cosmic-term's pane/tab-keyed `EventProxy` (replaced
// by the `TabId`-tagging `TaggedEventProxy`), `MenuState`,
// `ProfileId` and `tab_title_override` have been removed, and the
// coupling to cosmic-term's own `Config`/`ColorSchemeKind`/profile-keyed
// theme map has been replaced with a small local `TerminalOptions`
// struct plus an already-resolved `Colors` value passed in by the
// caller. The PTY/VTE/grid-to-buffer logic was carried over
// unmodified at the adaptation pin; the divergence above came later.

//! The links on the grid: the hit under a point, tagged text, the hint post-processor.

use super::{
    Boundary, Column, Dimensions, Direction, Event, Flags, Line, LinkHit, LinkKind, LinkMatch,
    MAX_SEARCH_LINES, Match, Point, RegexSearch, TabId, TaggedEventProxy, Term, Terminal,
    compile_rules, mpsc,
};
use crate::core::links::{PathCandidate, path_candidates, resolve};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use alacritty_terminal::{Grid, grid::Row, term::cell::Cell};

/// The URL-detection regex alacritty ships, verbatim, plus one
/// alternative of this fork's own (dropterm-scheme spec):
/// <https://github.com/alacritty/alacritty/blob/4a7728bf7fac06a35f27f6c4f31e0d9214e5152b/alacritty/src/config/ui_config.rs#L36-L39>.
/// `dropterm://`, a lowercase slug, a dot and at least one more
/// character, the shared class deciding the end as it does for
/// `https://`. The alternative closes the `i` flag over its scheme
/// and slug: a pattern holding no uppercase letter is compiled
/// case-insensitive, which is why `HTTPS://` spots as well, and a
/// `dropterm://` link is lowercase only.
pub(super) fn url_regex_search() -> RegexSearch {
    let url_regex = "(ipfs:|ipns:|magnet:|mailto:|gemini://|gopher://|https://|http://|news:|file:|git://|ssh:|ftp://|(?-i:dropterm://[a-z0-9-]+\\.))\
                         [^\u{0000}-\u{001F}\u{007F}-\u{009F}<>\"\\s{-}\\^⟨⟩`]+";
    RegexSearch::new(url_regex).unwrap()
}

/// What hovers over one point: the hit the payload carries, and the
/// writer's answer to the two underline draw hooks (a tagged link's
/// id, or a spotted link's range — the other always `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkUnderPointer {
    pub hit: LinkHit,
    pub tagged_id: Option<String>,
    pub range: Option<Match>,
}

/// Iterate over all visible regex matches.
/// This includes the screen ± 100 lines ([`MAX_SEARCH_LINES`]).
/// Duplicated from alacritty's display/hint.rs.
pub fn visible_regex_match_iter<'a, T>(
    term: &'a Term<T>,
    regex: &'a mut RegexSearch,
) -> impl Iterator<Item = alacritty_terminal::term::search::Match> + 'a {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "display offset is bounded by history capacity (< i32::MAX)"
    )]
    let viewport_start = Line(-(term.grid().display_offset() as i32));
    let viewport_end = viewport_start + term.bottommost_line();
    let mut start = term.line_search_left(Point::new(viewport_start, Column(0)));
    let mut end = term.line_search_right(Point::new(viewport_end, Column(0)));
    start.line = start.line.max(viewport_start - MAX_SEARCH_LINES);
    end.line = end.line.min(viewport_end + MAX_SEARCH_LINES);

    alacritty_terminal::term::search::RegexIter::new(start, end, Direction::Right, term, regex)
        .skip_while(move |rm| rm.end().line < viewport_start)
        .take_while(move |rm| rm.start().line <= viewport_end)
}

/// The cells' characters over one grid range: a wide glyph's spacer
/// cell contributes nothing (its glyph sits in the cell before it),
/// a tab reads as a space (the same rule the cursor-line scrape
/// applies), and wrapped rows join with no separator — a soft wrap
/// is one line of text the terminal folded, so the link's text is
/// one string.
pub(super) fn grid_range_text<T>(term: &Term<T>, range: &Match) -> String {
    let grid = term.grid();
    let columns = grid.columns();
    let start = range.start();
    let end = range.end();
    let mut text = String::new();
    for line in start.line.0..=end.line.0 {
        let row = &grid[Line(line)];
        let first = if line == start.line.0 {
            start.column.0
        } else {
            0
        };
        let last = if line == end.line.0 {
            end.column.0
        } else {
            columns - 1
        };
        for column in first..=last {
            let cell = &row[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            text.push(match cell.c {
                '\t' => ' ',
                c => c,
            });
        }
    }
    text
}

/// A tagged link's on-screen text: the cells sharing its hyperlink
/// id on the queried row and across its soft-wrapped continuation
/// (the row's last cell carries `WRAPLINE` and the next row's first
/// cell shares the id). A spacer cell belongs to the glyph before
/// it, so the walk skips it without ending the run.
fn tagged_link_text<T>(term: &Term<T>, point: Point, id: &str) -> String {
    let grid = term.grid();
    let columns = grid.columns();
    let is_link = |point: Point| grid[point].hyperlink().is_some_and(|link| link.id() == id);

    // Left to the run's first cell.
    let mut start = point;
    while start.column.0 > 0 {
        let prev = Point::new(start.line, Column(start.column.0 - 1));
        let prev_cell = &grid[prev];
        if prev_cell.hyperlink().is_some_and(|link| link.id() == id)
            || prev_cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            start = prev;
        } else {
            break;
        }
    }

    // Right from there; across each soft wrap the run continues.
    let mut text = String::new();
    let mut line = start.line;
    let mut column = start.column.0;
    loop {
        let row = &grid[line];
        while column < columns {
            let cell = &row[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                column += 1;
                continue;
            }
            if is_link(Point::new(line, Column(column))) {
                text.push(match cell.c {
                    '\t' => ' ',
                    c => c,
                });
                column += 1;
                continue;
            }
            break;
        }
        if column < columns {
            break;
        }
        // The run consumed its row: continue only when the row
        // wrapped and the next row's first cell shares the id.
        let next = Point::new(Line(line.0 + 1), Column(0));
        if !row[Column(columns - 1)].flags.contains(Flags::WRAPLINE)
            || next.line > grid.bottommost_line()
            || !is_link(next)
        {
            break;
        }
        line = next.line;
        column = 0;
    }
    text
}
/** Copy of <https://github.com/alacritty/alacritty/blob/4a7728bf7fac06a35f27f6c4f31e0d9214e5152b/alacritty/src/display/hint.rs#L433C1-L572C1> */
/// Iterator over all post-processed matches inside an existing hint match.
pub(super) struct HintPostProcessor<'a, T> {
    /// Regex search DFAs.
    regex: &'a mut RegexSearch,

    /// Terminal reference.
    term: &'a Term<T>,

    /// Next hint match in the iterator.
    next_match: Option<alacritty_terminal::term::search::Match>,

    /// Start point for the next search.
    start: Point,

    /// End point for the hint match iterator.
    end: Point,
}

impl<'a, T> HintPostProcessor<'a, T> {
    /// Create a new iterator for an unprocessed match.
    pub(super) fn new(
        term: &'a Term<T>,
        regex: &'a mut RegexSearch,
        regex_match: alacritty_terminal::term::search::Match,
    ) -> Self {
        let mut post_processor = Self {
            next_match: None,
            start: *regex_match.start(),
            end: *regex_match.end(),
            term,
            regex,
        };

        // Post-process the first hint match.
        post_processor.next_processed_match(regex_match);

        post_processor
    }

    /// Apply some hint post processing heuristics.
    ///
    /// This will check the end of the hint and make it shorter if certain characters are determined
    /// to be unlikely to be intentionally part of the hint.
    ///
    /// This is most useful for identifying URLs appropriately.
    fn hint_post_processing(
        &self,
        regex_match: &alacritty_terminal::term::search::Match,
    ) -> Option<alacritty_terminal::term::search::Match> {
        let mut iter = self.term.grid().iter_from(*regex_match.start());

        let mut c = iter.cell().c;

        // Truncate uneven number of brackets.
        let end = *regex_match.end();
        let mut open_parents = 0;
        let mut open_brackets = 0;
        loop {
            match c {
                '(' => open_parents += 1,
                '[' => open_brackets += 1,
                ')' => {
                    if open_parents == 0 {
                        alacritty_terminal::grid::BidirectionalIterator::prev(&mut iter);
                        break;
                    }
                    open_parents -= 1;
                }
                ']' => {
                    if open_brackets == 0 {
                        alacritty_terminal::grid::BidirectionalIterator::prev(&mut iter);
                        break;
                    }
                    open_brackets -= 1;
                }
                _ => (),
            }

            if iter.point() == end {
                break;
            }

            match iter.next() {
                Some(indexed) => c = indexed.cell.c,
                None => break,
            }
        }

        // Truncate trailing characters which are likely to be delimiters.
        let start = *regex_match.start();
        while iter.point() != start {
            if !matches!(c, '.' | ',' | ':' | ';' | '?' | '!' | '(' | '[' | '\'') {
                break;
            }

            match alacritty_terminal::grid::BidirectionalIterator::prev(&mut iter) {
                Some(indexed) => c = indexed.cell.c,
                None => break,
            }
        }

        if start > iter.point() {
            None
        } else {
            Some(start..=iter.point())
        }
    }

    /// Loop over submatches until a non-empty post-processed match is found.
    fn next_processed_match(&mut self, mut regex_match: alacritty_terminal::term::search::Match) {
        self.next_match = loop {
            if let Some(next_match) = self.hint_post_processing(&regex_match) {
                self.start = next_match.end().add(self.term, Boundary::Grid, 1);
                break Some(next_match);
            }

            self.start = regex_match.start().add(self.term, Boundary::Grid, 1);
            if self.start > self.end {
                return;
            }

            match self
                .term
                .regex_search_right(self.regex, self.start, self.end)
            {
                Some(rm) => regex_match = rm,
                None => return,
            }
        };
    }
}

impl<T> Iterator for HintPostProcessor<'_, T> {
    type Item = alacritty_terminal::term::search::Match;

    fn next(&mut self) -> Option<Self::Item> {
        let next_match = self.next_match.take()?;

        if self.start <= self.end
            && let Some(rm) = self
                .term
                .regex_search_right(self.regex, self.start, self.end)
        {
            self.next_processed_match(rm);
        }

        Some(next_match)
    }
}

impl Terminal {
    /// The link under one grid point, or `None` when the cell
    /// carries none. A tagged link outranks a spotted one: the
    /// program said what the link is, and a rule only guesses. A path
    /// the worker confirmed comes last of all (path-links spec). The
    /// lookup reads the list `update()` built — no regex runs here,
    /// and the first entry whose range holds the point wins; the
    /// overlap chooser ordered that list so the one that wins is the
    /// longer match, the built-in's where two tie in length
    /// (link-rules spec, `resolve_overlaps`).
    pub fn link_at(&self, point: Point) -> Option<LinkHit> {
        self.link_under_point(point).map(|link| link.hit)
    }

    /// Every link on the visible screen, in reading order: the
    /// picker's rows. The same `link_at` answer for each cell,
    /// gathered once: the viewport's rows top to bottom, each row left
    /// to right, from the line the display offset names, under the one
    /// lock it takes. The window is the regex scan's and the path
    /// scan's: at the bottom of the scrollback it is `0..screen_lines`,
    /// and scrolled back the top rows stand in the history, at
    /// negative lines, which the grid indexes and [`Self::link_at`]
    /// reads; the rows below the viewport are never read.
    /// A run of cells answering one link costs that link one row; the
    /// same address twice apart on the screen stays two rows. The run
    /// is the tagged link's id, or the cells' range for a spotted link
    /// or a confirmed path, so two separate links never merge on an
    /// equal address. A lookup like [`Self::link_at`], so no regex
    /// runs here and no path is checked.
    pub fn links_on_screen(&self) -> Vec<LinkHit> {
        let term = self.term.lock();
        let grid = term.grid();
        let columns = grid.columns();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "display offset is bounded by history capacity (< i32::MAX)"
        )]
        let viewport_start = Line(-(grid.display_offset() as i32));
        let viewport_end = viewport_start + grid.bottommost_line();
        let mut links: Vec<LinkHit> = Vec::new();
        // What the last cell answered; a cell answering nothing
        // clears both, so the next link is a new row whatever it is.
        let mut previous_id: Option<String> = None;
        let mut previous_range: Option<Match> = None;
        for line in viewport_start.0..=viewport_end.0 {
            let line = Line(line);
            for column in 0..columns {
                let point = Point::new(line, Column(column));
                let Some(under) = self.link_under_point_locked(&term, point) else {
                    previous_id = None;
                    previous_range = None;
                    continue;
                };
                if under.tagged_id != previous_id || under.range != previous_range {
                    links.push(under.hit);
                }
                previous_id = under.tagged_id;
                previous_range = under.range;
            }
        }
        links
    }

    /// What [`Self::link_at`] answers, plus what the underline
    /// draws: the tagged link's id or the spotted match's range.
    /// The two draw hooks stay the single place the underline is
    /// decided — [`Self::set_hovered_link`] is only their writer.
    pub fn link_under_point(&self, point: Point) -> Option<LinkUnderPointer> {
        let term = self.term.lock();
        self.link_under_point_locked(&term, point)
    }

    /// [`Self::link_under_point`] over a term the caller already
    /// locked, so a read of many points takes the lock once.
    fn link_under_point_locked(
        &self,
        term: &Term<TaggedEventProxy>,
        point: Point,
    ) -> Option<LinkUnderPointer> {
        let grid = term.grid();

        // Tagged first: the cell's OSC 8 hyperlink — and a wide
        // glyph's spacer cell belongs to its glyph, the rule the
        // underline draw already applies.
        let cell = &grid[point];
        let mut hyperlink = cell.hyperlink();
        if hyperlink.is_none()
            && cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            && point.column.0 > 0
        {
            hyperlink = grid[Point::new(point.line, Column(point.column.0 - 1))].hyperlink();
        }
        if let Some(link) = hyperlink {
            let hit = LinkHit {
                kind: LinkKind::Tagged,
                url: link.uri().to_string(),
                text: tagged_link_text(term, point, link.id()),
                path: None,
                line: None,
                col: None,
            };
            return Some(LinkUnderPointer {
                hit,
                tagged_id: Some(link.id().to_string()),
                range: None,
            });
        }

        for entry in &self.regex_matches {
            if entry.range.contains(&point) {
                let hit = LinkHit {
                    kind: LinkKind::Spotted,
                    url: entry.address.clone(),
                    text: grid_range_text(term, &entry.range),
                    path: None,
                    line: None,
                    col: None,
                };
                return Some(LinkUnderPointer {
                    hit,
                    tagged_id: None,
                    range: Some(entry.range.clone()),
                });
            }
        }

        // The confirmed paths (path-links spec): a candidate the
        // worker confirmed, with its cells as the range the underline
        // hook draws, as for a spotted link.
        if let Some(spot) = self.path_links.confirmed_at(point) {
            let hit = spot
                .candidate
                .to_hit(&spot.resolved, &grid_range_text(term, &spot.range));
            return Some(LinkUnderPointer {
                hit,
                tagged_id: None,
                range: Some(spot.range.clone()),
            });
        }
        None
    }

    /// The hover's write into the two draw hooks — the underline's
    /// only writer beside the constructor. A tagged link feeds the
    /// hyperlink hook, a spotted one the range hook, and each clears
    /// the other; `None` clears both. The draw side reads both hooks
    /// and underlines whatever stands.
    pub fn set_hovered_link(&mut self, link: Option<&LinkUnderPointer>) {
        self.active_hyperlink_id = link.and_then(|link| link.tagged_id.clone());
        self.active_regex_match = link.and_then(|link| link.range.clone());
    }

    /// Compile the configured link rules (link-rules spec), replacing
    /// the ones standing: the rules that compiled, in config order, and
    /// one line printed per rule skipped, saying which and why. Runs at
    /// construction and at the `set_config` pass whose configured list
    /// differs from the one the standing rules came from. The line is
    /// printed, the plugins' lines' shape, since the app installs no
    /// `log` logger and a `log::warn!` here would be dropped.
    pub(super) fn compile_link_rules(&mut self) {
        let (compiled, warnings) = compile_rules(&self.link_rules_source);
        for line in warnings {
            println!("dropterm: {line}");
        }
        self.link_rules = compiled;
    }
}

// --- file paths (path-links spec) ---

/// One existence check the scan queues for the worker (path-links
/// spec, criterion 3): the path a candidate resolves to, absolute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathCheck {
    pub path: PathBuf,
}

/// The worker's answer to a [`PathCheck`]: whether the path stands on
/// this machine, a file or a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathAnswer {
    pub path: PathBuf,
    pub exists: bool,
}

/// One candidate the scan kept (path-links spec, criterion 1): the
/// cells it covers, on one row; the candidate as the grammar read it;
/// and the path it resolves to on this machine. Kept whether or not
/// its check could be queued this scan, and a link only once the
/// worker has confirmed the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSpot {
    /// The candidate's cells: its path, and its position when the
    /// text carried one.
    pub range: Match,
    /// The candidate as written.
    pub candidate: PathCandidate,
    /// Where the candidate stands on this machine, absolute.
    pub resolved: PathBuf,
}

/// What the scan needs to know about the tab for path candidates
/// (path-links spec, criterion 7): whether its paths are spotted at
/// all, and the folder relative ones resolve against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathTab {
    /// `false` when the tab's report names another machine.
    pub local: bool,
    /// A local report's path, else the folder read from `/proc`.
    pub folder: Option<PathBuf>,
}

/// The checks one scan may queue (path-links spec, criterion 4): the
/// rest wait for a later scan.
pub(super) const PATH_CHECK_BUDGET: usize = 64;

/// The path links' engine state (path-links spec): what the last scan
/// found, what the worker confirmed, what stands queued, and the seam
/// to the worker itself.
pub struct PathLinks {
    /// The last scan's candidates, in reading order: row by row from
    /// the top, and along each row. Rebuilt every `update()`.
    pub spots: Vec<PathSpot>,
    /// The paths the worker confirmed: what the lookup's third tier
    /// reads, after the tagged and the spotted ones.
    pub(super) confirmed: HashSet<PathBuf>,
    /// The paths whose check stands queued or outstanding, never
    /// queued twice while they stand here.
    pub(super) pending: HashSet<PathBuf>,
    /// The inlet to the worker: `None` when no worker stands, and then
    /// no check is ever queued.
    pub(super) path_checks: Option<mpsc::Sender<PathCheck>>,
    /// The outlet the worker's answers arrive through, drained at the
    /// head of every `update()`. Unbounded, and bounded in practice by
    /// the checks outstanding: a full outlet would lose an answer, and
    /// a path whose answer is lost would stand pending for good.
    pub(super) path_answers: mpsc::UnboundedReceiver<PathAnswer>,
    /// The worker's handle, `None` when none stands.
    pub(super) worker: Option<PathWorker>,
}

impl PathLinks {
    /// A state with no worker: no inlet, and an outlet nobody feeds.
    pub(super) fn detached() -> Self {
        let (_, path_answers) = mpsc::unbounded_channel();
        Self {
            spots: Vec::new(),
            confirmed: HashSet::new(),
            pending: HashSet::new(),
            path_checks: None,
            path_answers,
            worker: None,
        }
    }

    /// A state over a standing worker: its inlet to queue through, its
    /// outlet to drain, and its handle.
    pub(super) fn attached(
        checks: mpsc::Sender<PathCheck>,
        answers: mpsc::UnboundedReceiver<PathAnswer>,
        worker: PathWorker,
    ) -> Self {
        Self {
            spots: Vec::new(),
            confirmed: HashSet::new(),
            pending: HashSet::new(),
            path_checks: Some(checks),
            path_answers: answers,
            worker: Some(worker),
        }
    }

    /// The test seam onto the worker's channels (path-links spec,
    /// testing strategy): both halves are swapped for ones the caller
    /// owns, so a test reads the checks the scan queues and sends the
    /// answers itself. The paths standing as pending are forgotten
    /// with the old inlet, which closes behind it, and the worker that
    /// stood over it retires.
    #[cfg_attr(not(test), expect(dead_code, reason = "tests alone install the seam"))]
    pub(super) fn install_path_channels(
        &mut self,
        checks: mpsc::Sender<PathCheck>,
        answers: mpsc::UnboundedReceiver<PathAnswer>,
    ) {
        self.path_checks = Some(checks);
        self.path_answers = answers;
        self.pending.clear();
        self.worker = None;
    }

    /// Take every answer that has landed, at the head of `update()`:
    /// each path leaves the pending set, and a path that stands goes
    /// into the confirmed store. `try_recv` is the only receive, so
    /// nothing ever waits. Whether the confirmed store changed, which
    /// is what demands a repaint.
    pub(super) fn drain_answers(&mut self) -> bool {
        let mut changed = false;
        while let Ok(answer) = self.path_answers.try_recv() {
            changed |= self.land(answer);
        }
        changed
    }

    /// Take one landed answer: the path leaves the pending set, and one
    /// that stands goes into the confirmed store, for the tab's life.
    /// Whether the store gained a path.
    fn land(&mut self, answer: PathAnswer) -> bool {
        self.pending.remove(&answer.path);
        answer.exists && self.confirmed.insert(answer.path)
    }

    /// Run the candidate pass (path-links spec, criteria 1, 4, 6 and
    /// 7) over the visible rows, under the lock `update()` already
    /// holds: each row's text goes through the grammar, and a candidate
    /// that no spotted match and no tagged cell overlaps is kept with
    /// its cells and where it resolves. Each row is read alone, so a
    /// path the grid folded stays two candidates. A tab reported on
    /// another machine keeps nothing and queues nothing.
    ///
    /// Nothing here reads the disk: a kept candidate's check is queued
    /// for the worker, at most [`PATH_CHECK_BUDGET`] a pass, and the
    /// rest wait for the next pass. What the worker answered lately it
    /// is not asked again, inside [`PATH_ANSWER_TTL`].
    pub(super) fn scan(
        &mut self,
        term: &Term<TaggedEventProxy>,
        spotted: &[LinkMatch],
        home: Option<&str>,
        tab: &PathTab,
    ) {
        self.spots.clear();
        if !tab.local {
            return;
        }
        if let Some(worker) = &self.worker {
            worker.prune();
        }

        let grid = term.grid();
        let columns = grid.columns();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "display offset is bounded by history capacity (< i32::MAX)"
        )]
        let viewport_start = Line(-(grid.display_offset() as i32));
        let viewport_end = viewport_start + grid.bottommost_line();
        let mut queued = 0usize;

        for line in viewport_start.0..=viewport_end.0 {
            let line = Line(line);
            let row = row_text(&grid[line], columns);
            for candidate in path_candidates(&row.text) {
                let Some(range) = candidate_cells(&row, &candidate.span, line) else {
                    continue;
                };
                if spotted.iter().any(|entry| overlaps(&entry.range, &range))
                    || holds_hyperlink(grid, &range)
                {
                    continue;
                }
                let Some(resolved) = resolve(&candidate.path, home, tab.folder.as_deref()) else {
                    continue;
                };
                self.queue_check(&resolved, &mut queued);
                self.spots.push(PathSpot {
                    range,
                    candidate,
                    resolved,
                });
            }
        }
    }

    /// Queue one candidate's check for the worker, when it may be
    /// queued: the pass's budget still has room, the path stands neither
    /// as pending nor as confirmed, its answer is not standing cached,
    /// and the inlet takes it. `try_send` is the only send, so a full or
    /// dead inlet answers an error and nothing ever blocks: the
    /// candidate stays kept, and its check comes round again at the
    /// next pass.
    ///
    /// The cache is asked here, and not only at the worker, so that a
    /// path answered missing inside its span takes none of the budget:
    /// asked for, it would come round again every pass ahead of the
    /// candidates further down the screen, and enough of them would
    /// hold the whole budget for good.
    fn queue_check(&mut self, path: &Path, queued: &mut usize) {
        if *queued >= PATH_CHECK_BUDGET
            || self.pending.contains(path)
            || self.confirmed.contains(path)
            || self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.answered(path))
        {
            return;
        }
        let Some(checks) = &self.path_checks else {
            return;
        };
        if checks
            .try_send(PathCheck {
                path: path.to_path_buf(),
            })
            .is_err()
        {
            return;
        }
        self.pending.insert(path.to_path_buf());
        *queued += 1;
    }

    /// The confirmed candidate whose cells hold `point`, if one does:
    /// what the lookup's third tier reads, after the tagged and the
    /// spotted links.
    fn confirmed_at(&self, point: Point) -> Option<&PathSpot> {
        self.spots
            .iter()
            .find(|spot| spot.range.contains(&point) && self.confirmed.contains(&spot.resolved))
    }
}

/// How long a landed answer stands cached (path-links spec, criterion
/// 4): a burst of updates asks nothing twice inside this span, and an
/// answer older than it has expired, so a later scan asks again. The
/// plan's pick, two seconds, for a path that stands and one that does
/// not alike.
pub(super) const PATH_ANSWER_TTL: Duration = Duration::from_secs(2);

/// The existence read the worker does for one path: whether it stands
/// on this machine, a file or a folder. A parameter of the engine's
/// construction, so that a test can hand in a read that never answers.
pub(super) type PathStat = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// Whether an answer that confirms nudges the view with an
/// `Event::Wakeup`, as `GENERATOR_WAKEUPS_ENABLED` does for the
/// generator (path-links spec, criterion 5): without the nudge a link
/// would wait for the user's next keystroke to be drawn. The gpui view
/// suite turns it off, for the reason it turns the generator's off: a
/// worker thread's send wakes the event channel's receiver, and the
/// test scheduler treats a foreign-thread wake as nondeterminism.
static PATH_WAKEUPS_ENABLED: AtomicBool = AtomicBool::new(true);

/// Silence the path worker's wakeup for the process's life: the gpui
/// view suite's accommodation. See [`PATH_WAKEUPS_ENABLED`].
pub fn suppress_path_wakeups() {
    PATH_WAKEUPS_ENABLED.store(false, Ordering::Relaxed);
}

/// One landed answer as the worker's cache holds it: the verdict, and
/// when it was read.
struct PathVerdict {
    exists: bool,
    at: Instant,
}

/// What the worker's threads share: the answers that still stand
/// cached, and the paths whose check stands outstanding.
#[derive(Default)]
pub(super) struct PathShared {
    answers: HashMap<PathBuf, PathVerdict>,
    in_flight: HashSet<PathBuf>,
}

impl PathShared {
    /// The cached verdict for `path` while it is younger than
    /// [`PATH_ANSWER_TTL`], else `None`.
    fn fresh(&self, path: &Path) -> Option<bool> {
        let verdict = self.answers.get(path)?;
        (verdict.at.elapsed() < PATH_ANSWER_TTL).then_some(verdict.exists)
    }

    /// Forget every answer older than [`PATH_ANSWER_TTL`].
    fn prune(&mut self) {
        self.answers
            .retain(|_, verdict| verdict.at.elapsed() < PATH_ANSWER_TTL);
    }
}

/// The path worker's handle: what the engine holds of the coordinator
/// thread its construction built, and the state the check threads
/// write through. Dropping the handle does not stop the thread: the
/// coordinator retires when the inlet's last sender drops, which is
/// with the terminal.
pub struct PathWorker {
    shared: Arc<Mutex<PathShared>>,
}

impl PathWorker {
    /// Build the coordinator over the engine's channel halves
    /// (path-links spec, criterion 3): `None` when the thread cannot
    /// start, after one `dropterm:` line, and the engine then runs
    /// with no worker.
    pub(super) fn start(
        tab_id: TabId,
        event_tx: mpsc::UnboundedSender<(TabId, Event)>,
        checks: mpsc::Receiver<PathCheck>,
        answers: mpsc::UnboundedSender<PathAnswer>,
        stat: PathStat,
    ) -> Option<Self> {
        let shared = Arc::new(Mutex::new(PathShared::default()));
        let threads = PathChecks {
            shared: Arc::clone(&shared),
            answers,
            stat,
            tab_id,
            event_tx,
        };
        let coordinator = thread::Builder::new()
            .name("dropterm-path-links".to_owned())
            .spawn(move || threads.coordinate(checks));
        match coordinator {
            Ok(_) => Some(Self { shared }),
            Err(error) => {
                println!(
                    "dropterm: the file path worker could not start ({error}); file paths on screen will not be links"
                );
                None
            }
        }
    }

    /// Whether the worker answered `path` inside [`PATH_ANSWER_TTL`].
    /// A lock held for one map lookup, and never across a read of the
    /// disk: those run on the check threads alone.
    fn answered(&self, path: &Path) -> bool {
        lock_shared(&self.shared).fresh(path).is_some()
    }

    /// Forget the answers the span has expired, once a scan.
    fn prune(&self) {
        lock_shared(&self.shared).prune();
    }

    /// The shared state, for the engine pins alone.
    #[cfg(test)]
    pub(super) fn shared(&self) -> &Arc<Mutex<PathShared>> {
        &self.shared
    }
}

/// What the coordinator and every check thread hold of the worker,
/// each its own clone of: the shared state, the outlet, the read, and
/// the nudge's address.
#[derive(Clone)]
struct PathChecks {
    shared: Arc<Mutex<PathShared>>,
    answers: mpsc::UnboundedSender<PathAnswer>,
    stat: PathStat,
    tab_id: TabId,
    event_tx: mpsc::UnboundedSender<(TabId, Event)>,
}

impl PathChecks {
    /// The coordinator's loop: one check at a time off the inlet, each
    /// answered on its own short-lived thread, so a read that hangs
    /// holds up its own path alone. The loop ends when the inlet's last
    /// sender drops, which is with the terminal.
    fn coordinate(self, mut checks: mpsc::Receiver<PathCheck>) {
        while let Some(path) = checks.blocking_recv().map(|check| check.path) {
            let outstanding = lock_shared(&self.shared).in_flight.insert(path.clone());
            if !outstanding {
                continue;
            }
            let thread = self.clone();
            let checked = path.clone();
            let check_thread = thread::Builder::new()
                .name("dropterm-path-check".to_owned())
                .spawn(move || thread.land(checked));
            if let Err(error) = check_thread {
                // One line, and the path answered as missing without a
                // read: left unanswered it would stand pending for
                // good, and answered it is one more scan's to ask after
                // the span.
                println!(
                    "dropterm: the check of {} could not start ({error}); it is answered as missing",
                    path.display()
                );
                self.record(&path, false);
                let _ = self.answers.send(PathAnswer {
                    path,
                    exists: false,
                });
            }
        }
    }

    /// One check's thread: read the path, cache the verdict, answer the
    /// engine, and, when the answer confirms, nudge the view, in that
    /// order, so that a nudge never lands before the answer it
    /// announces. A missing path nudges nothing: it draws nothing, and
    /// the next update takes its answer. A dead outlet means the
    /// terminal is gone: the answer is dropped in silence, and the
    /// nudge with it.
    fn land(&self, path: PathBuf) {
        let exists = (self.stat)(&path);
        self.record(&path, exists);
        if self.answers.send(PathAnswer { path, exists }).is_err() {
            return;
        }
        if exists && PATH_WAKEUPS_ENABLED.load(Ordering::Relaxed) {
            let _ = self.event_tx.send((self.tab_id, Event::Wakeup));
        }
    }

    /// Write one verdict into the worker's cache, stamped now, and
    /// retire the path's in-flight mark.
    fn record(&self, path: &Path, exists: bool) {
        let mut state = lock_shared(&self.shared);
        state.answers.insert(
            path.to_path_buf(),
            PathVerdict {
                exists,
                at: Instant::now(),
            },
        );
        state.in_flight.remove(path);
    }
}

/// The shared state's lock, a poisoned one recovered: nothing in the
/// worker panics by design, and a path left unconfirmed is the whole
/// cost of a state another thread failed writing.
fn lock_shared(shared: &Arc<Mutex<PathShared>>) -> std::sync::MutexGuard<'_, PathShared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One row as the grammar reads it: the row's text, and for each of its
/// characters the byte offset where it starts in that text and the
/// column it stands in. A wide glyph's spacer cell contributes nothing
/// and a tab reads as a space, the rules [`grid_range_text`] reads the
/// cells by.
struct RowText {
    text: String,
    chars: Vec<(usize, usize)>,
}

/// Read one row of the grid into a [`RowText`].
fn row_text(row: &Row<Cell>, columns: usize) -> RowText {
    let mut text = String::new();
    let mut chars = Vec::with_capacity(columns);
    for column in 0..columns {
        let cell = &row[Column(column)];
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        chars.push((text.len(), column));
        text.push(match cell.c {
            '\t' => ' ',
            c => c,
        });
    }
    RowText { text, chars }
}

/// The cells a candidate covers on `line`: from its first character's
/// column to its last's, the position suffix included. `None` when the
/// span does not open on one of the row's characters, which a span cut
/// from the row's own text never does.
fn candidate_cells(row: &RowText, span: &Range<usize>, line: Line) -> Option<Match> {
    let first = row
        .chars
        .partition_point(|&(offset, _)| offset < span.start);
    let last = row.chars.partition_point(|&(offset, _)| offset < span.end);
    let (_, first_column) = *row.chars.get(first)?;
    let (_, last_column) = *row.chars.get(last.checked_sub(1)?)?;
    Some(Point::new(line, Column(first_column))..=Point::new(line, Column(last_column)))
}

/// Whether two ranges share a cell.
fn overlaps(one: &Match, other: &Match) -> bool {
    one.start() <= other.end() && other.start() <= one.end()
}

/// Whether any cell of a one-row range carries an OSC 8 hyperlink.
fn holds_hyperlink(grid: &Grid<Cell>, range: &Match) -> bool {
    let line = range.start().line;
    (range.start().column.0..=range.end().column.0)
        .any(|column| grid[Point::new(line, Column(column))].hyperlink().is_some())
}

impl Terminal {
    /// The tab's facts for path candidates.
    pub(super) fn path_tab(&self, working_directory: Option<&Path>) -> PathTab {
        let Some(report) = &self.reported_cwd else {
            return PathTab {
                local: true,
                folder: working_directory.map(Path::to_path_buf),
            };
        };
        if report.names_remote_host(self.hostname.as_deref()) {
            return PathTab {
                local: false,
                folder: None,
            };
        }
        #[cfg(target_os = "windows")]
        let folder = PathBuf::from(super::ReportedCwd::windows_form(&report.path));
        #[cfg(not(target_os = "windows"))]
        let folder = PathBuf::from(&report.path);
        PathTab {
            local: true,
            folder: Some(folder),
        }
    }
}
