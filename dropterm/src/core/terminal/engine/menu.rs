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

//! The engine's side of suggestions: the overlay gates, the menu methods, the ghost tint.

use super::{
    AcceptKind, Color, Column, Dimensions, Duration, Flags, InputMode, Instant, NamedColor, Path,
    PromptZone, Terminal, buffer::convert_color, suggest,
};

/// The prompt truth the gates read (rich-input spec): the shell's
/// own mark first, and otherwise the grid read's verdict — an
/// adopted suggest anchor is a prompt the grid can see.
pub(super) fn prompt_detection(zone: PromptZone, anchored: bool) -> suggest::PromptDetection {
    match zone {
        PromptZone::InPrompt => suggest::PromptDetection::Live,
        PromptZone::InCommand | PromptZone::Unfed => {
            if anchored {
                suggest::PromptDetection::Live
            } else {
                suggest::PromptDetection::Unsure
            }
        }
    }
}

/// The live-prompt gates over facts the caller already read
/// (rich-input spec, RI-3). [`Terminal::overlay_gates`] gathers them
/// itself; `update()` needs the live answer while it holds the host
/// buffer's mutable borrow, where the builder's own reads are out of
/// reach.
pub(super) fn gates_over(
    focused: bool,
    foreground_child: bool,
    at_bottom: bool,
    prompt_detection: suggest::PromptDetection,
) -> suggest::OverlayGates {
    suggest::OverlayGates {
        focused,
        no_foreground_child: !foreground_child,
        at_bottom,
        prompt_detection,
    }
}

impl Terminal {
    /// The live-prompt gates (rich-input spec, RI-3; the overlay
    /// lane's from suggest-overlay SO-7): the same facts the ghost
    /// lane reads — focus, a fresh foreground check, the viewport at
    /// the bottom of the scrollback — plus the prompt truth: the
    /// shell's own mark first (shell-integration spec — zone `InPrompt`
    /// is `Live` with no grid-read at all, the OQ-4 narrowing), and
    /// otherwise the grid-read's verdict unchanged — an adopted
    /// suggest anchor is a prompt the grid can see (`Live`); none yet
    /// is `Unsure`, and unsure hides (OQ-4).
    pub fn overlay_gates(&self) -> suggest::OverlayGates {
        // The viewport gate is the scrollback's, not the cursor row's
        // (the 2026-10-24 fresh-terminal ruling, the ghost lane's
        // own): a new tab's first prompt — and every prompt after a
        // `clear` — sits at the top of an unfinished screen with the
        // viewport at the bottom of its (short) history. Reading the
        // bottom row there stands the overlays aside at exactly the
        // prompt a fresh tab opens on.
        let at_bottom = self.term.lock().grid().display_offset() == 0;
        gates_over(
            self.is_focused,
            self.foreground_child_running(),
            at_bottom,
            prompt_detection(self.prompt_zone, self.suggest.anchored()),
        )
    }

    /// The overlay lane's one predicate (suggest-overlay spec): rich
    /// mode and the four live-prompt gates, the paint, the key
    /// routing, and the update's close all asking it, so a menu state
    /// left open behind a running program is never consulted.
    /// `native` is never live, whatever the gates say.
    pub fn overlays_live(&self) -> bool {
        self.input_mode == InputMode::Rich && suggest::overlays_live(&self.overlay_gates())
    }

    /// Writes the showing suggestion's suffix into the PTY (autosuggest
    /// spec) — the exact funnel every keystroke takes, raw bytes, no
    /// bracketed-paste wrapping: typed characters, not a paste.
    /// [`AcceptKind::Full`] sends the whole suffix,
    /// [`AcceptKind::Word`] one fish-shaped forward word (the
    /// remainder re-suggests after the echo settles). With nothing
    /// showing, nothing is written.
    pub fn accept_suggestion(&mut self, kind: AcceptKind) {
        let Some(suffix) = self.suggest.take_suffix() else {
            return;
        };
        let bytes = match kind {
            AcceptKind::Full => suffix,
            AcceptKind::Word => suggest::split_word(&suffix).0.to_string(),
        };
        if !bytes.is_empty() {
            self.input_no_scroll(bytes.into_bytes());
        }
    }

