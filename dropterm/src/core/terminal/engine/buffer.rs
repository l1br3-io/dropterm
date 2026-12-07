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

//! The cosmic-text buffer: cell metadata, color conversion, the rebuild on update and on a config change.

use super::{
    ASDBG_LAST, AtomicU32, Attrs, AttrsList, BufferLine, CacheKeyFlags, Color, Colors, Column,
    CursorShape, Dimensions, Family, Flags, HintPostProcessor, InputMode, Instant, LineEnding,
    LinkMatch, Match, NamedColor, Ordering, Path, Point, ProgramState, Rgb, Shaping, Size,
    TermDamage, Terminal, TerminalOptions, Weight, color, gates_over, grid_range_text, mem,
    prompt_detection, resolve_overlaps, save_history_store_commit, suggest,
    visible_regex_match_iter,
};

/// Minimum contrast between a fixed cursor color and the cell's background.
/// Duplicated from alacritty
pub const MIN_CURSOR_CONTRAST: f64 = 1.5;

fn as_bright(mut color: Color) -> Color {
    if let Color::Named(named) = color {
        color = Color::Named(named.to_bright());
    }
    color
}

fn as_dim(mut color: Color) -> Color {
    if let Color::Named(named) = color {
        color = Color::Named(named.to_dim());
    }
    color
}

/// The terminal pane's effective background color, packed RGBA.
/// Written by the app when the theme applies; read as the fallback
/// for an unset scheme background and by the chrome strips (grab bar,
/// tab bar) to match the pane.
pub static WINDOW_BG_COLOR: AtomicU32 = AtomicU32::new(0xFF00_0000);

pub(super) fn convert_color(colors: &Colors, color: Color) -> cosmic_text::Color {
    let rgb = match color {
        Color::Named(named_color) => {
            if let Some(rgb) = colors[named_color] {
                rgb
            } else if named_color == NamedColor::Background {
                // Allow using an unset background
                return cosmic_text::Color(WINDOW_BG_COLOR.load(Ordering::SeqCst));
            } else {
                log::warn!("missing named color {named_color:?}");
                Rgb::default()
            }
        }
        Color::Spec(rgb) => rgb,
        Color::Indexed(index) => {
            if let Some(rgb) = colors[index as usize] {
                rgb
            } else {
                log::warn!("missing indexed color {index}");
                Rgb::default()
            }
        }
    };
    cosmic_text::Color::rgb(rgb.r, rgb.g, rgb.b)
}

/// Per-cell rendering metadata (background, underline color, cell
/// flags), interned in the terminal's [`Terminal::metadata_set`] so
/// cosmic-text attrs can reference it by index.
#[derive(Debug, PartialEq, Eq, Hash, Clone)]
pub struct Metadata {
    pub bg: cosmic_text::Color,
    pub underline_color: cosmic_text::Color,
    pub flags: Flags,
}

impl Metadata {
    pub(super) fn new(bg: cosmic_text::Color, underline_color: cosmic_text::Color) -> Self {
        let flags = Flags::empty();
        Self {
            bg,
            underline_color,
            flags,
        }
    }

    fn with_underline_color(self, underline_color: cosmic_text::Color) -> Self {
        Self {
            underline_color,
            ..self
        }
    }

    fn with_flags(self, flags: Flags) -> Self {
        Self { flags, ..self }
    }
}

