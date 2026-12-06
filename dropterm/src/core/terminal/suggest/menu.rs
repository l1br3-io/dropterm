// SPDX-License-Identifier: GPL-3.0-only

//! menu: the completion menu, its candidate collection and its state

use std::collections::{HashMap, VecDeque};

use super::{
    MatchLadder, Observation, SpecCommand, Suggest, SuggestionSource, context_matches,
    current_segment, env_candidates, escape_for_shell, exact_rung, fuzzy_score,
    generator_candidates, is_command_position, is_path_shaped, ladder_order, path_token,
    shared_prefix, specs_stop, trailing_token, with_trailing_space,
};

/// One completion-menu row (suggest-menu spec): the label the menu
/// displays — the completed whole, a full history line or a whole
/// table entry or PATH name — beside the suffix an accept writes
/// through `Terminal::input_no_scroll` (the one funnel, the same
/// escaped bytes the ghost's accepts carry), a description when a
/// source carries one (the specs table's entries, file-declared —
/// suggest-specs-data's cargo; every other source is bare), and the
/// provenance the
/// merge ranking orders by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuCandidate {
    pub label: String,
    /// The exact bytes an accept or fill writes through the one
    /// funnel — `pub` for the bin's view-side fixtures and the
    /// Tab-while-closed decision's insert payloads (suggest-parity
    /// spec); the funnel contract is the engine's alone.
    pub suffix: String,
    pub description: Option<String>,
    pub source: SuggestionSource,
}

/// The completion menu's loading row (async-completions): the engine
/// prepends this while the completion files still load on a
/// background thread — an honest "wait" surface, never a wrong
/// completion. The suffix is empty, so an accept writes nothing and
/// simply closes; the Specs source keeps it in the specs tier's
/// display seat.
pub(crate) fn loading_candidate() -> MenuCandidate {
    MenuCandidate {
        label: "Loading completions…".to_string(),
        suffix: String::new(),
        description: None,
        source: SuggestionSource::Specs,
    }
}

/// The menu's candidate collection (suggest-menu spec): every
/// provider's **whole** strict-prefix set — where the single-choice
/// ghost must settle for one answer (the newest match, the shared
/// prefix, the shortest name), the menu carries every match —
/// concatenated under the menu's own seat-aware priority
/// ([`menu_source_rank`], amended 2026-11-06 by the maintainer's
/// scoping report: the keyword's scope leads — `git st` lists the
/// curated subcommands above the history line, a path-shaped token
/// lists the path entries above history — where the ghost keeps its
/// locked [`super::source_rank`] with history on top; a list that already
/// carries the seat's scope leads with it, a single silent choice
/// still leans on the tab's own truth first). Each provider rides
/// its own gates unchanged (config toggles, the spawn allowlist, the
/// seat rules); pure, like every seam here. Empty input is silence
/// — no token, no list.
pub(crate) fn candidates(
    typed: &str,
    suggest: &Suggest,
    obs: &Observation<'_>,
) -> Vec<MenuCandidate> {
    // The seats read the segment the cursor stands in (rich-input
    // RI-8): through substitutions, pipes, and `;`-chains.
    let typed = current_segment(typed);
    if typed.is_empty() {
        return Vec::new();
    }
    let mut providers = [
        SuggestionSource::History,
        SuggestionSource::Path,
        SuggestionSource::Specs,
        SuggestionSource::Catalog,
        SuggestionSource::Generator,
        SuggestionSource::Env,
    ];
    providers.sort_by_key(|&source| menu_source_rank(source));
    providers
        .into_iter()
        .flat_map(|source| source_candidates(source, typed, suggest, obs))
        .collect()
}

/// The menu's own source order — the display order of
/// [`candidates`]' rows, distinct from the ghost's locked
/// [`super::source_rank`] (suggest-menu spec, amended 2026-11-06): the
/// seat-scoped providers first — path (the typed token's own
/// directory), specs (the command's own table), generator (the
/// command's own cached names) — then history, then the command
/// catalog last (command position has no settled keyword to scope
/// to; history is the better context there, and the amendment moves
/// nothing at that seat). The seats are mutually exclusive enough
/// that the scoped tier's internal order only shows where two scope
/// kinds fire at once; it keeps the ghost's relative order among
/// them. The single-choice ghost is untouched — its merge tests pin
/// `source_rank` with history on top, and one silent answer still
/// belongs to the tab's own truth.
pub(super) fn menu_source_rank(source: SuggestionSource) -> usize {
    match source {
        SuggestionSource::Path => 0,
        SuggestionSource::Env => 1,
        SuggestionSource::Specs => 2,
        SuggestionSource::Generator => 3,
        SuggestionSource::History => 4,
        SuggestionSource::Catalog => 5,
    }
}

