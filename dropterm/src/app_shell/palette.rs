// SPDX-License-Identifier: GPL-3.0-only

//! the command palette: its catalog, its open and close, the pick's
//! routing; and the link picker, which mounts the same surface over
//! the screen's links

use std::time::Instant;

use super::appearance::global_is_dark;
use super::{Context, STATUS_REFUSAL_FLASH, Shell, TabId, Window};

use gpui::div;
use gpui::prelude::*;

/// What the link picker says when no link stands on the screen
/// (link-picker spec, criterion 6).
const NO_LINKS_ON_THIS_SCREEN: &str = "No links on this screen";

impl Shell {
    /// The catalog the palette opens over: the live inputs (tab
    /// titles, profile list, scheme names, custom binds) and the two
    /// extras, the bands' rows and the script commands'.
    pub(super) fn palette_catalog(&self) -> Vec<dropterm::core::palette::Command> {
        let custom_binds = &self.config.custom_key_binds;
        let tab_titles: Vec<String> = self
            .tabs
            .records()
            .iter()
            .map(|tab| tab.title.clone())
            .collect();
        let scheme_names = dropterm::core::theme_source::merged_scheme_names(&self.user_schemes);
        // The extras: the bands' rows, then the script commands (the
        // merged declared and runtime rows), searchable from launch.
        // A declared lazy plugin's row stands with no interpreter
        // alive. The label is the description (the manifest requires
        // one); the chord hint resolves through the same
        // effective-binding the keybind rows use, a bound
        // `script/<name>` showing its chord. The active tab's scope
        // decides which rows stand: the catalog composes at the
        // open, so the filter reads the scope then and costs nothing
        // before.
        let scope = self.tab_scope(self.tabs.active_id());
        let mut extra = dropterm::core::palette::band_rows(self.bands.ids(), custom_binds);
        extra.extend(
            self.script_commands
                .iter()
                .filter(|row| scope.allows(row.plugin.as_deref()))
                .map(|row| dropterm::core::palette::Command {
                    id: row.id(),
                    label: if row.description.is_empty() {
                        row.name.clone()
                    } else {
                        row.description.clone()
                    },
                    section: dropterm::core::palette::Section::ScriptCommands,
                    subtitle: None,
                    chord: dropterm::core::keybinds::effective_binding(&row.id(), custom_binds),
                    verb: dropterm::core::palette::Verb::ScriptCommand(row.name.clone()),
                }),
        );
        // The Panels' rows: one per standing Panel, by id, after the
        // script commands. A declared Panel's row stands from its
        // manifest alone.
        extra.extend(dropterm::core::palette::panel_rows(
            self.panels
                .rows()
                .iter()
                .map(|row| (row.id.as_str(), row.title.as_str())),
            custom_binds,
        ));
        dropterm::core::palette::compose(
            custom_binds,
            &self.config.profiles,
            &tab_titles,
            &scheme_names,
            &extra,
        )
    }