    /// The showing's clipped display (autosuggest + ghost-fit specs), or `None`; an
    /// empty visible draws nothing while the showing still accepts.
    pub fn suggestion(&self) -> Option<&str> {
        Some(&self.suggest.showing()?.visible)
    }

    /// The full suffix an accept key writes, before the pane clips it to its columns.
    pub fn suggestion_suffix(&self) -> Option<&str> {
        Some(&self.suggest.showing()?.suffix)
    }

    /// Darkens a showing ghost until the line changes — Escape's
    /// ghost half (the owner's 2026-11-30 ruling), the accept's twin:
    /// nothing is written, the latch holds the cursor line scraped at
    /// key-press frequency (the carve [`Self::menu_press`] reads), and
    /// the same-typed updates keep the ghost dark. Returns whether a
    /// ghost showed; with nothing showing the press is no one's.
    pub fn dismiss_suggestion(&mut self) -> bool {
        let (before_cursor, ..) = self.scrape_cursor_line();
        self.suggest.dismiss(&before_cursor)
    }

    /// The completion menu's open attempt (suggest-menu spec, the
    /// soft trigger): the ghost's own eligibility chain minus its
    /// single-choice display gates, a fresh observation, and the
    /// merged providers' full candidate sets. `false` is the
    /// decline — ineligible, no candidate answered, or no row with
    /// anything to insert — and the caller forwards the chord to the
    /// shell verbatim. The floor is the auto-popup's own qualifying
    /// one (the owner's 2026-11-29 ruling: a Tab the menu cannot
    /// complete anything on is the shell's, which completes or lists
    /// while the user types on): a loosely matched row (the ladder's
    /// ci and fuzzy rungs), a line a row merely equals, and the
    /// loading row alone each list in an open menu but never open
    /// one — a menu opened on them gave Tab nothing but a cycle, and
    /// the shell's completion never saw the press.
    pub fn menu_open(&mut self) -> bool {
        self.menu_auto_opened = false;
        // The generators' ruled trigger (suggest-generators spec):
        // the menu's open moment revalidates the tab's cwd — stale
        // serves in the rows this open collects, the fresh sets
        // landing for the updates that follow.
        self.generator
            .revalidate(self.working_directory().as_deref());
        let rows = self.menu_candidates();
        if !rows.iter().any(|row| !row.suffix.is_empty()) {
            self.menu.close();
            return false;
        }
        self.menu.open(rows)
    }

    /// Test seam only: open the menu over given rows, whatever the
    /// screen says. The paint's pins stage a showing menu without a
    /// typed line; the runtime's openers are [`Self::menu_open`] and
    /// the auto-popup.
    pub fn stage_menu(&mut self, rows: Vec<suggest::MenuCandidate>) {
        self.menu_auto_opened = false;
        self.menu.open(rows);
    }

    /// Whether the completion menu shows.
    pub fn menu_is_open(&self) -> bool {
        self.menu.is_open()
    }

    /// The menu's displayed rows (suggest-menu spec) — the
    /// renderer's input, in display order.
    pub fn menu_rows(&self) -> &[suggest::MenuCandidate] {
        self.menu.rows()
    }

    /// The menu's selected row index (suggest-menu spec) — the
    /// renderer's highlight.
    pub fn menu_selected(&self) -> usize {
        self.menu.selected()
    }

    /// The menu's scroll offset (suggest-menu spec) — the renderer's
    /// visible window starts here.
    pub fn menu_scroll(&self) -> usize {
        self.menu.scroll()
    }

    /// Closes the menu: Escape, the chord's toggle, any press the
    /// menu does not claim, and the lifecycle moments (resize,
    /// focus loss, scroll-away) the renderer's contract names.
    pub fn menu_close(&mut self) {
        self.menu.close();
    }

    /// One Ctrl+Space press against the pane's list (owner ruling
    /// 2026-11-29): showing, it closes and the press is `DropTerm`'s;
    /// closed, it is the opener's own collection ([`Self::menu_open`]),
    /// and a declined open leaves the press the shell's. Returns whether
    /// the press is `DropTerm`'s; a consumed press writes nothing either way.
    pub fn menu_toggle(&mut self) -> bool {
        if self.menu.is_open() {
            self.menu_close();
            return true;
        }
        self.menu_open()
    }

