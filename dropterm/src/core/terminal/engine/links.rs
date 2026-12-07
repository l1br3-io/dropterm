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
    Boundary, Column, Dimensions, Direction, Flags, Line, LinkHit, LinkKind, MAX_SEARCH_LINES,
    Match, Point, RegexSearch, Term, Terminal, compile_rules,
};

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
    /// program said what the link is, and a rule only guesses. The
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