/// One provider's whole candidate set, keyed by its variant — the
/// menu-side twin of [`super::provider_candidate`]'s dispatch.
fn source_candidates(
    source: SuggestionSource,
    typed: &str,
    suggest: &Suggest,
    obs: &Observation<'_>,
) -> Vec<MenuCandidate> {
    // The ranking's context (suggest-depth spec, OQ-3): the same
    // gated cwd the ghost's dispatch resolves, so the menu's first
    // history row and the ghost's single choice agree.
    let ranking_cwd = obs.history_context.then_some(obs.working_cwd).flatten();
    match source {
        SuggestionSource::History => history_candidates(
            typed,
            &suggest.ring,
            &suggest.cwd_by_command,
            ranking_cwd,
            obs.menu_fuzzy,
        ),
        SuggestionSource::Path => path_candidates(typed, obs),
        SuggestionSource::Specs => specs_candidates(typed, obs),
        SuggestionSource::Catalog => catalog_candidates(typed, obs),
        SuggestionSource::Generator => generator_candidates(typed, obs),
        SuggestionSource::Env => env_candidates(typed, obs),
    }
}

/// History's whole set: every ring entry with the typed line as a
/// strict prefix, context-matching entries first with recency among
/// equals (suggest-depth spec, OQ-3 — the ghost's own choice is this
/// list's head), then the rest most recent first, bounded by the
/// ring's own cap.
fn history_candidates(
    typed: &str,
    ring: &VecDeque<String>,
    cwd_by_command: &HashMap<String, String>,
    current: Option<&str>,
    fuzzy: bool,
) -> Vec<MenuCandidate> {
    let row = |entry: &String, rung: MatchLadder, score: Option<i64>| {
        (
            MenuCandidate {
                suffix: entry.strip_prefix(typed).unwrap_or_default().to_string(),
                label: entry.clone(),
                description: None,
                source: SuggestionSource::History,
            },
            rung,
            score,
        )
    };
    let mut staged: Vec<(MenuCandidate, MatchLadder, Option<i64>)> = Vec::new();
    let mut prefix: Vec<&String> = Vec::new();
    let mut fuzzy_pool: Vec<(&String, i64)> = Vec::new();
    for entry in ring.iter().rev() {
        match exact_rung(typed, entry) {
            Some(exact @ (MatchLadder::ExactCs | MatchLadder::ExactCi)) => {
                staged.push(row(entry, exact, None));
            }
            Some(MatchLadder::Prefix) => prefix.push(entry),
            // `exact_rung` never answers Fuzzy; the rest is the
            // fuzzy reach.
            _ => {
                if fuzzy && let Some(score) = fuzzy_score(entry, typed) {
                    fuzzy_pool.push((entry, score));
                }
            }
        }
    }
    // The prefix rung's context partition (SP-D3's ordering rides
    // within its rung): cwd matches first, recency among equals.
    let (matching, rest): (Vec<&String>, Vec<&String>) = prefix
        .into_iter()
        .partition(|entry| context_matches(entry, cwd_by_command, current));
    staged.extend(
        matching
            .into_iter()
            .chain(rest)
            .map(|entry| row(entry, MatchLadder::Prefix, None)),
    );
    staged.extend(
        fuzzy_pool
            .into_iter()
            .map(|(entry, score)| row(entry, MatchLadder::Fuzzy, Some(score))),
    );
    ladder_order(staged)
}