    /// One menu-scoped press (suggest-menu spec): the pure
    /// transition, with an accept's suffix written straight through
    /// the one funnel — typed characters via
    /// `input_no_scroll`, never a paste. The typed segment the Tab
    /// fill and the Enter equality read is scraped at key-press
    /// frequency (never per frame), the same carve
    /// [`Self::menu_candidates`] performs; an equal line's Execute
    /// writes nothing — the caller forwards the Enter bytes through
    /// the normal handler.
    pub fn menu_press(&mut self, key: suggest::MenuKey) {
        let typed = {
            let (before_cursor, ..) = self.scrape_cursor_line();
            self.suggest
                .typed_segment(&before_cursor)
                .unwrap_or_default()
                .to_owned()
        };
        let visible_rows = self.menu_visible_rows();
        match self.menu.press(key, &typed, visible_rows) {
            suggest::MenuOutcome::Accepted { suffix } if !suffix.is_empty() => {
                // The write's echo will read as a typed change — arm
                // the one-shot suppression (suggest-parity spec).
                self.menu_accept_echo = true;
                self.input_no_scroll(suffix.into_bytes());
            }
            _ => {}
        }
    }

    /// The argument hint line the menu carries (suggest-overlay
    /// SO-10): `None` while the toggle is off, nothing is typed, or
    /// no spec carries the typed command word. The capture paints
    /// it, the row budget pays for it.
    pub fn menu_hint_line(&self) -> Option<(String, Option<String>)> {
        self.input_argument_hint
            .then(|| {
                self.typed_text()
                    .split_whitespace()
                    .next()
                    .and_then(|command| self.menu_hint(command))
            })
            .flatten()
    }