    /// The command palette's toggle: the `command_palette` chord's
    /// shell arm, and the chord again while open (the peers'
    /// `toggle_modal` rule). A pending close-confirm swallows it:
    /// one key-context modal at a time, the palette never opens
    /// over another modal (the inverse ordering cannot arise, since
    /// the close-confirm is reached only through a close flow,
    /// which the palette's own rows route through the gate after
    /// the palette has closed). The catalog composes at open over
    /// the live inputs (tab titles, profile list, scheme names,
    /// custom binds), so a mid-session edit is already in the next
    /// open, and a pick that went stale while the palette stood
    /// dies in `route`.
    pub(super) fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_chord_ends_here("palette", cx) {
            return;
        }
        let catalog = self.palette_catalog();
        let toggle = crate::palette::toggle_chord(&self.config.custom_key_binds);
        self.stand_palette(catalog, None, toggle, "command palette", window, cx);
    }

    /// The link picker's toggle (link-picker spec): the `link_picker`
    /// chord's shell arm, and the chord again while the picker stands,
    /// under the command palette's own guards. The rows are the links
    /// on the active pane's visible screen, gathered at the open in
    /// reading order; with no pane, or none on the screen, the picker
    /// stands on no rows and says so.
    pub(super) fn toggle_link_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_chord_ends_here("link picker", cx) {
            return;
        }
        let links = self
            .active_pane()
            .map(|pane| {
                let engine = pane.read(cx).terminal.clone();
                engine.lock().expect("engine lock").links_on_screen()
            })
            .unwrap_or_default();
        let toggle = crate::palette::link_picker_toggle_chord(&self.config.custom_key_binds);
        self.stand_palette(
            crate::palette::link_rows(&links),
            Some(NO_LINKS_ON_THIS_SCREEN),
            toggle,
            "link picker",
            window,
            cx,
        );
    }

    /// The two toggles' shared head, answering whether the chord ends
    /// here: swallowed under a pending close-confirm, one key-context
    /// modal at a time (the inverse ordering cannot arise, since the
    /// close-confirm is reached only through a close flow, which a
    /// palette row routes through the gate after the palette has
    /// closed); swallowed while Settings shows, one thing over the
    /// terminal; or spent closing the surface that already stands in
    /// the seat, whichever of the two it is.
    fn palette_chord_ends_here(&mut self, surface: &str, cx: &mut Context<Self>) -> bool {
        if self.pending_close.is_some() {
            println!(
                "dropterm: {surface} chord swallowed (the close-confirm holds the modal) at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return true;
        }
        if self.settings.open {
            println!(
                "dropterm: {surface} chord swallowed (Settings shows) at +{}ms",
                self.boot.elapsed().as_millis()
            );
            return true;
        }
        if self.palette.is_some() {
            self.close_palette(cx);
            return true;
        }
        false
    }

    /// The two toggles' shared tail: the surface mounted over its
    /// catalog in the one seat, the keyboard on it, the close path's
    /// repair handle captured. The surface's two callbacks are the
    /// wiring only: the pick closes the surface then routes, every
    /// dismissal closes.
    fn stand_palette(
        &mut self,
        catalog: Vec<dropterm::core::palette::Command>,
        empty: Option<&'static str>,
        toggle: Option<crate::terminal::input::Chord>,
        surface: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = cx.entity();
        let pick_shell = shell.clone();
        let on_pick: crate::palette::PickFn = std::rc::Rc::new(move |command, window, cx| {
            // Close first, then execute: activate-then-close, never
            // act-under-the-modal (the peers' rule).
            pick_shell.update(cx, |shell, cx| {
                shell.close_palette(cx);
                shell.run_pick(command, window, cx);
            });
        });
        let on_dismiss: crate::palette::DismissFn = std::rc::Rc::new(move |_window, cx| {
            shell.update(cx, Shell::close_palette);
        });
        let row_count = catalog.len();
        let palette = cx.new(|cx| {
            crate::palette::Palette::new(catalog, empty, toggle, on_pick, on_dismiss, window, cx)
        });
        palette.update(cx, |palette, cx| palette.focus(window, cx));
        // The close path's repair handle, captured while the read is
        // safe: construction is complete here, and the blur path that
        // makes a close-time read panic has not armed yet.
        self.palette_focus = Some(palette.read(cx).focus_handle(cx));
        println!(
            "dropterm: {surface} opened ({row_count} rows) at +{}ms",
            self.boot.elapsed().as_millis()
        );
        self.palette = Some(palette);
        cx.notify();
    }

    /// The palette's dismissal — the pick's first act, the Esc/scrim/
    /// blur/toggle paths' common tail. The departed list handle rides
    /// the repair slot, captured at open: this path can run inside
    /// the palette's own entity update (the blur listener's shell
    /// update), where reading the entity panics. The render hands the
    /// keyboard back to the active pane once the element is gone.
    pub(super) fn close_palette(&mut self, cx: &mut Context<Self>) {
        if self.palette.take().is_none() {
            return;
        }
        self.palette_focus_repair = self.palette_focus.take();
        println!(
            "dropterm: command palette dismissed at +{}ms",
            self.boot.elapsed().as_millis()
        );
        cx.notify();
    }

    /// One palette pick's landing — the palette is already closed
    /// (the pick closure's first act), and the route table's `None`
    /// is the stale pick's swallowed no-op. Every arm lands in the
    /// funnel its keybind or menu twin drives; nothing here is a new
    /// verb path.
    pub(super) fn run_pick(
        &mut self,
        command: dropterm::core::palette::Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.tabs.active_id();
        self.run_pick_on_tab(command, active, window, cx);
    }

    /// The landing `run_pick` shares with the palette-row-by-id
    /// run: one route, on the tab it is given. `run_pick` is its
    /// active-tab case, so the two cannot drift. The tab-menu pick
    /// is the precedent for a landing that is not the active tab's.
    pub(super) fn run_pick_on_tab(
        &mut self,
        command: dropterm::core::palette::Command,
        tab: Option<TabId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::palette::Route;
        let Some(route) = crate::palette::route(
            command.verb,
            &self.config.profiles,
            self.tabs.records().len(),
        ) else {
            println!(
                "dropterm: palette pick {} went stale; swallowed at +{}ms",
                command.id,
                self.boot.elapsed().as_millis()
            );
            return;
        };
        println!(
            "dropterm: palette pick {} -> {route:?} at +{}ms",
            command.id,
            self.boot.elapsed().as_millis()
        );
        match route {
            Route::Pane(action) => {
                let pane = match tab {
                    Some(id) => self.panes.get(&id).cloned(),
                    None => self.active_pane(),
                };
                if let Some(pane) = pane {
                    pane.update(cx, |pane, cx| pane.perform_term_action(action, cx));
                }
            }
            Route::ShellVerb(action) => {
                // The palette's own registry row: the pick's close
                // already delivered the toggle's effect (open to
                // closed); re-entering the toggle would reopen what
                // the pick just dismissed.
                if matches!(action, crate::terminal::input::TermAction::CommandPalette) {
                    return;
                }
                let Some(id) = tab.or_else(|| self.tabs.active_id()) else {
                    return;
                };
                self.shell_verb(&action, id, window, cx);
            }
            Route::CloseSweep(sweep) => {
                // The tab menu's sweep keyed on the landing tab, every
                // target through the gated front door.
                let Some(id) = tab.or_else(|| self.tabs.active_id()) else {
                    return;
                };
                for target in self.tabs.close_sweep(id, sweep) {
                    self.request_close(target, window, cx);
                }
            }
            Route::NewProfileTab(index) => self.open_profile_tab(index, cx),
            Route::SwitchProfile(index) => {
                if let Some(id) = tab.or_else(|| self.tabs.active_id()) {
                    self.switch_tab_profile(id, index, cx);
                }
            }
            Route::SelectTab(index) => {
                if let Some(tab) = self.tabs.records().get(index) {
                    self.select_tab(tab.id, cx);
                }
            }
            Route::OpenSettings(page) => {
                // App level by the gc2 structural finding — the
                // drawer's build reads the shell.
                let shell = cx.entity();
                window.defer(cx, move |_window, cx| {
                    Shell::open_settings(&shell, page, cx);
                });
            }
            Route::ApplyScheme(name) => {
                // The picker slot matching the mode the global pair
                // resolves in, the pickers' per-mode pairing
                // (theming's rule). A scheme row is a global pick, so
                // it is written wherever the OS mode points even while
                // the active tab's chrome wears a profile's scheme of
                // the other mode.
                let write = if global_is_dark(&self.config) {
                    dropterm::core::settings::PlannedWrite::ColorSchemeDark(name)
                } else {
                    dropterm::core::settings::PlannedWrite::ColorSchemeLight(name)
                };
                self.write_settings(&write);
                cx.notify();
            }
            Route::ScriptCommand(name) => {
                // The keybind funnel's own dispatch: fire-and-forget
                // `RunCommand`, the landing tab's id the handler's
                // ctx. A paneless session has no tab to hand the
                // handler, so one line and the pick is dropped (the
                // stale-pick drop's own culture).
                let Some(id) = tab.or_else(|| self.tabs.active_id()) else {
                    println!(
                        "dropterm: palette pick script/{} dropped: no pane at +{}ms",
                        name,
                        self.boot.elapsed().as_millis()
                    );
                    return;
                };
                self.lua_host
                    .send(dropterm::core::lua_host::HostCommand::RunCommand { name, tab: id.0 });
            }
            // The link picker's row (link-picker spec, criterion 5): the
            // one door every open walks, with nothing of its own here,
            // no timer, no ask and no verdict.
            Route::OpenLink(hit) => {
                self.open_link(dropterm::core::links::LinkVia::Picker, hit, cx);
            }
        }
    }

    /// The one place a row runs by id (link-open's safety net runs
    /// here too): find the row in the live catalog, park its run
    /// for the render's window point. The drain has no window and
    /// the landing needs one, the pending-dialog's own split. `run`
    /// calls it now; the shell's drains call it through
    /// [`HostEvent::RunRow`]. No row with that id: the verdict
    /// names it and nothing is sent.
    ///
    /// The arguments are a `dropterm://` link's query, and only a
    /// script row that opted in (`link_args`) takes them
    /// (dropterm-scheme): its run goes straight to the host as a
    /// `RunLinkCommand`, which needs no window and activates
    /// nothing. Any other row handed arguments, a script row that
    /// did not opt in among them, shows "This action takes no
    /// arguments" and sends nothing. Without arguments the run parks
    /// as ever, the chord press's own road.
    pub(super) fn run_palette_row(
        &mut self,
        tab: TabId,
        name: &str,
        args: &[(String, String)],
        cx: &mut Context<Self>,
    ) {
        let command = self
            .palette_catalog()
            .into_iter()
            .find(|row| row.id == name);
        let Some(command) = command else {
            println!(
                "dropterm: link run: no palette row named '{}' at +{}ms",
                dropterm::core::links::printable(name),
                self.boot.elapsed().as_millis()
            );
            self.show_link_verdict(&dropterm::core::links::no_action_named(name));
            cx.notify();
            return;
        };
        if !args.is_empty() {
            // The flag is the registry's, the merged runtime row's:
            // what the dispatch will hold the handler to.
            let link_run = match &command.verb {
                dropterm::core::palette::Verb::ScriptCommand(script) => self
                    .script_commands
                    .iter()
                    .any(|row| row.name == *script && row.link_args)
                    .then(|| script.clone()),
                _ => None,
            };
            match link_run {
                Some(slug) => {
                    self.lua_host
                        .send(dropterm::core::lua_host::HostCommand::RunLinkCommand {
                            name: slug,
                            tab: tab.0,
                            args: args.to_vec(),
                        });
                }
                None => {
                    self.show_link_verdict(dropterm::core::links::THIS_ACTION_TAKES_NO_ARGUMENTS);
                }
            }
            cx.notify();
            return;
        }
        self.pending_row_run = Some((tab, command));
        cx.notify();
    }

    /// The verdict's one writer: one short line in the chips band,
    /// the paste refusal's own seat, look and flash. A newer call
    /// replaces the older.
    pub(super) fn show_link_verdict(&mut self, text: &str) {
        self.link_verdict = Some((text.to_owned(), Instant::now() + STATUS_REFUSAL_FLASH));
    }

    /// Composes the open palette over the band, the close-confirm's
    /// own shape: the band beneath, the palette entity above it
    /// whole (its render is the full-surface scrim, the press-away,
    /// and the top-centered panel; its occlusion keeps the panel's
    /// presses off the scrim). The palette is in-window chrome, so
    /// this composes identically in layer-shell and plain-window
    /// modes.
    pub(super) fn palette_overlay(&self, band: impl IntoElement) -> gpui::AnyElement {
        let Some(palette) = self.palette.as_ref() else {
            return band.into_any_element();
        };
        div()
            .size_full()
            .relative()
            .child(band.into_any_element())
            .child(palette.clone())
            .into_any_element()
    }
}