/// The path provider's whole set (suggest-menu spec): every listing
/// entry matching the typed token's final component under the
/// ghost's own rules — the same gates, the same component carve, the
/// same dotfile convention — each completing to its own escaped
/// remainder (directories suffixed `/`), where the ghost must settle
/// for the one shared prefix. An entry whose remainder cannot be
/// safely written drops alone (the per-entry silence rule), never
/// poisons the set.
fn path_candidates(typed: &str, obs: &Observation<'_>) -> Vec<MenuCandidate> {
    if !obs.paths_enabled || !obs.paths_eligible {
        return Vec::new();
    }
    let Some(token) = path_token(Some(typed)) else {
        return Vec::new();
    };
    let Some(listing) = obs.path_listing else {
        return Vec::new();
    };
    // The final component: after the last `/` — or the empty
    // component when the token is the `~` root alone.
    let component = match token.rfind('/') {
        Some(idx) => &token[idx + 1..],
        None => "",
    };
    let mut staged: Vec<(MenuCandidate, MatchLadder, Option<i64>)> = Vec::new();
    for (name, is_dir) in listing {
        // The dotfile convention gates matching itself, every rung
        // alike (the ghost's own rule): a dotfile shows only for a
        // dot-prefixed component.
        if !component.starts_with('.') && name.starts_with('.') {
            continue;
        }
        let label = if *is_dir {
            format!("{name}/")
        } else {
            name.clone()
        };
        // The append-only suffix exists only where the entry
        // case-sensitively extends the component (the honest-write
        // rule): the escaped remainder, directories suffixed `/` — a
        // directory equal to the component still appends its slash;
        // an unwritable remainder drops the row alone. A ci or fuzzy
        // row lists with no suffix: it informs, never inserts.
        let suffix = match name
            .strip_prefix(component)
            .filter(|rest| *is_dir || !rest.is_empty())
        {
            Some(rest) => {
                let mut remainder = rest.to_string();
                if *is_dir {
                    remainder.push('/');
                }
                match escape_for_shell(&remainder) {
                    Some(escaped) => escaped,
                    None => continue,
                }
            }
            None => String::new(),
        };
        match exact_rung(component, name) {
            Some(rung) => staged.push((
                MenuCandidate {
                    label,
                    suffix,
                    description: None,
                    source: SuggestionSource::Path,
                },
                rung,
                None,
            )),
            None => {
                if obs.menu_fuzzy
                    && let Some(score) = fuzzy_score(name, component)
                {
                    staged.push((
                        MenuCandidate {
                            label,
                            suffix,
                            description: None,
                            source: SuggestionSource::Path,
                        },
                        MatchLadder::Fuzzy,
                        Some(score),
                    ));
                }
            }
        }
    }
    ladder_order(staged)
}

/// The curated-specs provider's whole set, walker era (suggest-menu +
/// suggest-walker specs): the stop point's rows — the menu's
/// strict-prefix list over the walked tree, every row carrying its
/// entry's description where one exists (suggest-specs-data spec)
/// into the dim second column; the ghost never sees it (locked:
/// single-choice text). The single-choice ghost's no-information
/// floors are the ghost's alone: a list is information, so the bare
/// `--` lists the flag seat whole and an empty trailing token lists
/// the scoped next level the command word settled into. A node that
/// declares `filter_strategy = "fuzzy"` routes its rows through the
/// pinned `filter_rank` (its first caller) with the partial as the
/// query — and the honest-write discipline holds there too: a row
/// that does not extend the partial has no append-only suffix, so it
/// never carries one (an accept writes only what extends the typed
/// word).
fn specs_candidates(typed: &str, obs: &Observation<'_>) -> Vec<MenuCandidate> {
    if !obs.specs_enabled || !obs.paths_eligible {
        return Vec::new();
    }
    let Some(stop) = specs_stop(typed, obs) else {
        return Vec::new();
    };
    let rows = stop.rows();
    if stop.is_fuzzy() {
        filter_rank(stop.partial(), rows)
    } else {
        rows
    }
}