    /// The menu's row budget for the pane as it stands
    /// (suggest-overlay SO-10): the screen's rows by the cell height
    /// are the pane, the density makes the row, the hint line is
    /// paid for first ([`suggest::menu_visible_rows`]). The scroll
    /// window and the pane's own window both read it, so a resize
    /// moves the menu's budget with the grid.
    pub fn menu_visible_rows(&self) -> usize {
        let cell_h = self.size().cell_height;
        let screen_rows = self.term.lock().grid().screen_lines();
        #[expect(
            clippy::cast_precision_loss,
            reason = "screen rows are far below f32's mantissa: exact"
        )]
        let pane_h = cell_h * screen_rows as f32;
        let hint_h = if self.menu_hint_line().is_some() {
            suggest::menu_hint_height(cell_h)
        } else {
            0.
        };
        suggest::menu_visible_rows(
            pane_h,
            suggest::menu_row_height(cell_h, self.input_compact_rows),
            hint_h,
        )
    }

    /// The typed text before the cursor on the screen's line, the
    /// adopted anchor stripped (suggest-overlay spec): the text the
    /// pane's overlays read, the same carve [`Self::menu_press`]
    /// presses with. Empty at a bare prompt and on a line that left
    /// the anchor.
    pub fn typed_text(&self) -> String {
        let (before_cursor, ..) = self.scrape_cursor_line();
        self.suggest
            .typed_segment(&before_cursor)
            .unwrap_or_default()
            .to_string()
    }

    /// Whether the typed line already equals the menu's selected
    /// row's label (suggest-parity spec): the two-stage Enter's
    /// pre-check, the same carve [`Self::menu_press`] presses with —
    /// the routing layer consults it before a bare Enter so the
    /// equal line's bytes flow through the normal handler and run
    /// the command.
    pub fn menu_selected_equals(&self) -> bool {
        let (before_cursor, ..) = self.scrape_cursor_line();
        let Some(typed) = self.suggest.typed_segment(&before_cursor) else {
            return false;
        };
        self.menu.selected_equals(typed)
    }

    /// One Tab press against the pane's line (the owner's 2026-11-29
    /// ruling: `DropTerm` types at once, or steps aside). With the menu
    /// closed the press is the opener's own collection, a fresh one
    /// with the generators revalidated ([`Self::menu_open`]); with
    /// nothing to insert, or nothing every extending row shares, the
    /// press is the shell's own Tab, which completes its own way or
    /// lists — the menu stands closed and the caller forwards the
    /// bytes, so the key is never a dead one spent on the highlight.
    /// Otherwise the fill goes through [`Self::input_no_scroll`]:
    /// [`suggest::tab_fill`]'s longest common prefix of the rows'
    /// continuations (each tier anchored at its own label,
    /// [`suggest::fill_continuation`]) — typed characters, never a
    /// paste — the letters bash's own Tab would type. One row standing
    /// closes the menu and the insert gains its trailing space; with
    /// rows left standing the rows re-collect in place over the
    /// extended line, the one the shell is about to echo (OQ-2), so
    /// the menu never waits on the echo's timing, and the list shows
    /// what remains. Every fill arms the echo one-shot: the write's
    /// echo reads as a typed change, and it must neither re-collect a
    /// second time nor re-open a menu the fill closed. Returns
    /// whether `DropTerm` typed (the press consumed); a yielded press
    /// writes nothing.
    pub fn menu_tab(&mut self) -> bool {
        if !self.menu.is_open() && !self.menu_open() {
            return false;
        }
        let (before_cursor, ..) = self.scrape_cursor_line();
        let segment = self
            .suggest
            .typed_segment(&before_cursor)
            .unwrap_or_default()
            .to_string();
        match suggest::tab_fill(self.menu.rows(), &segment) {
            suggest::TabFill::Insert { beyond, close } => {
                self.menu_accept_echo = true;
                let typed = if close {
                    suggest::with_trailing_space(beyond.clone())
                } else {
                    beyond.clone()
                };
                self.input_no_scroll(typed.into_bytes());
                if close {
                    self.menu.close();
                    return true;
                }
                let extended_line = format!("{before_cursor}{beyond}");
                let extended = format!("{segment}{beyond}");
                let rows = self.menu_candidates_over(&extended, &extended_line, true);
                if rows.iter().any(|row| !row.suffix.is_empty()) {
                    self.menu.open(rows);
                } else {
                    self.menu.close();
                }
                true
            }
            suggest::TabFill::Yield => {
                self.menu.close();
                false
            }
        }
    }

    /// The argument hint line's content (rich-input RI-7): the
    /// command's canonical name and its corpus description, `None`
    /// when no spec carries the name.
    pub fn menu_hint(&self, command: &str) -> Option<(String, Option<String>)> {
        suggest::spec_hint(&self.autosuggestions_specs_table, command)
    }

    /// The candidate collection over given line facts
    /// (suggest-overlay spec): the one collector the opener and the
    /// re-collect both read. `typed` is the typed segment the rows
    /// answer, `before_cursor` the line it was carved from (the
    /// opener's is scraped off the screen, a fill's is the line the
    /// shell is about to echo). While the completion files still
    /// load on a background thread the menu leads with an honest
    /// "wait" row (async-completions); history, path, catalog and
    /// generator rows answer normally.
    fn menu_candidates_over(
        &mut self,
        typed: &str,
        before_cursor: &str,
        after_blank: bool,
    ) -> Vec<suggest::MenuCandidate> {
        let paths_eligible = self.paths_eligible();
        let working_directory = self.working_directory();
        let generator_sets = self.generator.sets_for(working_directory.as_deref());
        let path_listing = self.path_cache.listing_for(
            self.autosuggestions_paths_enabled && paths_eligible,
            suggest::path_token(Some(typed)),
            self.spawn_home.as_deref(),
            working_directory.as_deref(),
        );
        let columns = self.term.lock().grid().columns();
        let observation = suggest::Observation {
            enabled: self.autosuggestions_enabled,
            paths_eligible,
            paths_enabled: self.autosuggestions_paths_enabled,
            path_listing,
            commands_enabled: self.autosuggestions_commands_enabled,
            specs_enabled: self.autosuggestions_specs_enabled,
            aliases: &self.autosuggestions_aliases,
            specs_table: &self.autosuggestions_specs_table,
            command_catalog: &self.command_catalog,
            generator_candidates: generator_sets.as_ref().map(|sets| suggest::GeneratorSets {
                branches: &sets.branches,
                tags: &sets.tags,
                files: &sets.files,
            }),
            focused: self.is_focused,
            foreground_child: false,
            display_offset: 0,
            cursor_on_bottom_row: false,
            columns,
            cursor_column: before_cursor.chars().count(),
            before_cursor,
            after_cursor_blank: after_blank,
            fresh_prompt: false,
            delay_ms: self.autosuggestions_delay_ms,
            typed_idle_ms: 0,
            working_cwd: working_directory.as_deref().and_then(Path::to_str),
            history_context: self.autosuggestions_history_context,
            menu_fuzzy: self.autosuggestions_menu_fuzzy,
            env_names: &self.spawn_env_names,
        };
        let mut rows = suggest::candidates(typed, &self.suggest, &observation);
        if self.autosuggestions_specs_loading {
            rows.insert(0, suggest::loading_candidate());
        }
        rows
    }

    /// The cursor line's reduced facts (suggest-menu spec): the
    /// before-cursor text (wide spacers skipped, tabs flattened,
    /// zero-width runs carried), the after-cursor blank fact, the
    /// display offset, and the geometry — one scrape under the term
    /// lock, the shape [`Self::menu_candidates`] and the menu
    /// presses both read at key-press frequency.
    pub(super) fn scrape_cursor_line(&self) -> (String, bool, usize, usize, usize) {
        let term = self.term.lock();
        let grid = term.grid();
        let cursor = grid.cursor.point;
        let columns = grid.columns();
        let row = &grid[cursor.line];
        let mut before_cursor = String::new();
        let mut after_cursor_blank = true;
        for column in 0..columns {
            let cell = &row[Column(column)];
            if Column(column) < cursor.column {
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                before_cursor.push(match cell.c {
                    '\t' => ' ',
                    c => c,
                });
                if let Some(zerowidth) = cell.zerowidth() {
                    for &c in zerowidth {
                        before_cursor.push(c);
                    }
                }
            } else {
                let blank = cell.c == ' '
                    && !cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    && cell.zerowidth().is_none();
                if !blank {
                    after_cursor_blank = false;
                }
            }
        }
        (
            before_cursor,
            after_cursor_blank,
            grid.display_offset(),
            columns,
            cursor.column.0,
        )
    }

    /// The menu's candidate collection (suggest-menu spec): the
    /// opener's rows, the cursor line scraped off the screen and read
    /// through [`Self::menu_candidates_over`] — a second scrape at
    /// key-press frequency (never per frame), so the ghost's own path
    /// stays untouched. Ineligible is the empty set: the opener's
    /// decline.
    fn menu_candidates(&mut self) -> Vec<suggest::MenuCandidate> {
        if !self.autosuggestions_menu_enabled || !self.autosuggestions_enabled || !self.is_focused {
            return Vec::new();
        }
        if self.foreground_child_running() {
            return Vec::new();
        }
        let (before_cursor, after_cursor_blank, display_offset, ..) = self.scrape_cursor_line();
        if display_offset != 0 {
            return Vec::new();
        }
        // The anchor carve doubles as two of the ghost's guards:
        // `None` is unanchored or a line that left the anchor.
        let Some(typed) = self.suggest.typed_segment(&before_cursor) else {
            return Vec::new();
        };
        if typed.is_empty() {
            return Vec::new();
        }
        self.menu_candidates_over(typed, &before_cursor, after_cursor_blank)
    }

    /// The active reveal deadline (suggest-delay spec): the instant
    /// a withheld suggestion may show — the typed segment's last
    /// change plus the resolved delay. `None` when nothing waits (no
    /// qualifying candidate is withheld) or the delay is zero
    /// (nothing is ever withheld). The app sleeps until this instant
    /// and then drives one update, so the ghost appears at the pause
    /// with no new keystroke.
    pub fn suggest_reveal_deadline(&self) -> Option<Instant> {
        if !self.suggest.withheld() || self.autosuggestions_delay_ms == 0 {
            return None;
        }
        Some(
            self.suggest_typed_at + Duration::from_millis(u64::from(self.autosuggestions_delay_ms)),
        )
    }

    /// The ghost tint (autosuggest spec, OQ-2): the scheme's fg→bg
    /// blend, stored at construction and every `set_config`.
    pub fn ghost_color(&self) -> cosmic_text::Color {
        self.ghost_color
    }

    /// The scheme's foreground as a cosmic-text color
    /// (suggest-menu spec): the completion menu's row text — the
    /// live terminal scheme's own fg, the same conversion the
    /// default attrs ride, never a palette index.
    pub fn foreground_color(&self) -> cosmic_text::Color {
        convert_color(&self.colors, Color::Named(NamedColor::Foreground))
    }
}
