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
    Boundary, Column, Dimensions, Direction, Flags, Line, LinkHit, LinkKind, LinkMatch,
    MAX_SEARCH_LINES, Match, Point, RegexSearch, TaggedEventProxy, Term, Terminal, compile_rules,
    mpsc,
};
use crate::core::links::{PathCandidate, path_candidates, resolve};
use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
};

use alacritty_terminal::{Grid, grid::Row, term::cell::Cell};

/// The URL-detection regex alacritty ships, verbatim:
/// <https://github.com/alacritty/alacritty/blob/4a7728bf7fac06a35f27f6c4f31e0d9214e5152b/alacritty/src/config/ui_config.rs#L36-L39>
pub(super) fn url_regex_search() -> RegexSearch {
    let url_regex = "(ipfs:|ipns:|magnet:|mailto:|gemini://|gopher://|https://|http://|news:|file:|git://|ssh:|ftp://)\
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

    /// What [`Self::link_at`] answers, plus what the underline
    /// draws: the tagged link's id or the spotted match's range.
    /// The two draw hooks stay the single place the underline is
    /// decided — [`Self::set_hovered_link`] is only their writer.
    pub fn link_under_point(&self, point: Point) -> Option<LinkUnderPointer> {
        let term = self.term.lock();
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
                text: tagged_link_text(&term, point, link.id()),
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
                    text: grid_range_text(&term, &entry.range),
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
                .to_hit(&spot.resolved, &grid_range_text(&term, &spot.range));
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
const PATH_CHECK_BUDGET: usize = 64;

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
    /// The outlet the worker's answers arrive through. Nothing reads
    /// it until the worker stands and `update()` drains it; until then
    /// the test seam alone holds it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "read by the worker's drain, which the next task adds"
        )
    )]
    pub(super) path_answers: mpsc::Receiver<PathAnswer>,
}

impl PathLinks {
    /// A state with no worker: no inlet, and an outlet nobody feeds.
    pub(super) fn detached() -> Self {
        let (_, path_answers) = mpsc::channel(PATH_CHECK_BUDGET);
        Self {
            spots: Vec::new(),
            confirmed: HashSet::new(),
            pending: HashSet::new(),
            path_checks: None,
            path_answers,
        }
    }

    /// The test seam onto the worker's channels (path-links spec,
    /// testing strategy): both halves are swapped for ones the caller
    /// owns, so a test reads the checks the scan queues and sends the
    /// answers itself. The paths standing as pending are forgotten
    /// with the old inlet: the new worker has none of them outstanding.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "tests alone install the seam until the worker stands"
        )
    )]
    pub(super) fn install_path_channels(
        &mut self,
        checks: mpsc::Sender<PathCheck>,
        answers: mpsc::Receiver<PathAnswer>,
    ) {
        self.path_checks = Some(checks);
        self.path_answers = answers;
        self.pending.clear();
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
    /// rest wait for the next pass.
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
    /// as pending nor as confirmed, and the inlet takes it. `try_send`
    /// is the only send, so a full or dead inlet answers an error and
    /// nothing ever blocks: the candidate stays kept, and its check
    /// comes round again at the next pass.
    fn queue_check(&mut self, path: &Path, queued: &mut usize) {
        if *queued >= PATH_CHECK_BUDGET
            || self.pending.contains(path)
            || self.confirmed.contains(path)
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