impl Terminal {
    /// Apply a new [`TerminalOptions`] and an already-resolved color scheme.
    ///
    /// Unlike cosmic-term's `set_config`, the caller (the app) picks the
    /// active theme's `Colors` up front (from
    /// [`crate::core::terminal::theme_source::by_name`]) rather than this method
    /// looking them up in a profile-keyed theme map.
    pub fn set_config(&mut self, options: &TerminalOptions, colors: &Colors) {
        let mut update_cell_size = false;
        let mut update = false;
        let zoom_adj = self.zoom_adj;
        if self.default_attrs.stretch != options.font_stretch {
            self.default_attrs = self.default_attrs.clone().stretch(options.font_stretch);
            update_cell_size = true;
        }

        if self.default_attrs.weight.0 != options.font_weight {
            self.default_attrs = self
                .default_attrs
                .clone()
                .weight(Weight(options.font_weight));
            update_cell_size = true;
        }

        if self.dim_font_weight.0 != options.dim_font_weight {
            self.dim_font_weight = Weight(options.dim_font_weight);
            update_cell_size = true;
        }

        if self.bold_font_weight.0 != options.bold_font_weight {
            self.bold_font_weight = Weight(options.bold_font_weight);
            update_cell_size = true;
        }

        if self.use_bright_bold != options.use_bright_bold {
            self.use_bright_bold = options.use_bright_bold;
            update_cell_size = true;
        }

        let metrics = options.metrics(zoom_adj);
        if self.host.metrics_differ(&metrics) {
            self.host.buffer_mut().set_metrics(metrics);
            update_cell_size = true;
        }

        {
            let mut changed = false;
            for i in 0..color::COUNT {
                if self.colors[i] != colors[i] {
                    self.colors[i] = colors[i];
                    changed = true;
                }
            }
            if changed {
                update = true;
            }
        }

        if self.autosuggestions_enabled != options.autosuggestions_enabled {
            self.autosuggestions_enabled = options.autosuggestions_enabled;
            update = true;
        }

        if self.input_mode != options.input_mode {
            // The mode truth: the switch flips live on this pass, because
            // the routing reads it at the next keystroke. A flip to native
            // spends a showing menu, because nothing paints it there and
            // its keys are the shell's.
            self.input_mode = options.input_mode;
            if self.input_mode == InputMode::Native {
                self.menu.close();
            }
            update = true;
        }

        if self.images_enabled != options.images_enabled {
            // The images kill switch: an off flip makes the 1337 arm inert
            // at the next arrival, nothing decodes, nothing places; an on
            // flip renders from the next sequence. Placed cells and stored
            // pixels stand either way (the grid is the bookkeeping, not the
            // toggle).
            self.images_enabled = options.images_enabled;
            update = true;
        }

        if self.autosuggestions_paths_enabled != options.autosuggestions_paths_enabled {
            self.autosuggestions_paths_enabled = options.autosuggestions_paths_enabled;
            update = true;
        }

        if self.autosuggestions_commands_enabled != options.autosuggestions_commands_enabled {
            self.autosuggestions_commands_enabled = options.autosuggestions_commands_enabled;
            update = true;
        }

        if self.autosuggestions_specs_enabled != options.autosuggestions_specs_enabled {
            self.autosuggestions_specs_enabled = options.autosuggestions_specs_enabled;
            update = true;
        }

        if self.autosuggestions_menu_enabled != options.autosuggestions_menu_enabled {
            self.autosuggestions_menu_enabled = options.autosuggestions_menu_enabled;
            // The live close: an off flip spends a showing menu the moment
            // the switch lands; an on flip only arms the chord (opens stay
            // press-driven).
            self.menu.close();
            update = true;
        }

        if self.autosuggestions_menu_auto != options.autosuggestions_menu_auto {
            self.autosuggestions_menu_auto = options.autosuggestions_menu_auto;
            update = true;
        }

        if self.input_compact_rows != options.input_compact_rows {
            self.input_compact_rows = options.input_compact_rows;
            update = true;
        }

        if self.input_argument_hint != options.input_argument_hint {
            self.input_argument_hint = options.input_argument_hint;
            update = true;
        }

        if self.autosuggestions_history_context != options.autosuggestions_history_context {
            self.autosuggestions_history_context = options.autosuggestions_history_context;
            update = true;
        }

        if self.autosuggestions_menu_fuzzy != options.autosuggestions_menu_fuzzy {
            self.autosuggestions_menu_fuzzy = options.autosuggestions_menu_fuzzy;
            update = true;
        }

        if self.autosuggestions_delay_ms != options.autosuggestions_delay_ms {
            self.autosuggestions_delay_ms = options.autosuggestions_delay_ms;
            update = true;
        }

        if self.autosuggestions_aliases != options.autosuggestions_aliases {
            // The alias map's live flip: one whole-map swap, so a declared,
            // edited, or removed alias applies at the next typed prefix,
            // the next observation borrowing the fresh table.
            self.autosuggestions_aliases
                .clone_from(&options.autosuggestions_aliases);
            update = true;
        }

        if self.link_rules_source != options.link_rules {
            // The link rules' live flip (link-rules spec): a list that
            // differs from the one compiled compiles again, a skipped
            // rule printing its line, and the next update's scan runs
            // the rules that stand.
            self.link_rules_source.clone_from(&options.link_rules);
            self.compile_link_rules();
            update = true;
        }

        if self.autosuggestions_specs_table != options.autosuggestions_specs_table
            || self.autosuggestions_specs_loading != options.autosuggestions_specs_loading
        {
            // The spec table's live flip: one whole-table swap, so an
            // edited, extended, or removed `completions.toml` applies at
            // the next typed prefix, the next observation borrowing the
            // fresh rows. The loading fact rides the same pass: the
            // background load's landing is the `false` that clears the
            // menu's loading row.
            self.autosuggestions_specs_table
                .clone_from(&options.autosuggestions_specs_table);
            self.autosuggestions_specs_loading = options.autosuggestions_specs_loading;
            update = true;
        }

        // The ghost tint recomputes from the (possibly just-copied)
        // scheme — three channel averages, cheaper than the diff that
        // guards them.
        self.ghost_color = suggest::ghost_color(&self.colors);

        // NOTE: this is done on every set_config because the changed boolean above does not capture
        // WINDOW_BG changes
        let default_colors_updated = self.update_default_colors();

        if update_cell_size {
            self.update_cell_size();
        } else if update || default_colors_updated {
            self.update();
        }
    }