/// The command-name provider's whole set (suggest-menu spec): every
/// catalog name with the typed command word as a strict prefix — no
/// shortest-wins and no one-character floor, both tiebreak-shaped
/// rulings for the single-choice ghost that a list dissolves (a
/// listing of every `g`-word is information, not a coin flip). The
/// seat rules hold: command position, not path-shaped, non-empty.
/// Each remainder rides the escape rule; an unwritable name drops
/// alone.
fn catalog_candidates(typed: &str, obs: &Observation<'_>) -> Vec<MenuCandidate> {
    if !obs.commands_enabled || !obs.paths_eligible {
        return Vec::new();
    }
    if !is_command_position(typed) {
        return Vec::new();
    }
    let word = typed.trim_start();
    if word.is_empty() || is_path_shaped(word) {
        return Vec::new();
    }
    let mut staged: Vec<(MenuCandidate, MatchLadder, Option<i64>)> = Vec::new();
    for name in obs.command_catalog {
        // The same honest-write rule the path tier rides: only a
        // case-sensitive extension carries an append-only suffix, an
        // unwritable remainder drops the row alone, and a ci or
        // fuzzy row lists with no suffix.
        let suffix = match name.strip_prefix(word).filter(|rest| !rest.is_empty()) {
            Some(rest) => match escape_for_shell(rest) {
                Some(escaped) => escaped,
                None => continue,
            },
            None => String::new(),
        };
        match exact_rung(word, name) {
            Some(rung) => staged.push((
                MenuCandidate {
                    label: name.clone(),
                    suffix,
                    description: None,
                    source: SuggestionSource::Catalog,
                },
                rung,
                None,
            )),
            None => {
                if obs.menu_fuzzy
                    && let Some(score) = fuzzy_score(name, word)
                {
                    staged.push((
                        MenuCandidate {
                            label: name.clone(),
                            suffix,
                            description: None,
                            source: SuggestionSource::Catalog,
                        },
                        MatchLadder::Fuzzy,
                        Some(score),
                    ));
                }
            }
        }
    }
    ladder_order(staged)
}

/// The top-level spec a command name resolves to (rich-input
/// RI-7): its hint pair, `None` when no spec carries the name.
pub(crate) fn spec_hint(table: &[SpecCommand], command: &str) -> Option<(String, Option<String>)> {
    table
        .iter()
        .find(|spec| spec.carries_name(command))
        .map(SpecCommand::hint_pair)
}

/// The menu's row budget's ceiling (suggest-menu spec, OQ-2, locked):
/// eight rows — Warp/VS Code show ~10; eight fits the drop-down's
/// short surface. Read by the budget function alone
/// ([`menu_visible_rows`]) and the pins; the window itself follows
/// the pane (suggest-overlay SO-10).
pub const MENU_VISIBLE_ROWS: usize = 8;

/// One menu row's height under the density switch (suggest-overlay
/// SO-10): comfortable carries the description on its own line under
/// the label (two text lines and a quarter cell of padding), compact
/// one line and the same padding. Every vertical size is a fraction
/// of the cell height, so the whole menu doubles when the cell does.
#[must_use]
pub fn menu_row_height(cell_h: f32, compact: bool) -> f32 {
    cell_h * if compact { 1.25 } else { 2.25 }
}

/// The argument hint line's height over the panel (suggest-overlay
/// SO-10): one text line and the padding, a compact row's own.
#[must_use]
pub fn menu_hint_height(cell_h: f32) -> f32 {
    menu_row_height(cell_h, true)
}

/// How many rows the menu may show (suggest-overlay SO-10): at most
/// [`MENU_VISIBLE_ROWS`], never past about half the pane once the
/// hint line is paid for, and never below one — a pane too short for
/// a whole row still lists one.
#[must_use]
pub fn menu_visible_rows(pane_h: f32, row_h: f32, hint_h: f32) -> usize {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the budget's ceiling is eight: exact in f32"
    )]
    let ceiling = MENU_VISIBLE_ROWS as f32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "floored and clamped into the budget's 1..=8 range before the cast"
    )]
    let fitting = ((pane_h / 2. - hint_h) / row_h).floor().clamp(1., ceiling) as usize;
    fitting
}

/// One menu-scoped press (suggest-menu spec): the widget's scoped
/// routing maps the keys the menu claims while open onto these —
/// Up/Down navigate, Enter accepts — and every press it does not
/// claim arrives as [`MenuKey::Other`], whose transition closes the
/// menu before the press flows on through the normal handler. Tab is
/// none of these: its press is [`tab_fill`]'s decision, letters typed
/// or the shell's own key, and never a step of the highlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Accept,
    Other,
}

/// One menu-scoped press's outcome (suggest-parity spec): the
/// model's whole answer, replacing the bare `Option<String>` —
/// nothing happened, the exact bytes an accept or fill writes, or
/// the equal-line Execute: close, write nothing, the caller
/// forwards the Enter bytes through the normal handler so the
/// command runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MenuOutcome {
    /// Navigation, a close, or a press on a closed menu: nothing to
    /// write, nothing to forward.
    Noop,
    /// The exact escaped bytes `Terminal::input_no_scroll` writes —
    /// the accept funnel's shape, unchanged.
    Accepted {
        /// The suffix the typed line gains.
        suffix: String,
    },
    /// The typed line already equals the selection (Warp's
    /// two-stage Enter): the menu closed, nothing was written, and
    /// the Enter bytes must reach the shell through the normal
    /// handler.
    Execute,
}

/// One row's fill continuation against the current line
/// (suggest-parity spec, the owner's 2026-11-24 reports): the bytes
/// the row can still append at the cursor, derived per press, because
/// the menu's rows may predate the line's edits. The anchor is the
/// tier's own: a history label carries the whole typed segment; a
/// path label is the bare listing entry, anchored at the token's
/// final component (empty for the bare `~` root, and only while the
/// token is path-shaped); the remaining tiers' labels begin with the
/// trailing word (the catalog's command word, the walker's partial,
/// the generator's token, the env name). `None` is a row that does
/// not extend the line: it contributes nothing. A history row never
/// rides the token: the token is the line's prefix only while the
/// segment is one word long, and slicing past it on a multi-word line
/// re-inserts bytes already typed.
#[must_use]
pub fn fill_continuation<'a>(row: &'a MenuCandidate, typed: &str, token: &str) -> Option<&'a str> {
    let anchor = match row.source {
        SuggestionSource::History => typed,
        SuggestionSource::Path if is_path_shaped(token) => match token.rfind('/') {
            Some(idx) => &token[idx + 1..],
            None => "",
        },
        _ => token,
    };
    row.label.strip_prefix(anchor)
}

/// Tab's decision over the rows that answer the typed segment
/// (the owner's 2026-11-29 ruling: `DropTerm` types at once, or steps
/// aside): the longest common prefix of the rows' continuations
/// against the typed segment ([`fill_continuation`]), case-sensitively
/// — the same letters bash's own Tab would type over the same
/// candidates. A non-empty prefix is the fill, one row standing
/// closing the menu; anything else is nothing to type, and the press
/// is the shell's own Tab. Pure over the rows the engine exposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabFill {
    /// The text beyond what the typed line already holds, and
    /// whether the menu closes after it (one row left standing).
    Insert {
        /// What the line gains.
        beyond: String,
        /// Whether one row alone stands under the filled word.
        close: bool,
    },
    /// Nothing to type: no common extension, or no row the line can
    /// extend. The press is the shell's, never a dead one spent on
    /// the menu's own highlight (the arrows move that).
    Yield,
}

/// Tab's fill-else-yield over the rows ([`TabFill`]). A row with no
/// continuation drops out; a line-equal row's empty continuation
/// stays in and poisons the common prefix, so Tab over an
/// already-filled line is the shell's rather than a re-insert.
#[must_use]
pub fn tab_fill(rows: &[MenuCandidate], typed: &str) -> TabFill {
    let token = trailing_token(typed);
    let continuations: Vec<&str> = rows
        .iter()
        .filter_map(|row| fill_continuation(row, typed, token))
        .collect();
    let Some((first, rest)) = continuations.split_first() else {
        return TabFill::Yield;
    };
    let lcp = rest.iter().fold(*first, |common, continuation| {
        shared_prefix(common, continuation)
    });
    if lcp.is_empty() {
        return TabFill::Yield;
    }
    TabFill::Insert {
        beyond: lcp.to_string(),
        close: continuations.len() == 1,
    }
}

/// The completion menu's state (suggest-menu spec): the open fact,
/// the displayed rows, the selected index, and the scroll offset —
/// pure transitions over [`MenuCandidate`] lists, never the grid,
/// the PTY, or the clock. Invariant: open implies non-empty rows
/// (an empty collection declines to open; a filter that empties the
/// set closes), so a closed menu is always a spent one.
#[derive(Debug, Default)]
pub(crate) struct MenuState {
    open: bool,
    rows: Vec<MenuCandidate>,
    selected: usize,
    scroll: usize,
}