    #[expect(
        clippy::similar_names,
        reason = "fg/bg pair is terminal color vocabulary"
    )]
    pub fn update_default_colors(&mut self) -> bool {
        let default_bg = convert_color(&self.colors, Color::Named(NamedColor::Background));
        let default_fg = convert_color(&self.colors, Color::Named(NamedColor::Foreground));

        let new_default_metadata = Metadata::new(default_bg, default_fg);
        let curr_metada_idx = self.default_attrs().metadata;

        let updated = new_default_metadata != self.metadata_set[curr_metada_idx];

        if updated {
            self.metadata_set.clear();
            let (default_metadata_idx, _) = self.metadata_set.insert_full(new_default_metadata);

            self.default_attrs = Attrs::new()
                .family(Family::Monospace)
                .weight(self.default_attrs.weight)
                .stretch(self.default_attrs.stretch)
                .color(default_fg)
                .metadata(default_metadata_idx);
        }

        updated
    }

    pub fn update_cell_size(&mut self) {
        let default_attrs = self.default_attrs.clone();
        let (cell_width, cell_height) = self.host.remeasure(&default_attrs);

        let old_size = self.size;
        self.size = Size {
            width: 0,
            height: 0,
            cell_width,
            cell_height,
        };
        self.resize(old_size.width, old_size.height);

        self.update();
    }

    /// Rebuilds the cosmic-text buffer from the grid: text, attrs, and
    /// metadata for every visible cell, plus URL-regex matches.
    pub fn update(&mut self) -> bool {
        // LEFT‑TO‑RIGHT ISOLATE character.
        // This will be added to the beginning of lines to force the shaper to treat detected RTL
        // lines as LTR. RTL text would still be rendered correctly. But this fixes the wrong
        // behavior of it being aligned to the right.
        const LRI: char = '\u{2066}';

        let instant = Instant::now();

        // The WSL history seed's drain: the distribution's read ran on its
        // own thread, so once it is finished the ring takes its commands
        // and the handle retires. Nothing waits: an unfinished thread
        // drains at a later update.
        let seed_ready = self
            .wsl_history_seed
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished);
        if seed_ready
            && let Some(handle) = self.wsl_history_seed.take()
            && let Ok(entries) = handle.join()
        {
            self.suggest.seed_history(entries);
        }

        // The path links' drain (path-links spec, criterion 5): the
        // worker's answers, taken without waiting, each path that stands
        // into the confirmed store. A store that gained a path demands
        // the repaint that draws its link, and the worker's nudge drove
        // this update to it.
        if self.path_links.drain_answers() {
            self.needs_update = true;
        }

        // The autosuggest cycle: the kernel's foreground truth read once
        // per update, before the term lock. The running→idle edge is the
        // finish that marks the next observation a fresh prompt.
        let foreground_child = self.foreground_child_running();
        // The path provider's spawn gate, read before the buffer's mutable
        // borrow the observation build sits inside: spawn truth, so it
        // never changes mid-life, but the read must still not borrow `self`
        // in there.
        let paths_eligible = self.paths_eligible();
        // The tab's working directory (the `/proc/{shell_pid}/cwd`
        // truth), hoisted for the same borrow reason: relative path
        // parents resolve against it.
        let working_directory = self.working_directory();
        // The path links' tab facts (path-links spec, criterion 7):
        // whether this tab's paths are spotted at all, and the folder
        // relative candidates resolve against, read off the standing
        // report and the cwd truth above, before the term lock.
        let path_tab = self.path_tab(working_directory.as_deref());
        // The generator provider's cached sets (suggest-generators
        // spec), served spawn-free beside the cwd truth — the
        // stale-while-revalidate serving half. The fetch itself
        // happens only on the ruled triggers (menu-open, the
        // eligibility onset), never on this damage-driven path.
        let generator_sets = self.generator.sets_for(working_directory.as_deref());
        let fresh_by_finish = self.last_foreground_child && !foreground_child;
        self.last_foreground_child = foreground_child;
        // The finish edge arms the fresh-prompt latch (autosuggest
        // spec, [`PromptLatch`]): the prompt this handoff brings is
        // due, and the line it lands on may be a frame away. A child
        // running spends whatever moment stood — the prompt is over.
        if fresh_by_finish {
            self.prompt_latch.arm();
        } else if foreground_child {
            self.prompt_latch.disarm();
        }
        // The command timer rides the engine's own diff, because timestamps
        // always run: one `Option` write per update, never suggest's, which
        // lives behind the autosuggest toggle. The finish edge arms the
        // notify latch with the just-frozen duration (unwitnessed starts
        // freeze nothing, so they latch nothing either).
        self.timer.step(foreground_child, instant);
        if fresh_by_finish {
            // The command that owned any standing progress report finished
            // at this handoff, so the report dies with it, on the same edge
            // the timer freezes its duration.
            self.reported_progress = None;
            // The program behind a 7501 report ended here too, but
            // only its live states die with it (osc7501-status
            // spec): `working`/`blocked` describe a program that no
            // longer runs, while `done`/`error` persist until
            // replaced, cleared, or respawned — finishes are already
            // narrated by their own honest channels, and the
            // protocol says both survive.
            if self.program_status.is_some_and(|status| {
                matches!(status.state, ProgramState::Working | ProgramState::Blocked)
            }) {
                self.program_status = None;
            }
        }
        if fresh_by_finish && let Some(duration) = self.timer.last_duration() {
            self.command_finished = Some(duration);
        }

        // Only keep default
        self.metadata_set.truncate(1);

        // TODO: is redraw needed after all events?
        // TODO: use LineDamageBounds
        {
            let buffer = self.host.buffer_mut();

            let mut line_i = 0;
            let mut last_point = None;
            let mut text = String::from(LRI);
            let mut attrs_list = AttrsList::new(&self.default_attrs);
            {
                let mut term = self.term.lock();
                // TODO: use damage?
                match term.damage() {
                    TermDamage::Full => {}
                    TermDamage::Partial(_damage_lines) => {}
                }
                term.reset_damage();

                // Group 0 is the built-in pattern's entries, 1 on the rules'
                // in config order: what the overlap chooser ranks by.
                let mut spotted: Vec<(usize, LinkMatch)> = Vec::new();
                {
                    let mut regex_matches: Vec<_> =
                        visible_regex_match_iter(&term, &mut self.url_regex_search).collect();
                    let matches: Vec<Match> = regex_matches
                        .drain(..)
                        .flat_map(|rm| -> Vec<_> {
                            HintPostProcessor::new(&term, &mut self.url_regex_search, rm).collect()
                        })
                        .collect();
                    spotted.extend(matches.into_iter().map(|range| {
                        let address = grid_range_text(&term, &range);
                        (0, LinkMatch { range, address })
                    }));
                }

                // The configured rules scan after the built-in pattern
                // (link-rules spec), in the same window and only here,
                // where the built-in's cost is paid: never on a lookup.
                // A rule's match is stored whole, the built-in's
                // trimming never running on it; a span the capture
                // matcher does not match again, the two compilers having
                // disagreed, is dropped.
                for (group, rule) in self.link_rules.iter_mut().enumerate() {
                    let ranges: Vec<_> = visible_regex_match_iter(&term, rule.scanner()).collect();
                    spotted.extend(ranges.into_iter().filter_map(|range| {
                        let address = rule.address(&grid_range_text(&term, &range))?;
                        Some((group + 1, LinkMatch { range, address }))
                    }));
                }
                // The overlap chooser (link-rules spec, criterion 4): the
                // longer match ahead of the shorter one it meets, the
                // built-in's ahead of a rule's at equal length, so the
                // first-containing lookup answers the winner.
                self.regex_matches = resolve_overlaps(spotted, term.grid().columns());

                // The path candidates (path-links spec), from the same
                // visible rows under the same lock: each run shaped like
                // a path that no spotted match or tagged cell holds.
                self.path_links.scan(
                    &term,
                    &self.regex_matches,
                    self.spawn_home.as_deref(),
                    &path_tab,
                );

                // The observation + eligibility step (autosuggest
                // spec): one cursor-line scrape off the same walked
                // cells this update already iterates, under the lock
                // it already holds — no second grid lock anywhere in
                // the path.
                {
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
                                && !cell.flags.intersects(
                                    Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
                                )
                                && cell.zerowidth().is_none();
                            if !blank {
                                after_cursor_blank = false;
                            }
                        }
                    }
                    // The path provider's data source (path-suggest
                    // spec): the trailing token's parent listing,
                    // engine-side IO reduced into the observation —
                    // the model never touches the filesystem. The
                    // cache reads only behind both gates and only
                    // when the canonical parent changes.
                    let path_listing = self.path_cache.listing_for(
                        self.autosuggestions_enabled
                            && self.autosuggestions_paths_enabled
                            && paths_eligible,
                        suggest::path_token(self.suggest.typed_segment(&before_cursor)),
                        self.spawn_home.as_deref(),
                        working_directory.as_deref(),
                    );
                    // The idle-delay gate's engine side: the typed
                    // segment's stability. A changed line restarts the
                    // clock BEFORE the observation resolves its idle fact,
                    // because the keystroke's own update must read as
                    // just-typed (instant dismiss, no grace), while a
                    // fresh-prompt anchor adoption (detected after the step
                    // that adopts) restarts it for the updates that follow:
                    // a new line is new typing. An unchanged line (scroll
                    // away and back) keeps its accumulated idle: the user's
                    // typing is the fact, the viewport is not.
                    let now = Instant::now();
                    // The just-typed fact, kept for both consumers:
                    // the ghost's idle clock and the auto-popup's
                    // re-evaluation gate below.
                    let typed_changed = before_cursor != self.suggest_last_before_cursor;
                    if typed_changed {
                        self.suggest_typed_at = now;
                        self.suggest_last_before_cursor.clone_from(&before_cursor);
                    }
                    let typed_idle_ms =
                        u16::try_from(now.duration_since(self.suggest_typed_at).as_millis())
                            .unwrap_or(u16::MAX);
                    // The fresh-prompt fact: the settle close's own latch,
                    // or the armed one's moment over this very line, read
                    // once here so the observation below borrows nothing
                    // mutable.
                    let fresh_prompt =
                        self.settle_prompt_pending || self.prompt_latch.moment(&before_cursor);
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
                        generator_candidates: generator_sets.as_ref().map(|sets| {
                            suggest::GeneratorSets {
                                branches: &sets.branches,
                                tags: &sets.tags,
                                files: &sets.files,
                            }
                        }),
                        focused: self.is_focused,
                        foreground_child,
                        display_offset: grid.display_offset(),
                        cursor_on_bottom_row: cursor.line == grid.bottommost_line(),
                        columns,
                        cursor_column: cursor.column.0,
                        before_cursor: &before_cursor,
                        after_cursor_blank,
                        fresh_prompt,
                        delay_ms: self.autosuggestions_delay_ms,
                        typed_idle_ms,
                        working_cwd: working_directory.as_deref().and_then(Path::to_str),
                        history_context: self.autosuggestions_history_context,
                        menu_fuzzy: self.autosuggestions_menu_fuzzy,
                        env_names: &self.spawn_env_names,
                    };
                    suggest::step(&observation, &mut self.suggest);
                    // The store's write side (suggest-depth spec,
                    // OQ-2): a commit under the toggle merges into
                    // the app-global store file — one bounded
                    // read-merge-save per committed command, human
                    // rate, never the keystroke path.
                    if let Some((command, cwd)) = self.suggest.take_store_commit()
                        && let Err(err) = save_history_store_commit(
                            &self.history_state_path,
                            &command,
                            cwd.as_deref(),
                        )
                    {
                        log::warn!("failed to persist history store: {err}");
                    }
                    // The completion menu closes on scroll-away
                    // (suggest-menu spec, the record's lifecycle
                    // ruling): the panel anchors to the cursor's
                    // viewport cell, and scrolling moves the cursor
                    // out from under it.
                    if observation.display_offset != 0 && self.menu.is_open() {
                        self.menu.close();
                    }
                    // The overlay lane's live fact for this update: rich
                    // mode and the four live-prompt gates, read off facts
                    // the update already holds.
                    let rich_live = self.input_mode == InputMode::Rich
                        && suggest::overlays_live(&gates_over(
                            self.is_focused,
                            foreground_child,
                            observation.display_offset == 0,
                            prompt_detection(self.prompt_zone, self.suggest.anchored()),
                        ));
                    // The accept-echo suppression: a menu accept's write
                    // echoes back as a typed change, and the update that
                    // lands it must not re-collect, or the menu pops over
                    // the line the accept just completed. One-shot; a
                    // fill's write arms it too. In rich mode the first
                    // update that sees a typed change on a live pane spends
                    // it, whichever way the popup switch stands: spent only
                    // inside the popup's chain, it lingered with the popup
                    // off and swallowed the first two-character keystroke
                    // after the switch was turned on. `native` keeps the
                    // chain's own spend, where nothing paints the menu.
                    let echo_spent =
                        rich_live && typed_changed && std::mem::take(&mut self.menu_accept_echo);
                    // The overlays are the live prompt's: when the gates
                    // drop in rich mode (a program taking the foreground, a
                    // paste that runs a line), a showing menu closes. The
                    // scroll, resize and focus moments each close one
                    // already; the foreground is the one that had no
                    // moment.
                    if self.input_mode == InputMode::Rich && !rich_live && self.menu.is_open() {
                        self.menu.close();
                    }
                    // Every showing menu follows the line: on a typed
                    // change in a live rich pane the rows re-collect with
                    // no floor, however the menu opened (a Tab-opened one
                    // included), and close when no row has anything left to
                    // insert. Frozen rows under a moving line leave Tab
                    // filling and cycling against a set that no longer
                    // matches the typed segment. No line-end gate rides it:
                    // a cursor moved off the line's end closes the menu by
                    // its own key first.
                    if rich_live && typed_changed && !echo_spent && self.menu.is_open() {
                        let typed = self
                            .suggest
                            .typed_segment(observation.before_cursor)
                            .unwrap_or_default();
                        let collected = suggest::candidates(typed, &self.suggest, &observation);
                        if collected.iter().any(|row| !row.suffix.is_empty()) {
                            self.menu.open(collected);
                        } else {
                            self.menu.close();
                        }
                    }
                    // The auto-popup's open rule (suggest-parity spec,
                    // the record's as-you-type path): with the key on,
                    // an update whose typed segment just changed (at
                    // the line end, past the two-character floor)
                    // collects the providers' full sets, and a single
                    // qualifying row pops the menu. In rich mode the
                    // rule opens closed menus alone; a showing one is
                    // the re-collect's above. `native` keeps its whole
                    // old chain: an auto-opened menu re-collects fresh
                    // rows in place and closes on nothing left, and a
                    // Tab-opened one obeys only its own rules.
                    //
                    // The typed-changed gate is the menu's own keys'
                    // survival: every menu-scoped press repaints
                    // through `update()`, and an unconditioned
                    // re-collection here would re-open over the
                    // press's transition — a navigation selection
                    // reset to the top (the keys read dead), a closed
                    // menu popped back open (Escape and an accept
                    // never stuck, and the standing menu kept
                    // consuming Enter as the next accept). Nothing
                    // changed, nothing to re-evaluate.
                    if self.autosuggestions_menu_auto
                        && self.autosuggestions_menu_enabled
                        && self.autosuggestions_enabled
                        && observation.focused
                        && !observation.foreground_child
                        && observation.display_offset == 0
                        && observation.after_cursor_blank
                        && typed_changed
                        && let Some(typed) = self.suggest.typed_segment(observation.before_cursor)
                        && typed.chars().count() >= 2
                        && !echo_spent
                        && (rich_live || !std::mem::take(&mut self.menu_accept_echo))
                    {
                        let collected = suggest::candidates(typed, &self.suggest, &observation);
                        // The qualifying floor: a row with no suffix
                        // carries nothing to insert, so the ladder's exact
                        // and fuzzy rows inform an open menu but never pop
                        // one alone, and a fully-typed command stays quiet.
                        let qualifying = collected.iter().any(|row| !row.suffix.is_empty());
                        if rich_live {
                            if qualifying && !self.menu.is_open() {
                                self.menu.open(collected);
                            }
                        } else if !qualifying {
                            if self.menu.is_open() && self.menu_auto_opened {
                                self.menu.close();
                            }
                        } else if !self.menu.is_open() || self.menu_auto_opened {
                            self.menu_auto_opened = true;
                            self.menu.open(collected);
                        }
                    }
                    // The adoption reset: a fresh anchor, the first
                    // adoption or a post-finish re-adoption, is a new line,
                    // so the updates that follow count their idle from this
                    // moment.
                    if self.suggest.anchor() != self.suggest_last_anchor.as_deref() {
                        self.suggest_last_anchor = self.suggest.anchor().map(str::to_owned);
                        self.suggest_typed_at = now;
                    }
                    // TEMPORARY AUTOSUGGEST DEBUG TRACE: one line per
                    // changed state, gated on the env var, appended to
                    // /tmp/dropterm-asdbg.log and echoed to stderr.
                    if std::env::var_os("DROPTERM_AUTOSUGGEST_DEBUG").is_some() {
                        let line = format!(
                            "en={} foc={} fg={} off={} bottom={} cl={} cc={} cols={} fresh={} anch={} ab={} b4={:?} show={:?}",
                            observation.enabled,
                            observation.focused,
                            observation.foreground_child,
                            observation.display_offset,
                            observation.cursor_on_bottom_row,
                            cursor.line.0,
                            cursor.column.0,
                            columns,
                            observation.fresh_prompt,
                            self.suggest.anchored(),
                            observation.after_cursor_blank,
                            &observation.before_cursor[observation
                                .before_cursor
                                .char_indices()
                                .rev()
                                .nth(40)
                                .map_or(0, |(i, _)| i)..],
                            self.suggest
                                .showing()
                                .map(|s| (s.visible.as_str(), s.source)),
                        );
                        if let Ok(mut last) = ASDBG_LAST.lock()
                            && *last != Some(line.clone())
                        {
                            *last = Some(line.clone());
                            eprintln!("ASDBG {line}");
                            let _ = std::fs::OpenOptions::new()
                                .create(true)
                                .append(true)
                                .open("/tmp/dropterm-asdbg.log")
                                .and_then(|mut f| {
                                    use std::io::Write;
                                    writeln!(f, "{line}")
                                });
                        }
                    }
                    // The settle latch drains once a prompt exists
                    // (or a child runs): until then every update may
                    // be the one that finds the shell's first prompt.
                    if self.suggest.anchored() || foreground_child {
                        self.settle_prompt_pending = false;
                    }
                }

                let grid = term.grid();
                for indexed in grid.display_iter() {
                    if indexed.point.line != last_point.unwrap_or(indexed.point).line {
                        while line_i >= buffer.lines.len() {
                            buffer.lines.push(BufferLine::new(
                                "",
                                LineEnding::default(),
                                AttrsList::new(&self.default_attrs),
                                Shaping::Advanced,
                            ));
                            buffer.set_redraw(true);
                        }

                        if buffer.lines[line_i].set_text(
                            text.clone(),
                            LineEnding::default(),
                            attrs_list.clone(),
                        ) {
                            buffer.set_redraw(true);
                        }
                        line_i += 1;

                        text.clear();
                        text.push(LRI);
                        attrs_list.clear_spans();
                    }
                    // TODO: use indexed.point.column?

                    // TODO: skip leading spacer?
                    if indexed.cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                        // Skip wide spacers (cells after wide characters)
                        continue;
                    }

                    let start = text.len();
                    // Tab skip/stop is handled by alacritty_terminal
                    text.push(match indexed.cell.c {
                        '\t' => ' ',
                        c => c,
                    });
                    if let Some(zerowidth) = indexed.cell.zerowidth() {
                        for &c in zerowidth {
                            text.push(c);
                        }
                    }
                    let end = text.len();

                    let mut attrs = self.default_attrs.clone();

                    let cell_fg = if indexed.cell.flags.contains(Flags::DIM) {
                        as_dim(indexed.cell.fg)
                    } else if self.use_bright_bold && indexed.cell.flags.contains(Flags::BOLD) {
                        as_bright(indexed.cell.fg)
                    } else {
                        indexed.cell.fg
                    };

                    let (mut fg, mut bg) = if indexed.cell.flags.contains(Flags::INVERSE) {
                        (
                            convert_color(&self.colors, indexed.cell.bg),
                            convert_color(&self.colors, cell_fg),
                        )
                    } else {
                        (
                            convert_color(&self.colors, cell_fg),
                            convert_color(&self.colors, indexed.cell.bg),
                        )
                    };

                    if indexed.cell.flags.contains(Flags::HIDDEN) {
                        fg = bg;
                    }

                    // Change color if cursor
                    if indexed.point == grid.cursor.point
                        && term.renderable_content().cursor.shape == CursorShape::Block
                        && self.is_focused
                    {
                        //Use specific cursor color if requested
                        if term.colors()[NamedColor::Cursor].is_some() {
                            fg = bg;
                            bg = convert_color(term.colors(), Color::Named(NamedColor::Cursor));
                        } else if self.colors[NamedColor::Cursor].is_some() {
                            //Use specific theme cursor color if exists
                            fg = bg;
                            bg = convert_color(&self.colors, Color::Named(NamedColor::Cursor));
                        } else {
                            mem::swap(&mut fg, &mut bg);
                        }
                        let fg_rgb = Rgb {
                            r: fg.r(),
                            g: fg.g(),
                            b: fg.b(),
                        };
                        let bg_rgb = Rgb {
                            r: bg.r(),
                            g: bg.g(),
                            b: bg.b(),
                        };
                        let contrast = fg_rgb.contrast(bg_rgb);
                        if contrast < MIN_CURSOR_CONTRAST {
                            fg = convert_color(&self.colors, Color::Named(NamedColor::Background));
                            bg = convert_color(&self.colors, Color::Named(NamedColor::Foreground));
                        }
                    }

                    // Change color if selected
                    if let Some(selection) = &term.selection
                        && let Some(range) = selection.to_range(&term)
                        && range.contains(indexed.point)
                    {
                        // TODO: better handling of selection
                        mem::swap(&mut fg, &mut bg);
                    }

                    // Convert foreground to linear
                    attrs = attrs.color(fg);

                    let underline_color = indexed
                        .cell
                        .underline_color()
                        .map_or(fg, |c| convert_color(&self.colors, c));

                    let mut flags = indexed.cell.flags;

                    if let Some(active_match) = &self.active_regex_match
                        && active_match.contains(&indexed.point)
                    {
                        flags |= Flags::UNDERLINE;
                    }
                    if let Some(active_id) = &self.active_hyperlink_id {
                        let mut matches_active = indexed
                            .cell
                            .hyperlink()
                            .is_some_and(|link| link.id() == active_id);
                        if !matches_active
                            && indexed.cell.flags.intersects(
                                Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
                            )
                            && indexed.point.column.0 > 0
                        {
                            matches_active = grid[Point::new(
                                indexed.point.line,
                                Column(indexed.point.column.0 - 1),
                            )]
                            .hyperlink()
                            .is_some_and(|link| link.id() == active_id);
                        }
                        if matches_active {
                            flags |= Flags::UNDERLINE;
                        }
                    }

                    let metadata = Metadata::new(bg, fg)
                        .with_flags(flags)
                        .with_underline_color(underline_color);
                    let (meta_idx, _) = self.metadata_set.insert_full(metadata);
                    attrs = attrs.metadata(meta_idx);

                    // TODO: more flags
                    if indexed.cell.flags.contains(Flags::BOLD) {
                        attrs = attrs.weight(self.bold_font_weight);
                    } else if indexed.cell.flags.contains(Flags::DIM) {
                        // if DIM and !BOLD
                        attrs = attrs.weight(self.dim_font_weight);
                    }
                    if indexed.cell.flags.contains(Flags::ITALIC) {
                        // TODO: automatically use fake italic
                        attrs = attrs.cache_key_flags(CacheKeyFlags::FAKE_ITALIC);
                    }
                    if attrs != attrs_list.defaults() {
                        attrs_list.add_span(start..end, &attrs);
                    }

                    last_point = Some(indexed.point);
                }
            }

            // TODO: do not repeat!
            while line_i >= buffer.lines.len() {
                buffer.lines.push(BufferLine::new(
                    "",
                    LineEnding::default(),
                    AttrsList::new(&self.default_attrs),
                    Shaping::Advanced,
                ));
                buffer.set_redraw(true);
            }

            if buffer.lines[line_i].set_text(text, LineEnding::default(), attrs_list) {
                buffer.set_redraw(true);
            }
            line_i += 1;

            if buffer.lines.len() != line_i {
                buffer.lines.truncate(line_i);
                buffer.set_redraw(true);
            }
        }

        // Shape the projected lines through the host's font system,
        // trimming its run cache.
        self.host.shape();

        log::debug!("buffer update {:?}", instant.elapsed());

        self.host.redraw()
    }
}