impl MenuState {
    /// A closed, spent menu — the state a fresh terminal carries.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Whether the menu shows.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// The displayed rows, in display order.
    pub(crate) fn rows(&self) -> &[MenuCandidate] {
        &self.rows
    }

    /// The selected row's index into [`Self::rows`].
    pub(crate) fn selected(&self) -> usize {
        self.selected
    }

    /// The first visible row's index — the scroll offset the
    /// renderer's window starts at.
    pub(crate) fn scroll(&self) -> usize {
        self.scroll
    }

    /// Opens over the merged collection (the record's ruled
    /// contents): the collection's own source order — the seat's
    /// scope above history ([`menu_source_rank`]) — is the display
    /// order, the selection at the top, no re-ranking here. An empty
    /// collection declines to open and answers `false`: no
    /// candidates, no menu. Returns whether the menu is open.
    pub(crate) fn open(&mut self, rows: Vec<MenuCandidate>) -> bool {
        if rows.is_empty() {
            self.close();
            return false;
        }
        self.rows = rows;
        self.selected = 0;
        self.scroll = 0;
        self.open = true;
        true
    }

    /// Closes and spends the menu — the transition for Escape,
    /// Ctrl+Space's toggle, and any press the menu does not claim.
    pub(crate) fn close(&mut self) {
        self.open = false;
        self.rows.clear();
        self.selected = 0;
        self.scroll = 0;
    }

    /// Re-ranks the displayed rows under a filter query — Warp's
    /// pinned policy via [`filter_rank`]: prefix hits above
    /// subsequence hits, contiguity-aware, ties in provenance
    /// order. The selection and scroll reset to the top; a query
    /// nothing matches closes the menu (an open menu with no rows
    /// is a state the machine refuses).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "no caller yet by ruling: the auto-popup re-collects fresh prefix sets per keystroke, so the fuzzy re-rank stays a pinned model primitive for the surface that wants it"
        )
    )]
    pub(crate) fn filter(&mut self, query: &str) {
        self.rows = filter_rank(query, std::mem::take(&mut self.rows));
        if self.rows.is_empty() {
            self.close();
            return;
        }
        self.selected = 0;
        self.scroll = 0;
    }

    /// One menu-scoped press's transition: navigate, accept, or
    /// close on any other key. `typed` is the line's typed segment —
    /// the anchor-stripped before-cursor text — which the Enter
    /// equality reads. `visible_rows` is the pane's row budget, the
    /// window the scroll follows. A closed menu answers
    /// [`MenuOutcome::Noop`] to everything and stays closed.
    pub(crate) fn press(&mut self, key: MenuKey, typed: &str, visible_rows: usize) -> MenuOutcome {
        if !self.open {
            return MenuOutcome::Noop;
        }
        match key {
            MenuKey::Up => {
                self.move_up(visible_rows);
                MenuOutcome::Noop
            }
            MenuKey::Down => {
                self.move_down(visible_rows);
                MenuOutcome::Noop
            }
            MenuKey::Accept => {
                if self.selected_equals(typed) {
                    self.close();
                    MenuOutcome::Execute
                } else {
                    self.accept()
                }
            }
            MenuKey::Other => {
                self.close();
                MenuOutcome::Noop
            }
        }
    }

    /// Whether the typed line already equals the selected row's
    /// label — Warp's two-stage Enter's stage check, the
    /// directory-slash rule tolerated (`dir` against a selected
    /// `dir/` is equal too). `pub(crate)` so the engine can answer
    /// the routing layer's pre-check without reaching into the rows.
    pub(crate) fn selected_equals(&self, typed: &str) -> bool {
        let Some(row) = self.rows.get(self.selected) else {
            return false;
        };
        let label = row.label.as_str();
        typed == label || label.strip_suffix('/') == Some(typed)
    }

    /// Takes the selected row's suffix and closes: the exact string
    /// `Terminal::input_no_scroll` writes — the label, the
    /// description, the provenance never reach the PTY.
    fn accept(&mut self) -> MenuOutcome {
        let suffix = self
            .rows
            .get(self.selected)
            .map(|row| with_trailing_space(row.suffix.clone()))
            .unwrap_or_default();
        self.close();
        MenuOutcome::Accepted { suffix }
    }

    /// Moves the selection up one row, wrapping from the first to
    /// the last (Warp's `cycle = true`, suggest-parity spec), the
    /// scroll window following so the selection stays visible inside
    /// the `visible_rows` the pane affords. An empty menu declines.
    fn move_up(&mut self, visible_rows: usize) {
        if self.rows.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.rows.len() - 1
        } else {
            self.selected - 1
        };
        self.follow_scroll(visible_rows);
    }

    /// Moves the selection down one row, wrapping from the last to
    /// the first (Warp's `cycle = true`, suggest-parity spec), the
    /// scroll window following so the selection stays visible inside
    /// the `visible_rows` the pane affords. An empty menu declines.
    fn move_down(&mut self, visible_rows: usize) {
        if self.rows.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.rows.len();
        self.follow_scroll(visible_rows);
    }

    /// Keeps the selected row inside the visible window after a
    /// move: scrolled past the top edge pulls the window up, past
    /// the bottom edge pushes it down. The window is the pane's row
    /// budget (suggest-overlay SO-10); a zero budget is read as one,
    /// the floor the budget function itself keeps.
    fn follow_scroll(&mut self, visible_rows: usize) {
        let visible_rows = visible_rows.max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + visible_rows {
            self.scroll = self.selected + 1 - visible_rows;
        }
    }
}

/// One label's verdict under the menu's fuzzy filter: the tier, and
/// within the subsequence tier the contiguity facts
/// [`filter_rank`]'s sort key orders by — longer contiguous runs
/// first (via [`std::cmp::Reverse`]), then earlier first matches.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum MatchTier {
    /// The label starts with the query, case-insensitively — the
    /// vacuous hit when the query is empty, which keeps every row.
    Prefix,
    /// The query's characters appear in the label in order:
    /// `run` the longest contiguous run of query characters the
    /// greedy walk matched adjacently, `first` the first match's
    /// position.
    Subsequence { run: usize, first: usize },
}

/// The menu's fuzzy filter and ranker (suggest-menu spec; Warp's
/// pinned policy, `matchers.rs`): case-insensitive prefix hits
/// first, then subsequence hits — engaged only when the query
/// carries at least one alphanumeric character (Warp's own gate:
/// fuzzy matches on punctuation produce poor results) —
/// contiguity-aware (a longer contiguous matched run outranks a
/// scattered one), earlier matches outranking later. Hand-rolled,
/// zero dependencies; a stable sort, so every tie falls back to the
/// collection's provenance order. Rows that match nothing drop.
fn filter_rank(query: &str, rows: Vec<MenuCandidate>) -> Vec<MenuCandidate> {
    let sort_key = |tier: &MatchTier| match tier {
        MatchTier::Prefix => (0, std::cmp::Reverse(0), 0),
        MatchTier::Subsequence { run, first } => (1, std::cmp::Reverse(*run), *first),
    };
    let mut ranked: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match_tier(query, &row.label).map(|tier| (row, tier)))
        .collect();
    ranked.sort_by_key(|(_, tier)| sort_key(tier));
    ranked.into_iter().map(|(row, _)| row).collect()
}

/// One query's verdict against one label, case-insensitively — the
/// filter's match half; `None` drops the row. The subsequence walk
/// is greedy left-to-right (the fzf-family approximation):
/// contiguity is measured on the greedy match, which is
/// deterministic and exact for the short menu labels it serves.
fn match_tier(query: &str, label: &str) -> Option<MatchTier> {
    let query: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let label: Vec<char> = label.chars().flat_map(char::to_lowercase).collect();
    if query.is_empty() || label.starts_with(&query[..]) {
        return Some(MatchTier::Prefix);
    }
    // Warp's own gate: the subsequence fallback exists only for a
    // query with at least one alphanumeric.
    if !query.iter().copied().any(char::is_alphanumeric) {
        return None;
    }
    let mut query_idx = 0;
    let mut first = None;
    let mut run = 0;
    let mut best_run = 0;
    for (idx, c) in label.iter().enumerate() {
        if query_idx < query.len() && *c == query[query_idx] {
            first.get_or_insert(idx);
            run += 1;
            best_run = best_run.max(run);
            query_idx += 1;
        } else {
            run = 0;
        }
    }
    (query_idx == query.len()).then(|| MatchTier::Subsequence {
        run: best_run,
        first: first.unwrap_or(0),
    })
}
